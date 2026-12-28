//! 终端渲染：等宽字体光栅化 → RGBA 帧。
//!
//! 采用深色终端配色（与主界面深浅主题无关，终端保持一致的深底高对比）；
//! 字形按 (字符, 粗体) 缓存，每帧只做背景/字形合成，避免重复栅格化。

use std::collections::HashMap;

use ab_glyph::{Font, FontArc, FontVec, Glyph, PxScale, ScaleFont};
use fontdb::{Database, Family, Query, Stretch, Style, Weight};

use super::cell::{
    Cell, ATTR_BOLD, ATTR_DIM, ATTR_HIDDEN, ATTR_INVERSE, ATTR_STRIKE, ATTR_UNDERLINE,
};
use super::paint::{mix, resolve, Canvas, Palette};
use super::screen::TerminalScreen;

/// 显式等宽字体族回退（fontdb 的 `Family::Monospace` 依赖 fontconfig 通用族名，
/// 在部分系统会解析成库里不存在的 FreeMono；这里按可用性逐个查询并回退）。
const MONO_FAMILIES: &[&str] = &[
    "Noto Sans Mono CJK SC",
    "Noto Sans Mono",
    "JetBrains Mono",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Ubuntu Mono",
    "Courier New",
    "FreeMono",
];

/// 一帧终端图像（RGBA，alpha 恒为 255）。
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

struct RasterGlyph {
    width: usize,
    height: usize,
    left: i32,
    top: i32,
    coverage: Vec<u8>,
}

pub struct TerminalRenderer {
    regular: FontArc,
    bold: FontArc,
    scale: PxScale,
    cell_w: usize,
    cell_h: usize,
    baseline: f32,
    glyphs: HashMap<(char, bool), Option<RasterGlyph>>,
}

impl TerminalRenderer {
    pub fn with_size(font_size: f32) -> Result<Self, String> {
        let mut db = Database::new();
        db.load_system_fonts();
        let normal =
            pick_font(&db, Weight::NORMAL).ok_or_else(|| "no monospace font found".to_string())?;
        let regular =
            load_font(&db, normal).ok_or_else(|| "cannot load monospace font".to_string())?;
        let bold = pick_font(&db, Weight::BOLD)
            .and_then(|id| load_font(&db, id))
            .unwrap_or_else(|| regular.clone());
        let font_size = font_size.clamp(9.0, 28.0);
        let scale = PxScale::from(font_size);
        let scaled = regular.as_scaled(scale);
        let ascent = scaled.ascent();
        let descent = scaled.descent();
        let gap = scaled.line_gap();
        let cell_w = scaled.h_advance(scaled.glyph_id('M')).ceil().max(4.0) as usize;
        let line_h = (ascent - descent + gap).ceil().max(font_size) as usize;
        let cell_h = line_h + 2;
        Ok(Self {
            regular,
            bold,
            scale,
            cell_w,
            cell_h,
            baseline: 1.0 + ascent,
            glyphs: HashMap::new(),
        })
    }

    pub fn cell_size(&self) -> (usize, usize) {
        (self.cell_w, self.cell_h)
    }

    pub fn render(
        &mut self,
        screen: &TerminalScreen,
        palette: &Palette,
        scroll_offset: usize,
    ) -> Frame {
        let cols = screen.cols();
        let rows = screen.rows();
        let width = cols * self.cell_w;
        let height = rows * self.cell_h;
        let mut canvas = Canvas::new(width, height, palette.bg);

        let grid = screen.grid();
        let scrollback = &screen.scrollback;
        let total = scrollback.len() + grid.len();
        let offset = scroll_offset.min(scrollback.len());
        let start = total.saturating_sub(rows + offset);
        // 两遍：先铺完整帧的背景/下划线，再统一画字形。
        // 若逐格边铺底边画字，宽字符（CJK）的第二格背景会把前一格字形的右半切掉，
        // 中文就会显示成“半字乱码”。
        for pass in 0..2 {
            for visual_row in 0..rows {
                let index = start + visual_row;
                let line = if index < scrollback.len() {
                    scrollback.get(index)
                } else {
                    grid.get(index - scrollback.len())
                };
                if let Some(line) = line {
                    for (col, cell) in line.iter().take(cols).enumerate() {
                        if pass == 0 {
                            self.draw_background(&mut canvas, visual_row, col, *cell, palette);
                        } else {
                            self.draw_glyph(&mut canvas, visual_row, col, *cell, palette);
                        }
                    }
                }
            }
        }
        if offset == 0 && screen.cursor_visible() {
            let (row, col) = screen.cursor();
            canvas.stroke_rect(
                (col * self.cell_w) as i32,
                (row * self.cell_h) as i32,
                self.cell_w as i32,
                self.cell_h as i32,
                palette.cursor,
            );
        }
        Frame {
            width: width as u32,
            height: height as u32,
            pixels: canvas.pixels,
        }
    }

