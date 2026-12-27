//! 终端渲染：等宽字体光栅化 → RGBA 帧。
//!
//! 采用深色终端配色（与主界面深浅主题无关，终端保持一致的深底高对比）；
//! 字形按 (字符, 粗体) 缓存，每帧只做背景/字形合成，避免重复栅格化。

use std::collections::HashMap;

use ab_glyph::{Font, FontArc, FontVec, Glyph, PxScale, ScaleFont};
use fontdb::{Database, Family, Query, Stretch, Style, Weight};

use super::screen::{
    Cell, Color, TerminalScreen, ATTR_BOLD, ATTR_DIM, ATTR_HIDDEN, ATTR_INVERSE, ATTR_STRIKE,
    ATTR_UNDERLINE,
};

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

/// 终端配色（16 色 ANSI + 默认前景/背景/光标）。
pub struct Palette {
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    pub cursor: [u8; 3],
    pub ansi: [[u8; 3]; 16],
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            bg: [14, 14, 18],
            fg: [228, 228, 231],
            cursor: [244, 244, 245],
            ansi: [
                [30, 30, 36],
                [248, 113, 113],
                [74, 222, 128],
                [251, 191, 36],
                [96, 165, 250],
                [192, 132, 252],
                [34, 211, 238],
                [212, 212, 216],
                [113, 113, 122],
                [252, 165, 165],
                [134, 239, 172],
                [253, 230, 138],
                [147, 197, 253],
                [216, 180, 254],
                [103, 232, 249],
                [250, 250, 250],
            ],
        }
    }
}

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

struct Canvas {
    pixels: Vec<u8>,
    width: usize,
    height: usize,
}

impl Canvas {
    fn new(width: usize, height: usize, color: [u8; 3]) -> Self {
        let mut pixels = vec![0u8; width * height * 4];
        for chunk in pixels.as_chunks_mut::<4>().0 {
            chunk[0] = color[0];
            chunk[1] = color[1];
            chunk[2] = color[2];
            chunk[3] = 255;
        }
        Self {
            pixels,
            width,
            height,
        }
    }

    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: [u8; 3]) {
        let x0 = x.max(0) as usize;
        let y0 = y.max(0) as usize;
        let x1 = (x + w).min(self.width as i32).max(0) as usize;
        let y1 = (y + h).min(self.height as i32).max(0) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for yy in y0..y1 {
            for xx in x0..x1 {
                let index = (yy * self.width + xx) * 4;
                self.pixels[index] = color[0];
                self.pixels[index + 1] = color[1];
                self.pixels[index + 2] = color[2];
                self.pixels[index + 3] = 255;
            }
        }
    }

    fn stroke_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: [u8; 3]) {
        self.fill_rect(x, y, w, 2, color);
        self.fill_rect(x, y + h - 2, w, 2, color);
        self.fill_rect(x, y, 2, h, color);
        self.fill_rect(x + w - 2, y, 2, h, color);
    }

    fn blend_pixel(&mut self, x: i32, y: i32, color: [u8; 3], coverage: u8) {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return;
        }
        let index = (y as usize * self.width + x as usize) * 4;
        let alpha = coverage as u32;
        for (offset, channel) in color.iter().enumerate() {
            let old = self.pixels[index + offset] as u32;
            self.pixels[index + offset] =
                ((*channel as u32 * alpha + old * (255 - alpha)) / 255) as u8;
        }
        self.pixels[index + 3] = 255;
    }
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

    pub fn render(&mut self, screen: &TerminalScreen, palette: &Palette) -> Frame {
        let cols = screen.cols();
        let rows = screen.rows();
        let width = cols * self.cell_w;
        let height = rows * self.cell_h;
        let mut canvas = Canvas::new(width, height, palette.bg);

        for (row, line) in screen.grid().iter().enumerate() {
            for (col, cell) in line.iter().enumerate() {
                self.draw_cell(&mut canvas, row, col, *cell, palette);
            }
        }
        if screen.cursor_visible() {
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

    fn draw_cell(
        &mut self,
        canvas: &mut Canvas,
        row: usize,
        col: usize,
        cell: Cell,
        palette: &Palette,
    ) {
        let cell_w = self.cell_w;
        let cell_h = self.cell_h;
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
        let x0 = (col * cell_w) as i32;
        let y0 = (row * cell_h) as i32;
        canvas.fill_rect(x0, y0, cell_w as i32, cell_h as i32, bg);
        if cell.attrs.has(ATTR_UNDERLINE) {
            canvas.fill_rect(x0, y0 + cell_h as i32 - 2, cell_w as i32, 1, fg);
        }
        if cell.attrs.has(ATTR_STRIKE) {
            canvas.fill_rect(x0, y0 + (cell_h / 2) as i32, cell_w as i32, 1, fg);
        }
        if cell.ch == ' ' {
            return;
        }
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

fn resolve(color: Color, foreground: bool, palette: &Palette) -> [u8; 3] {
    match color {
        Color::Default => {
            if foreground {
                palette.fg
            } else {
                palette.bg
            }
        }
        Color::Indexed(index) => {
            if index < 16 {
                palette.ansi[index as usize]
            } else if index < 232 {
                let value = index - 16;
                let r = value / 36;
                let g = (value / 6) % 6;
                let b = value % 6;
                let level = |n: u8| -> u8 {
                    match n {
                        0 => 0,
                        1 => 95,
                        2 => 135,
                        3 => 175,
                        4 => 215,
                        _ => 255,
                    }
                };
                [level(r), level(g), level(b)]
            } else {
                let gray = 8 + (index - 232) * 10;
                [gray, gray, gray]
            }
        }
        Color::Rgb(r, g, b) => [r, g, b],
    }
}

fn mix(a: [u8; 3], b: [u8; 3], ratio: f32) -> [u8; 3] {
    let ch = |x: u8, y: u8| -> u8 {
        (x as f32 * (1.0 - ratio) + y as f32 * ratio)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [ch(a[0], b[0]), ch(a[1], b[1]), ch(a[2], b[2])]
}
