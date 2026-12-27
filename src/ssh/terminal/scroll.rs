//! 终端滚动：滚动区上/下移 + 主屏回滚。

use super::cell::SCROLLBACK_LIMIT;
use super::screen::TerminalScreen;

impl TerminalScreen {
    /// 纯文本快照（复制当前屏用）。
    pub fn text(&self) -> String {
        let mut out = String::new();
        for row in self.grid() {
            for cell in row {
                out.push(cell.ch);
            }
            out.push('\n');
        }
        out
    }

    /// 清屏 / 清回滚，保留标题与输入模式（工具栏「清屏」）。
    pub(crate) fn clear_view(&mut self) {
        let blank = self.blank_row();
        if self.using_alt {
            self.alt = vec![blank; self.rows];
        } else {
            self.main = vec![blank; self.rows];
            self.scrollback.clear();
        }
        self.cursor_row = 0;
        self.cursor_col = 0;
        self.wrap_pending = false;
        self.dirty = true;
    }

    pub(crate) fn scroll_up(&mut self, n: usize) {
        let top = self.scroll_top.min(self.rows - 1);
        let bottom = self.scroll_bottom.min(self.rows - 1);
        if top > bottom {
            return;
        }
        let region = bottom - top + 1;
        let n = n.min(region);
        if !self.using_alt && top == 0 {
            for _ in 0..n {
                if let Some(line) = self.main.get(top).cloned() {
                    self.scrollback.push_back(line);
                    if self.scrollback.len() > SCROLLBACK_LIMIT {
                        self.scrollback.pop_front();
                    }
                }
            }
        }
        let blank = self.blank();
        let cols = self.cols;
        let using_alt = self.using_alt;
        let grid = if using_alt {
            &mut self.alt
        } else {
            &mut self.main
        };
        for _ in 0..n {
            grid.remove(top);
            grid.insert(bottom, vec![blank; cols]);
        }
        self.dirty = true;
    }

    pub(crate) fn scroll_down(&mut self, n: usize) {
        let top = self.scroll_top.min(self.rows - 1);
        let bottom = self.scroll_bottom.min(self.rows - 1);
        if top > bottom {
            return;
        }
        let region = bottom - top + 1;
        let n = n.min(region);
        let blank = self.blank();
        let cols = self.cols;
        let using_alt = self.using_alt;
        let grid = if using_alt {
            &mut self.alt
        } else {
            &mut self.main
        };
        for _ in 0..n {
            grid.insert(top, vec![blank; cols]);
            grid.remove(bottom + 1);
        }
        self.dirty = true;
    }
}
