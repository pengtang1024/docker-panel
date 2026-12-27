//! 终端屏幕模型：单元格缓冲、光标、滚动区、回滚与备用屏。
//!
//! 纯数据结构与基础编辑操作；ANSI/VT 解析放在 `ansi.rs`，渲染放在 `render.rs`。
//! 列/行从 1 开始换算只发生在 `ansi.rs`，这里统一使用 0 基下标。

use std::collections::VecDeque;

use unicode_width::UnicodeWidthChar;

use super::cell::{Attrs, Cell, Color};

/// 一屏终端内容 + 解析/呈现所需的状态。
pub(crate) struct TerminalScreen {
    pub(crate) cols: usize,
    pub(crate) rows: usize,
    pub(crate) main: Vec<Vec<Cell>>,
    pub(crate) alt: Vec<Vec<Cell>>,
    pub(crate) using_alt: bool,
    pub(crate) scrollback: VecDeque<Vec<Cell>>,
    pub(crate) cursor_row: usize,
    pub(crate) cursor_col: usize,
    pub(crate) saved_cursor: Option<(usize, usize, Attrs)>,
    pub(crate) main_saved_cursor: Option<(usize, usize, Attrs)>,
    pub(crate) attrs: Attrs,
    pub(crate) scroll_top: usize,
    pub(crate) scroll_bottom: usize,
    pub(crate) wrap_pending: bool,
    pub(crate) auto_wrap: bool,
    pub(crate) origin_mode: bool,
    pub(crate) insert_mode: bool,
    pub(crate) cursor_visible: bool,
    pub(crate) bracketed_paste: bool,
    pub(crate) app_cursor_keys: bool,
    pub(crate) title: String,
    pub(crate) dirty: bool,
    pub(crate) bell: bool,
    pub(crate) parser: vte::Parser,
}

impl TerminalScreen {
    pub fn new(cols: usize, rows: usize) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        Self {
            cols,
            rows,
            main: blank_grid(cols, rows),
            alt: blank_grid(cols, rows),
            using_alt: false,
            scrollback: VecDeque::new(),
            cursor_row: 0,
            cursor_col: 0,
            saved_cursor: None,
            main_saved_cursor: None,
            attrs: Attrs::default(),
            scroll_top: 0,
            scroll_bottom: rows - 1,
            wrap_pending: false,
            auto_wrap: true,
            origin_mode: false,
            insert_mode: false,
            cursor_visible: true,
            bracketed_paste: false,
            app_cursor_keys: false,
            title: String::new(),
            dirty: true,
            bell: false,
            parser: vte::Parser::new(),
        }
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn grid(&self) -> &[Vec<Cell>] {
        if self.using_alt {
            &self.alt
        } else {
            &self.main
        }
    }

    pub(crate) fn grid_mut(&mut self) -> &mut Vec<Vec<Cell>> {
        if self.using_alt {
            &mut self.alt
        } else {
            &mut self.main
        }
    }

    pub fn cursor(&self) -> (usize, usize) {
        (self.cursor_row, self.cursor_col)
    }

    pub fn cursor_visible(&self) -> bool {
        self.cursor_visible
    }

    pub fn bracketed_paste(&self) -> bool {
        self.bracketed_paste
    }

    pub fn app_cursor_keys(&self) -> bool {
        self.app_cursor_keys
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    /// 取出并清除「内容已变化」标记（渲染节流用）。
    pub fn take_dirty(&mut self) -> bool {
        std::mem::replace(&mut self.dirty, false)
    }

    pub fn take_bell(&mut self) -> bool {
        std::mem::replace(&mut self.bell, false)
    }

    /// 纯文本快照（复制整屏用）。
    pub(crate) fn blank(&self) -> Cell {
        Cell {
            ch: ' ',
            attrs: Attrs {
                fg: Color::Default,
                bg: self.attrs.bg,
                flags: 0,
            },
        }
    }

    pub(crate) fn blank_row(&self) -> Vec<Cell> {
        vec![self.blank(); self.cols]
    }

    /// 把屏幕清空并重置（RIS / 同尺寸重建）。
    pub(crate) fn reset(&mut self) {
        self.main = blank_grid(self.cols, self.rows);
        self.alt = blank_grid(self.cols, self.rows);
        self.using_alt = false;
        self.scrollback.clear();
        self.cursor_row = 0;
        self.cursor_col = 0;
        self.saved_cursor = None;
        self.main_saved_cursor = None;
        self.attrs = Attrs::default();
        self.scroll_top = 0;
        self.scroll_bottom = self.rows - 1;
        self.wrap_pending = false;
        self.auto_wrap = true;
        self.origin_mode = false;
        self.insert_mode = false;
        self.cursor_visible = true;
        self.bracketed_paste = false;
        self.app_cursor_keys = false;
        self.title.clear();
        self.parser = vte::Parser::new();
        self.dirty = true;
    }

    /// 调整可视区；保持左上内容、裁剪/补空，重置滚动区并夹住光标。
    pub fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if cols == self.cols && rows == self.rows {
            return;
        }
        self.main = resize_grid(&self.main, cols, rows);
        self.alt = resize_grid(&self.alt, cols, rows);
        self.cols = cols;
        self.rows = rows;
        self.scroll_top = 0;
        self.scroll_bottom = rows - 1;
        self.cursor_row = self.cursor_row.min(rows - 1);
        self.cursor_col = self.cursor_col.min(cols - 1);
        self.wrap_pending = false;
        self.dirty = true;
    }

