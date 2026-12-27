//! ANSI/VT 解析：`vte` 事件 → `TerminalScreen` 状态更新。

use vte::{Params, Perform};

use super::screen::TerminalScreen;
use super::sgr;

impl TerminalScreen {
    /// 喂入 PTY 输出字节；解析器状态跨调用保留。
    pub fn feed(&mut self, bytes: &[u8]) {
        let mut parser = std::mem::replace(&mut self.parser, vte::Parser::new());
        parser.advance(self, bytes);
        self.parser = parser;
        self.dirty = true;
    }
}

impl Perform for TerminalScreen {
    fn print(&mut self, c: char) {
        self.put_char(c);
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            0x07 => self.bell = true,
            0x08 => self.backspace(),
            0x09 => self.tab(),
            0x0a..=0x0c => self.index(),
            0x0d => self.carriage_return(),
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
        if ignore {
            return;
        }
        let values = Self::flat_params(params);
        let p0 = values.first().copied().unwrap_or(0);
        let n = usize::from(if p0 == 0 { 1 } else { p0 });
        let private = intermediates.first() == Some(&b'?');
        match action {
            'A' => self.move_up(n),
            'B' => self.move_down(n),
            'C' => self.move_right(n),
            'D' => self.move_left(n),
            'E' => {
                self.move_down(n);
                self.carriage_return();
            }
            'F' => {
                self.move_up(n);
                self.carriage_return();
            }
            'G' => {
                let col = usize::from(if p0 == 0 { 1 } else { p0 }) - 1;
                self.cursor_position(self.cursor_row, col);
            }
            'H' | 'f' => {
                let row = usize::from(values.first().copied().unwrap_or(1).max(1)) - 1;
                let col = usize::from(values.get(1).copied().unwrap_or(1).max(1)) - 1;
                let row = if self.origin_mode {
                    (self.scroll_top + row).min(self.scroll_bottom)
                } else {
                    row.min(self.rows - 1)
                };
                self.cursor_position(row, col);
            }
            'd' => {
                let row = usize::from(values.first().copied().unwrap_or(1).max(1)) - 1;
                let row = if self.origin_mode {
                    (self.scroll_top + row).min(self.scroll_bottom)
                } else {
                    row.min(self.rows - 1)
                };
                self.cursor_position(row, self.cursor_col);
            }
            'J' => self.erase_display(p0),
            'K' => self.erase_line(p0),
            'L' => self.insert_lines(n),
            'M' => self.delete_lines(n),
            '@' => self.insert_chars(n),
            'P' => self.delete_chars(n),
            'X' => self.erase_chars(n),
            'S' => self.scroll_up(n),
            'T' => self.scroll_down(n),
            'm' if !private => sgr::apply(&mut self.attrs, &values),
            'r' if !private => {
                let top = usize::from(values.first().copied().unwrap_or(1).max(1));
                let bottom = usize::from(values.get(1).copied().unwrap_or(self.rows as u16).max(1));
                self.set_scroll_region(top, bottom);
            }
            's' if intermediates.is_empty() => {
                self.saved_cursor = Some((self.cursor_row, self.cursor_col, self.attrs));
            }
            'u' if intermediates.is_empty() => {
                if let Some((row, col, attrs)) = self.saved_cursor {
                    self.cursor_role_restore(row, col, attrs);
                }
            }
            'h' | 'l' => self.apply_mode(&values, action == 'h', private),
            _ => {}
        }
    }

    fn esc_dispatch(&mut self, _intermediates: &[u8], ignore: bool, byte: u8) {
        if ignore {
            return;
        }
        match byte {
            b'7' => self.saved_cursor = Some((self.cursor_row, self.cursor_col, self.attrs)),
            b'8' => {
                if let Some((row, col, attrs)) = self.saved_cursor {
                    self.cursor_role_restore(row, col, attrs);
                }
            }
            b'D' => self.index(),
            b'E' => {
                self.carriage_return();
                self.index();
            }
            b'M' => self.reverse_index(),
            b'c' => self.reset(),
            b'=' => self.app_cursor_keys = true,
            b'>' => self.app_cursor_keys = false,
            _ => {}
        }
    }

    fn osc_dispatch(&mut self, params: &[&[u8]], _bell_terminated: bool) {
        let code = params
            .first()
            .and_then(|p| std::str::from_utf8(p).ok())
            .unwrap_or_default();
        if code == "0" || code == "2" {
            let title = params
                .iter()
                .skip(1)
                .map(|p| String::from_utf8_lossy(p))
                .collect::<Vec<_>>()
                .join(";");
            self.title = title;
            self.dirty = true;
        }
    }
}
