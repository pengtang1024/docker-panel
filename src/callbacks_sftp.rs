//! SFTP 文件页 UI 回调。

use slint::{ComponentHandle, SharedString};

use crate::hosts::HostConfig;
use crate::i18n::t;
use crate::slint_gen::{AppActions, MainWindow, SftpState};
use crate::ui_state::SharedState;

fn active_host(state: &SharedState) -> Option<HostConfig> {
    crate::lock::acquire(state, "callbacks")
        .and_then(|st| st.hosts.get(st.hosts.active_id()).map(|h| h.config.clone()))
}

pub fn bind(ui: &MainWindow, actions: &AppActions, state: &SharedState) {
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_sftp_refresh(move || {
            let Some(host) = active_host(&s) else {
                return;
            };
            let Some(ui) = ui_w.upgrade() else {
                return;
            };
            let ss = ui.global::<SftpState>();
            let path = ss.get_path().to_string();
            let path = if path.trim().is_empty() {
                ".".to_string()
            } else {
                path
            };
            crate::ssh::sftp::list(host, path, ss.get_show_hidden());
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_sftp_up(move || {
            if let (Some(host), Some(ui)) = (active_host(&s), ui_w.upgrade()) {
                crate::ssh::sftp::up(host, ui.global::<SftpState>().get_show_hidden());
            }
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_sftp_open(move || {
            let (Some(host), Some(ui)) = (active_host(&s), ui_w.upgrade()) else {
                return;
            };
            let ss = ui.global::<SftpState>();
            let selected = ss.get_selected().to_string();
            if !selected.is_empty() && ss.get_selected_is_dir() {
                crate::ssh::sftp::enter(host, selected, ss.get_show_hidden());
            }
        });
    }
    {
        let ui_w = ui.as_weak();
        actions.on_sftp_row_click(move |name: SharedString, is_dir: bool| {
            if let Some(ui) = ui_w.upgrade() {
                let ss = ui.global::<SftpState>();
                ss.set_selected(name);
                ss.set_selected_is_dir(is_dir);
            }
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_sftp_upload(move || {
            let (Some(host), Some(ui)) = (active_host(&s), ui_w.upgrade()) else {
                return;
            };
            let ss = ui.global::<SftpState>();
            crate::ssh::sftp::upload(
                host,
                ss.get_local_path().to_string(),
                ss.get_path().to_string(),
            );
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_sftp_download(move || {
            let (Some(host), Some(ui)) = (active_host(&s), ui_w.upgrade()) else {
                return;
            };
            let ss = ui.global::<SftpState>();
            crate::ssh::sftp::download(
                host,
                ss.get_selected().to_string(),
                ss.get_path().to_string(),
                ss.get_local_path().to_string(),
            );
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_sftp_mkdir(move || {
            let (Some(host), Some(ui)) = (active_host(&s), ui_w.upgrade()) else {
                return;
            };
            let ss = ui.global::<SftpState>();
            crate::ssh::sftp::mkdir(host, ss.get_action_name().to_string(), ss.get_show_hidden());
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_sftp_rename(move || {
            let (Some(host), Some(ui)) = (active_host(&s), ui_w.upgrade()) else {
                return;
            };
            let ss = ui.global::<SftpState>();
            crate::ssh::sftp::rename(
                host,
                ss.get_selected().to_string(),
                ss.get_action_name().to_string(),
                ss.get_show_hidden(),
            );
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_sftp_remove(move || {
            let (Some(host), Some(ui)) = (active_host(&s), ui_w.upgrade()) else {
                return;
            };
            let ss = ui.global::<SftpState>();
            crate::ssh::sftp::remove(
                host,
                ss.get_selected().to_string(),
                ss.get_selected_is_dir(),
            );
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_sftp_chmod(move || {
            let (Some(host), Some(ui)) = (active_host(&s), ui_w.upgrade()) else {
                return;
            };
            let ss = ui.global::<SftpState>();
            let raw = ss.get_action_name().to_string();
            let raw = raw.trim();
            let Ok(mode) = u32::from_str_radix(raw, 8) else {
                ss.set_status(SharedString::from(t("Invalid mode (e.g. 644 or 755)")));
                return;
            };
            crate::ssh::sftp::chmod(
                host,
                ss.get_selected().to_string(),
                mode & 0o7777,
                ss.get_show_hidden(),
            );
        });
    }
    {
        actions.on_sftp_cancel(crate::ssh::sftp::cancel);
    }
    {
        actions.on_sftp_cancel_job(move |id: i32| crate::ssh::sftp::cancel_job(id));
    }
    {
        actions.on_sftp_clear_jobs(crate::ssh::sftp::clear_jobs);
    }
    {
        let s = state.clone();
        actions.on_sftp_toggle_hidden(move |show_hidden: bool| {
            if let Some(host) = active_host(&s) {
                crate::ssh::sftp::toggle_hidden(host, show_hidden);
            }
        });
    }
}
