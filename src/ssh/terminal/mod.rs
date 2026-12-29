//! SSH 终端（二期）：屏幕模型、ANSI/VT 解析、渲染与 PTY 会话。

mod ansi;
mod cell;
mod csi;
mod input;
mod launch;
mod manager;
mod paint;
mod render;
mod screen;
mod scroll;
mod session;
mod sgr;

#[cfg(test)]
mod tests;

pub use input::{encode_key, paste_bytes};
pub use manager::{
    clear, close, init, open, open_container, open_new, resize, screen_text, scroll_page,
    scroll_wheel, select_tab, send_input, zoom,
};
