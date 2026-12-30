//! 终端会话管理器：多标签注册表、活动会话切换与输入/尺寸/字号命令。
//!
//! 按职责拆分：`registry` 负责注册表与标签快照，`open` 负责打开 SSH /
//! 容器会话，`commands` 负责用户命令派发，`modes` 负责尺寸 / 字号 / 输入模式状态。

mod commands;
mod modes;
mod open;
mod registry;

pub use commands::{clear, close, resize, scroll_page, scroll_wheel, select_tab, send_input, zoom};
pub use modes::{app_cursor_keys, bracketed_paste, screen_text};
pub use open::{open, open_container, open_new};
pub use registry::init;

pub(super) use modes::{font_size, last_size, publish_screen, reset_input_modes, set_font_size};
pub(super) use registry::{finish_session, is_active};

pub(super) enum Command {
    Output(Vec<u8>),
    Input(Vec<u8>),
    Resize(u32, u32),
    Refresh,
    Clear,
    Zoom(i32),
    ScrollPage(i32),
    Scroll(i32),
    Close,
    Eof,
}
