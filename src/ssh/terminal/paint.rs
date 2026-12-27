//! 终端调色板、颜色解析与 RGBA 画布。

use super::cell::Color;

/// 终端配色（16 色 ANSI + 默认前景/背景/光标）。
pub(super) struct Palette {
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    pub cursor: [u8; 3],
    pub ansi: [[u8; 3]; 16],
}

impl Palette {
    pub(super) fn dark() -> Self {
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

pub(super) struct Canvas {
    pub pixels: Vec<u8>,
    width: usize,
    height: usize,
}

impl Canvas {
    pub(super) fn new(width: usize, height: usize, color: [u8; 3]) -> Self {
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

    pub(super) fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: [u8; 3]) {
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

    pub(super) fn stroke_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: [u8; 3]) {
        self.fill_rect(x, y, w, 2, color);
        self.fill_rect(x, y + h - 2, w, 2, color);
        self.fill_rect(x, y, 2, h, color);
        self.fill_rect(x + w - 2, y, 2, h, color);
    }

    pub(super) fn blend_pixel(&mut self, x: i32, y: i32, color: [u8; 3], coverage: u8) {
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

pub(super) fn resolve(color: Color, foreground: bool, palette: &Palette) -> [u8; 3] {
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

pub(super) fn mix(a: [u8; 3], b: [u8; 3], ratio: f32) -> [u8; 3] {
    let ch = |x: u8, y: u8| -> u8 {
        (x as f32 * (1.0 - ratio) + y as f32 * ratio)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [ch(a[0], b[0]), ch(a[1], b[1]), ch(a[2], b[2])]
}
