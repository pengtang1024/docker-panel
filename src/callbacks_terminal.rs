//! SSH 终端 UI 回调：打开/关闭/标签/键盘/尺寸/复制粘贴/清屏/字号。

use slint::{ComponentHandle, SharedString};

use crate::slint_gen::{AppActions, MainWindow, TerminalState, UiState};
use crate::ui_state::SharedState;

pub fn bind(ui: &MainWindow, actions: &AppActions, state: &SharedState) {
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_terminal_open(move || {
            let host = crate::lock::acquire(&s, "callbacks")
                .and_then(|st| st.hosts.get(st.hosts.active_id()).map(|h| h.config.clone()));
            if let Some(host) = host {
                crate::ssh::terminal::open(host);
            }
            if let Some(ui) = ui_w.upgrade() {
                let ts = ui.global::<TerminalState>();
                ts.set_focus_request(ts.get_focus_request() + 1);
            }
        });
    }
    {
        let s = state.clone();
        actions.on_terminal_new_tab(move || {
            open_new_tab(&s);
        });
    }
    {
        actions.on_terminal_close(move || {
            crate::ssh::terminal::close();
        });
    }
    {
        actions.on_terminal_tab_select(move |id: i32| {
            crate::ssh::terminal::select_tab(id);
        });
    }
    {
        actions.on_terminal_copy(copy_screen);
    }
    {
        actions.on_terminal_paste(paste_clipboard);
    }
    {
        actions.on_terminal_clear(crate::ssh::terminal::clear);
    }
    {
        actions.on_terminal_zoom(move |delta: i32| crate::ssh::terminal::zoom(delta));
    }
    {
        actions.on_terminal_scroll(move |delta: i32| crate::ssh::terminal::scroll_wheel(delta));
    }
    {
        let s = state.clone();
        actions.on_terminal_key(
            move |text: SharedString, ctrl: bool, alt: bool, shift: bool| {
                let text = text.to_string();
                if shift && text == "\u{F72C}" {
                    crate::ssh::terminal::scroll_page(1);
                    return;
                }
                if shift && text == "\u{F72D}" {
                    crate::ssh::terminal::scroll_page(-1);
                    return;
                }
                if ctrl && shift {
                    if text.eq_ignore_ascii_case("c") {
                        copy_screen();
                        return;
                    }
                    if text.eq_ignore_ascii_case("v") {
                        paste_clipboard();
                        return;
                    }
                    if text.eq_ignore_ascii_case("t") {
                        open_new_tab(&s);
                        return;
                    }
                    if text.eq_ignore_ascii_case("l") {
                        crate::ssh::terminal::clear();
                        return;
                    }
                }
                let bytes = crate::ssh::terminal::encode_key(&text, ctrl, alt, shift);
                crate::ssh::terminal::send_input(bytes);
            },
        );
    }
    {
        actions.on_terminal_resized(move |width: i32, height: i32| {
            crate::ssh::terminal::resize(width, height);
        });
    }
}

fn open_new_tab(state: &SharedState) {
    let host = crate::lock::acquire(state, "callbacks")
        .and_then(|st| st.hosts.get(st.hosts.active_id()).map(|h| h.config.clone()));
    if let Some(host) = host {
        crate::ssh::terminal::open_new(host);
    }
}

fn copy_screen() {
    let text = crate::ssh::terminal::screen_text();
    match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(text)) {
        Ok(()) => {}
        Err(error) => eprintln!("[terminal] copy failed: {error}"),
    }
}

fn paste_clipboard() {
    match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text()) {
        Ok(text) => {
            let bytes = crate::ssh::terminal::paste_bytes(&text);
            crate::ssh::terminal::send_input(bytes);
        }
        Err(error) => eprintln!("[terminal] paste failed: {error}"),
    }
}

/// 运行中容器「打开 Shell」：切到终端页并新建/激活容器会话。
pub fn bind_container_shell(ui: &MainWindow, actions: &AppActions, state: &SharedState) {
    // 运行中容器 → 打开 docker exec Shell：切到终端页并新建/激活容器会话。
    {
        let ui_s = ui.as_weak();
        let s = state.clone();
        actions.on_container_shell(move |row_id: SharedString| {
            let id = row_id.to_string();
            let Some(ui) = ui_s.upgrade() else { return };
            let (host, name) = {
                let Some(st) = crate::lock::acquire(&s, "callbacks_container") else {
                    return;
                };
                let host = st.hosts.get(st.hosts.active_id()).map(|h| h.config.clone());
                let name = st
                    .containers
                    .iter()
                    .find(|c| c.id == id)
                    .map(|c| c.name.clone());
                (host, name)
            };
            let (Some(host), Some(name)) = (host, name) else {
                return;
            };
            if let Some(mut st) = crate::lock::acquire(&s, "callbacks_container") {
                st.batch.clear();
                st.view = 4;
                st.persist();
            }
            ui.set_view(4);
            ui.global::<UiState>().set_batch_count(0);
            ui.global::<UiState>().set_sel_mode(false);
            ui.set_drawer_open(false);
            crate::ssh::terminal::open_container(host, id, name);
            let ts = ui.global::<TerminalState>();
            ts.set_focus_request(ts.get_focus_request() + 1);
        });
    }
}
