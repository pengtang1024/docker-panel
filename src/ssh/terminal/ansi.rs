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

    fn flat_params(params: &Params) -> Vec<u16> {
        let mut values = Vec::new();
        for group in params.iter() {
            values.extend_from_slice(group);
        }
        values
    }

    fn clear_wrap(&mut self) {
        self.wrap_pending = false;
    }

    fn move_up(&mut self, n: usize) {
        self.cursor_row = self.cursor_row.saturating_sub(n);
        self.clear_wrap();
    }

    fn move_down(&mut self, n: usize) {
        self.cursor_row = (self.cursor_row + n).min(self.rows - 1);
        self.clear_wrap();
    }

    fn move_right(&mut self, n: usize) {
        self.cursor_col = (self.cursor_col + n).min(self.cols - 1);
        self.clear_wrap();
    }

    fn move_left(&mut self, n: usize) {
        self.cursor_col = self.cursor_col.saturating_sub(n);
        self.clear_wrap();
    }

    fn cursor_position(&mut self, row: usize, col: usize) {
        let row = row.min(self.rows - 1);
        let col = col.min(self.cols - 1);
        self.cursor_row = row;
        self.cursor_col = col;
        self.clear_wrap();
    }

    fn home(&mut self) {
        self.cursor_position(if self.origin_mode { self.scroll_top } else { 0 }, 0);
    }

    fn erase_display(&mut self, mode: u16) {
        let blank = self.blank();
        let cols = self.cols;
        let rows = self.rows;
        let row = self.cursor_row;
        let col = self.cursor_col;
        let using_alt = self.using_alt;
        match mode {
            0 => {
                let grid = self.grid_mut();
                if let Some(line) = grid.get_mut(row) {
                    for cell in line.iter_mut().skip(col) {
                        *cell = blank;
                    }
                }
                for line in grid.iter_mut().skip(row + 1).take(rows) {
                    line.fill(blank);
                }
            }
            1 => {
                let grid = self.grid_mut();
                for line in grid.iter_mut().take(row) {
                    line.fill(blank);
                }
                if let Some(line) = grid.get_mut(row) {
                    for cell in line.iter_mut().take(col + 1) {
                        *cell = blank;
                    }
                }
            }
            2 | 3 => {
                for line in self.grid_mut().iter_mut().take(rows) {
                    line.fill(blank);
                }
                if mode == 3 && !using_alt {
                    self.scrollback.clear();
                }
            }
            _ => {}
        }
        let _ = cols;
        self.dirty = true;
    }

    fn erase_line(&mut self, mode: u16) {
        let blank = self.blank();
        let row = self.cursor_row;
        let col = self.cursor_col;
        let grid = self.grid_mut();
        let Some(line) = grid.get_mut(row) else {
            return;
        };
        match mode {
            0 => {
                for cell in line.iter_mut().skip(col) {
                    *cell = blank;
                }
            }
            1 => {
                for cell in line.iter_mut().take(col + 1) {
                    *cell = blank;
                }
            }
            2 => {
                let cols = line.len();
                line.fill(blank);
                let _ = cols;
            }
            _ => {}
        }
        self.dirty = true;
    }

    fn insert_chars(&mut self, n: usize) {
        let blank = self.blank();
        let col = self.cursor_col;
        let cols = self.cols;
        let row = self.cursor_row;
        let grid = self.grid_mut();
        if let Some(line) = grid.get_mut(row) {
            for _ in 0..n.min(cols.saturating_sub(col)) {
                line.insert(col, blank);
                line.pop();
            }
        }
        self.dirty = true;
    }

    fn delete_chars(&mut self, n: usize) {
        let blank = self.blank();
        let col = self.cursor_col;
        let cols = self.cols;
        let row = self.cursor_row;
        let grid = self.grid_mut();
        if let Some(line) = grid.get_mut(row) {
            for _ in 0..n.min(cols.saturating_sub(col)) {
                line.remove(col);
                line.push(blank);
            }
        }
        self.dirty = true;
    }

    fn erase_chars(&mut self, n: usize) {
        let blank = self.blank();
        let col = self.cursor_col;
        let row = self.cursor_row;
        let grid = self.grid_mut();
        if let Some(line) = grid.get_mut(row) {
            for cell in line.iter_mut().skip(col).take(n) {
                *cell = blank;
            }
        }
        self.dirty = true;
    }

    fn insert_lines(&mut self, n: usize) {
        let top = self.cursor_row.max(self.scroll_top);
        let bottom = self.scroll_bottom.min(self.rows - 1);
        if top > bottom {
            return;
        }
        let blank = self.blank_row();
        let grid = self.grid_mut();
        for _ in 0..n.min(bottom - top + 1) {
            grid.remove(bottom);
            grid.insert(top, blank.clone());
        }
        self.dirty = true;
    }

    fn delete_lines(&mut self, n: usize) {
        let top = self.cursor_row.max(self.scroll_top);
        let bottom = self.scroll_bottom.min(self.rows - 1);
        if top > bottom {
            return;
        }
        let blank = self.blank_row();
        let grid = self.grid_mut();
        for _ in 0..n.min(bottom - top + 1) {
            grid.remove(top);
            grid.insert(bottom, blank.clone());
        }
        self.dirty = true;
    }

    fn set_scroll_region(&mut self, top: usize, bottom: usize) {
        let top = top.max(1).min(self.rows);
        let bottom = bottom.max(1).min(self.rows);
        if top < bottom {
            self.scroll_top = top - 1;
            self.scroll_bottom = bottom - 1;
            self.home();
        }
    }

    fn apply_mode(&mut self, values: &[u16], enable: bool, private: bool) {
        for &mode in values {
            if private {
                match (mode, enable) {
                    (25, true) => self.cursor_visible = true,
                    (25, false) => self.cursor_visible = false,
                    (7, true) => self.auto_wrap = true,
                    (7, false) => self.auto_wrap = false,
                    (6, true) => self.origin_mode = true,
                    (6, false) => self.origin_mode = false,
                    (1, true) => self.app_cursor_keys = true,
                    (1, false) => self.app_cursor_keys = false,
                    (2004, true) => self.bracketed_paste = true,
                    (2004, false) => self.bracketed_paste = false,
                    (47, true) => self.set_alt_screen(true, false),
                    (47, false) => self.set_alt_screen(false, false),
                    (1047, true) => self.set_alt_screen(true, false),
                    (1047, false) => self.set_alt_screen(false, false),
                    (1049, true) => self.set_alt_screen(true, true),
                    (1049, false) => self.set_alt_screen(false, true),
                    _ => {}
                }
            } else if mode == 4 {
                self.insert_mode = enable;
            }
        }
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

impl TerminalScreen {
    fn cursor_role_restore(&mut self, row: usize, col: usize, attrs: super::screen::Attrs) {
        self.cursor_position(row, col);
        self.attrs = attrs;
    }
}
