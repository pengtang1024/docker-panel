//! SSH 交互提示回传：askpass 输入 / 取消。

use slint::{ComponentHandle, SharedString};

use crate::slint_gen::{AppActions, MainWindow, SshPromptState};

pub fn bind(ui: &MainWindow, actions: &AppActions) {
    {
        let ui_w = ui.as_weak();
        actions.on_ssh_prompt_confirm(move || {
            let Some(ui) = ui_w.upgrade() else { return };
            let show_input = ui.global::<SshPromptState>().get_show_input();
            let input = ui.global::<SshPromptState>().get_input().to_string();
            {
                let ps = ui.global::<SshPromptState>();
                ps.set_open(false);
                ps.set_input(SharedString::from(""));
            }
            if show_input {
                crate::ssh::prompt::answer_secret(input);
            } else {
                crate::ssh::prompt::answer_confirm();
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        actions.on_ssh_prompt_cancel(move || {
            if let Some(ui) = ui_w.upgrade() {
                let ps = ui.global::<SshPromptState>();
                ps.set_open(false);
                ps.set_input(SharedString::from(""));
            }
            crate::ssh::prompt::answer_cancel();
        });
    }
}
