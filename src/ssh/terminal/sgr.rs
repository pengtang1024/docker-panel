//! SGR（Select Graphic Rendition）属性处理。

use super::screen::{
    Attrs, Color, ATTR_BLINK, ATTR_BOLD, ATTR_DIM, ATTR_HIDDEN, ATTR_INVERSE, ATTR_ITALIC,
    ATTR_STRIKE, ATTR_UNDERLINE,
};

/// 按 `CSI ... m` 的参数序列更新属性。参数为空等同 `0`。
pub(super) fn apply(attrs: &mut Attrs, values: &[u16]) {
    if values.is_empty() {
        *attrs = Attrs::default();
        return;
    }
    let mut i = 0;
    while i < values.len() {
        let value = values[i];
        match value {
            0 => *attrs = Attrs::default(),
            1 => attrs.flags |= ATTR_BOLD,
            2 => attrs.flags |= ATTR_DIM,
            3 => attrs.flags |= ATTR_ITALIC,
            4 => attrs.flags |= ATTR_UNDERLINE,
            5 | 6 => attrs.flags |= ATTR_BLINK,
            7 => attrs.flags |= ATTR_INVERSE,
            8 => attrs.flags |= ATTR_HIDDEN,
            9 => attrs.flags |= ATTR_STRIKE,
            21 | 22 => attrs.flags &= !(ATTR_BOLD | ATTR_DIM),
            23 => attrs.flags &= !ATTR_ITALIC,
            24 => attrs.flags &= !ATTR_UNDERLINE,
            25 => attrs.flags &= !ATTR_BLINK,
            27 => attrs.flags &= !ATTR_INVERSE,
            28 => attrs.flags &= !ATTR_HIDDEN,
            29 => attrs.flags &= !ATTR_STRIKE,
            30..=37 => attrs.fg = Color::Indexed((value - 30) as u8),
            38 => {
                if let Some((color, used)) = extended(values, i + 1) {
                    attrs.fg = color;
                    i += used;
                }
            }
            39 => attrs.fg = Color::Default,
            40..=47 => attrs.bg = Color::Indexed((value - 40) as u8),
            48 => {
                if let Some((color, used)) = extended(values, i + 1) {
                    attrs.bg = color;
                    i += used;
                }
            }
            49 => attrs.bg = Color::Default,
            90..=97 => attrs.fg = Color::Indexed((value - 90 + 8) as u8),
            100..=107 => attrs.bg = Color::Indexed((value - 100 + 8) as u8),
            _ => {}
        }
        i += 1;
    }
}

/// 解析 `38;5;n` / `38;2;r;g;b` 以及冒号形式的扩展颜色；返回 (颜色, 消耗的参数数)。
fn extended(values: &[u16], start: usize) -> Option<(Color, usize)> {
    let mode = *values.get(start)?;
    match mode {
        5 => {
            let index = (*values.get(start + 1)?).min(255) as u8;
            Some((Color::Indexed(index), 2))
        }
        2 => {
            let r = (*values.get(start + 1)?).min(255) as u8;
            let g = (*values.get(start + 2)?).min(255) as u8;
            let b = (*values.get(start + 3)?).min(255) as u8;
            Some((Color::Rgb(r, g, b), 4))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_colors_and_flags() {
        let mut attrs = Attrs::default();
        apply(&mut attrs, &[1, 4, 31, 44]);
        assert!(attrs.has(ATTR_BOLD));
        assert!(attrs.has(ATTR_UNDERLINE));
        assert_eq!(attrs.fg, Color::Indexed(1));
        assert_eq!(attrs.bg, Color::Indexed(4));
        apply(&mut attrs, &[0]);
        assert_eq!(attrs, Attrs::default());
    }

    #[test]
    fn extended_colors() {
        let mut attrs = Attrs::default();
        apply(&mut attrs, &[38, 5, 200, 48, 2, 10, 20, 30]);
        assert_eq!(attrs.fg, Color::Indexed(200));
        assert_eq!(attrs.bg, Color::Rgb(10, 20, 30));
        apply(&mut attrs, &[38, 2, 1, 2, 3, 39, 49]);
        assert_eq!(attrs.fg, Color::Default);
        assert_eq!(attrs.bg, Color::Default);
    }
}