    pub(crate) fn wrap_if_pending(&mut self) {
        if self.wrap_pending {
            self.wrap_pending = false;
            self.cursor_col = 0;
            self.index();
        }
    }

    pub(crate) fn put_char(&mut self, c: char) {
        if self.wrap_pending {
            self.wrap_if_pending();
        }
        if self.cursor_col >= self.cols {
            self.cursor_col = 0;
            self.index();
        }
        let width = c.width().unwrap_or(0);
        if width == 0 {
            return; // 组合字符暂不叠加到前一格
        }
        if width == 2 && self.auto_wrap && self.cursor_col + 1 >= self.cols && self.cursor_col > 0 {
            self.cursor_col = 0;
            self.index();
        }
        let cell = Cell {
            ch: c,
            attrs: self.attrs,
        };
        let blank = self.blank();
        if self.insert_mode {
            let col = self.cursor_col;
            let row = self.cursor_row;
            let cols = self.cols;
            let grid = self.grid_mut();
            if let Some(line) = grid.get_mut(row) {
                for _ in 0..width.min(cols - col) {
                    line.insert(col, blank);
                    line.pop();
                }
            }
        }
        let cols = self.cols;
        let row = self.cursor_row;
        let col = self.cursor_col;
        let grid = self.grid_mut();
        if let Some(line) = grid.get_mut(row) {
            if let Some(slot) = line.get_mut(col) {
                *slot = cell;
            }
            if width == 2 {
                if let Some(next) = line.get_mut(col + 1) {
                    *next = blank;
                }
            }
        }
        let advance = width.min(cols - col);
        self.cursor_col += advance;
        if self.cursor_col >= cols {
            if self.auto_wrap {
                self.cursor_col = cols - 1;
                self.wrap_pending = true;
            } else {
                self.cursor_col = cols - 1;
            }
        }
        self.dirty = true;
    }

    /// 换行（不回到列首，CR 由控制字符单独处理）。
    pub(crate) fn index(&mut self) {
        if self.cursor_row == self.scroll_bottom {
            self.scroll_up(1);
        } else if self.cursor_row + 1 < self.rows {
            self.cursor_row += 1;
        }
        self.wrap_pending = false;
    }

    pub(crate) fn reverse_index(&mut self) {
        if self.cursor_row == self.scroll_top {
            self.scroll_down(1);
        } else if self.cursor_row > 0 {
            self.cursor_row -= 1;
        }
        self.wrap_pending = false;
    }

    pub(crate) fn carriage_return(&mut self) {
        self.cursor_col = 0;
        self.wrap_pending = false;
    }

    pub(crate) fn backspace(&mut self) {
        if self.cursor_col > 0 {
            self.cursor_col -= 1;
        }
        self.wrap_pending = false;
    }

    pub(crate) fn tab(&mut self) {
        let next = ((self.cursor_col / 8) + 1) * 8;
        self.cursor_col = next.min(self.cols - 1);
        self.wrap_pending = false;
    }

    /// 进入/退出备用屏（DECSET 1049 / 47）。
    pub(crate) fn set_alt_screen(&mut self, enable: bool, save_cursor: bool) {
        if enable == self.using_alt {
            return;
        }
        if enable {
            if save_cursor {
                self.main_saved_cursor = Some((self.cursor_row, self.cursor_col, self.attrs));
            }
            self.using_alt = true;
            self.alt = blank_grid(self.cols, self.rows);
            self.cursor_row = 0;
            self.cursor_col = 0;
            self.wrap_pending = false;
        } else {
            self.using_alt = false;
            if save_cursor {
                if let Some((row, col, attrs)) = self.main_saved_cursor.take() {
                    self.cursor_row = row.min(self.rows - 1);
                    self.cursor_col = col.min(self.cols - 1);
                    self.attrs = attrs;
                }
            }
            self.wrap_pending = false;
        }
        self.scroll_top = 0;
        self.scroll_bottom = self.rows - 1;
        self.dirty = true;
    }
}

fn blank_grid(cols: usize, rows: usize) -> Vec<Vec<Cell>> {
    vec![vec![Cell::default(); cols]; rows]
}

fn resize_grid(grid: &[Vec<Cell>], cols: usize, rows: usize) -> Vec<Vec<Cell>> {
    let mut out = blank_grid(cols, rows);
    for (row, target) in out.iter_mut().enumerate().take(rows) {
        if let Some(source) = grid.get(row) {
            for (col, cell) in target.iter_mut().enumerate().take(cols) {
                if let Some(src) = source.get(col) {
                    *cell = *src;
                }
            }
        }
    }
    out
}
