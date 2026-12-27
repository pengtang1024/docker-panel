//! SSH 终端（二期）：屏幕模型、ANSI/VT 解析、渲染与 PTY 会话。

mod ansi;
mod input;
mod manager;
mod render;
mod screen;
mod session;
mod sgr;

#[cfg(test)]
mod tests;

pub use input::{encode_key, paste_bytes};
pub use manager::{
    clear, close, init, open, open_new, resize, screen_text, select_tab, send_input, zoom,
};
