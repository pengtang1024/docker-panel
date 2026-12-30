use crate::i18n::t;

use super::modes::store_size;
use super::registry::{activate_with_tx, active_input, send_tabs, sender};
use super::Command;

/// 切换标签（Slint 的 int id）。
pub fn select_tab(id: i32) {
    let Ok(id) = u64::try_from(id) else {
        return;
    };
    if let Some(tx) = sender() {
        activate_with_tx(&tx, id);
    }
}

/// 终端输入：已编码好的字节（文本 / 转义序列）。
pub fn send_input(bytes: Vec<u8>) {
    if bytes.is_empty() {
        return;
    }
    if let Some(input) = active_input() {
        let _ = input.send(Command::Input(bytes));
    }
}

/// 终端视口尺寸（像素）；会缓存最新值，供尚未创建的会话初始化使用。
pub fn resize(width: i32, height: i32) {
    if width <= 0 || height <= 0 {
        return;
    }
    let width = width as u32;
    let height = height as u32;
    store_size(width, height);
    if let Some(input) = active_input() {
        let _ = input.send(Command::Resize(width, height));
    }
}

/// 关闭当前标签；由会话线程摘除并回传标签列表。
pub fn close() {
    if let Some(input) = active_input() {
        let _ = input.send(Command::Close);
    } else if let Some(tx) = sender() {
        send_tabs(&tx, &t("Terminal closed"));
    }
}

/// 清屏（保留回滚已清空语义，由活动会话处理）。
pub fn clear() {
    if let Some(input) = active_input() {
        let _ = input.send(Command::Clear);
    }
}

/// 调整活动会话字号（±1px，范围 9–28）。
pub fn zoom(delta: i32) {
    if let Some(input) = active_input() {
        let _ = input.send(Command::Zoom(delta));
    }
}

/// 回滚一页：正数向上（更早），负数向下（回到实时）。
pub fn scroll_page(direction: i32) {
    if let Some(input) = active_input() {
        let _ = input.send(Command::ScrollPage(direction));
    }
}

/// 鼠标滚轮：按像素增量换算行数并回滚（向上为正）。
pub fn scroll_wheel(delta_px: i32) {
    let lines = super::super::input::wheel_lines(delta_px);
    if lines != 0 {
        if let Some(input) = active_input() {
            let _ = input.send(Command::Scroll(lines));
        }
    }
}