    fn glyph(&mut self, c: char, bold: bool) -> Option<&RasterGlyph> {
        let key = (c, bold);
        if !self.glyphs.contains_key(&key) {
            let font = if bold {
                self.bold.clone()
            } else {
                self.regular.clone()
            };
            let glyph = rasterize(&font, self.scale, c);
            self.glyphs.insert(key, glyph);
        }
        self.glyphs.get(&key).and_then(|glyph| glyph.as_ref())
    }

    fn cell_colors(cell: &Cell, palette: &Palette) -> ([u8; 3], [u8; 3]) {
        let mut fg = resolve(cell.attrs.fg, true, palette);
        let mut bg = resolve(cell.attrs.bg, false, palette);
        if cell.attrs.has(ATTR_INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if cell.attrs.has(ATTR_DIM) {
            fg = mix(fg, bg, 0.55);
        }
        if cell.attrs.has(ATTR_HIDDEN) {
            fg = bg;
        }
        (fg, bg)
    }

    fn draw_background(
        &self,
        canvas: &mut Canvas,
        row: usize,
        col: usize,
        cell: Cell,
        palette: &Palette,
    ) {
        let (fg, bg) = Self::cell_colors(&cell, palette);
        let x0 = (col * self.cell_w) as i32;
        let y0 = (row * self.cell_h) as i32;
        canvas.fill_rect(x0, y0, self.cell_w as i32, self.cell_h as i32, bg);
        if cell.attrs.has(ATTR_UNDERLINE) {
            canvas.fill_rect(x0, y0 + self.cell_h as i32 - 2, self.cell_w as i32, 1, fg);
        }
        if cell.attrs.has(ATTR_STRIKE) {
            canvas.fill_rect(x0, y0 + (self.cell_h / 2) as i32, self.cell_w as i32, 1, fg);
        }
    }

    fn draw_glyph(
        &mut self,
        canvas: &mut Canvas,
        row: usize,
        col: usize,
        cell: Cell,
        palette: &Palette,
    ) {
        if cell.ch == ' ' {
            return;
        }
        let (fg, _) = Self::cell_colors(&cell, palette);
        let x0 = (col * self.cell_w) as i32;
        let y0 = (row * self.cell_h) as i32;
        let bold = cell.attrs.has(ATTR_BOLD);
        let baseline = self.baseline as i32;
        if let Some(glyph) = self.glyph(cell.ch, bold) {
            let gx = x0 + glyph.left;
            let gy = y0 + baseline + glyph.top;
            for row_i in 0..glyph.height {
                for col_i in 0..glyph.width {
                    let coverage = glyph.coverage[row_i * glyph.width + col_i];
                    if coverage != 0 {
                        canvas.blend_pixel(gx + col_i as i32, gy + row_i as i32, fg, coverage);
                    }
                }
            }
        }
    }
}

fn load_font(db: &Database, id: fontdb::ID) -> Option<FontArc> {
    db.with_face_data(id, |data, index| {
        FontVec::try_from_vec_and_index(data.to_vec(), index)
            .ok()
            .map(FontArc::new)
    })
    .flatten()
}

fn pick_font(db: &Database, weight: Weight) -> Option<fontdb::ID> {
    let families: Vec<Family<'_>> = MONO_FAMILIES
        .iter()
        .map(|name| Family::Name(name))
        .collect();
    if let Some(id) = db.query(&Query {
        families: &families,
        weight,
        stretch: Stretch::Normal,
        style: Style::Normal,
    }) {
        return Some(id);
    }
    db.faces()
        .find(|face| {
            face.monospaced && face.style == Style::Normal && face.stretch == Stretch::Normal
        })
        .map(|face| face.id)
}

fn rasterize(font: &FontArc, scale: PxScale, c: char) -> Option<RasterGlyph> {
    let scaled = font.as_scaled(scale);
    let glyph: Glyph = scaled.scaled_glyph(c);
    let outlined = scaled.outline_glyph(glyph)?;
    let bounds = outlined.px_bounds();
    let width = bounds.width() as usize;
    let height = bounds.height() as usize;
    if width == 0 || height == 0 {
        return None;
    }
    let mut coverage = vec![0u8; width * height];
    outlined.draw(|x, y, value| {
        let index = y as usize * width + x as usize;
        if let Some(slot) = coverage.get_mut(index) {
            *slot = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    });
    Some(RasterGlyph {
        width,
        height,
        left: bounds.min.x as i32,
        top: bounds.min.y as i32,
        coverage,
    })
}
