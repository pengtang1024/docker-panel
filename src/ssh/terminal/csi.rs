//! CSI/控制序列处理：光标、擦除、插入/删除、滚动区与模式设置。

use vte::Params;

use super::screen::TerminalScreen;

impl TerminalScreen {
    pub(super) fn flat_params(params: &Params) -> Vec<u16> {
        let mut values = Vec::new();
        for group in params.iter() {
            values.extend_from_slice(group);
        }
        values
    }

    pub(super) fn clear_wrap(&mut self) {
        self.wrap_pending = false;
    }

    pub(super) fn move_up(&mut self, n: usize) {
        self.cursor_row = self.cursor_row.saturating_sub(n);
        self.clear_wrap();
    }

    pub(super) fn move_down(&mut self, n: usize) {
        self.cursor_row = (self.cursor_row + n).min(self.rows - 1);
        self.clear_wrap();
    }

    pub(super) fn move_right(&mut self, n: usize) {
        self.cursor_col = (self.cursor_col + n).min(self.cols - 1);
        self.clear_wrap();
    }

    pub(super) fn move_left(&mut self, n: usize) {
        self.cursor_col = self.cursor_col.saturating_sub(n);
        self.clear_wrap();
    }

    pub(super) fn cursor_position(&mut self, row: usize, col: usize) {
        let row = row.min(self.rows - 1);
        let col = col.min(self.cols - 1);
        self.cursor_row = row;
        self.cursor_col = col;
        self.clear_wrap();
    }

    pub(super) fn home(&mut self) {
        self.cursor_position(if self.origin_mode { self.scroll_top } else { 0 }, 0);
    }

    pub(super) fn erase_display(&mut self, mode: u16) {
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

    pub(super) fn erase_line(&mut self, mode: u16) {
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

    pub(super) fn insert_chars(&mut self, n: usize) {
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

    pub(super) fn delete_chars(&mut self, n: usize) {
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

    pub(super) fn erase_chars(&mut self, n: usize) {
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

    pub(super) fn insert_lines(&mut self, n: usize) {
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

    pub(super) fn delete_lines(&mut self, n: usize) {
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

    pub(super) fn set_scroll_region(&mut self, top: usize, bottom: usize) {
        let top = top.max(1).min(self.rows);
        let bottom = bottom.max(1).min(self.rows);
        if top < bottom {
            self.scroll_top = top - 1;
            self.scroll_bottom = bottom - 1;
            self.home();
        }
    }

    pub(super) fn apply_mode(&mut self, values: &[u16], enable: bool, private: bool) {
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

    pub(super) fn cursor_role_restore(
        &mut self,
        row: usize,
        col: usize,
        attrs: super::cell::Attrs,
    ) {
        self.cursor_position(row, col);
        self.attrs = attrs;
    }
}
