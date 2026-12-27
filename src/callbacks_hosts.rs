//! 多主机 UI 回调：新增 / 编辑 / 测试 / 保存 / 删除 / 切换。

use slint::{ComponentHandle, SharedString};

use crate::host_switch::{self, HostForm};
use crate::slint_gen::{AppActions, HostsState, MainWindow};
use crate::ui_state::SharedState;

pub fn bind(ui: &MainWindow, actions: &AppActions, state: &SharedState) {
    {
        let s = state.clone();
        actions.on_host_select(move |id| {
            host_switch::switch_to(s.clone(), id.to_string(), false);
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_host_add_open(move || {
            let Some(ui) = ui_w.upgrade() else { return };
            let hs = ui.global::<HostsState>();
            hs.set_editing(false);
            hs.set_dialog_open(true);
            hs.set_form_is_local(false);
            hs.set_form_advanced_open(false);
            hs.set_form_id(SharedString::from(""));
            hs.set_form_label(SharedString::from(""));
            hs.set_form_destination(SharedString::from(""));
            hs.set_form_port(SharedString::from("22"));
            hs.set_form_identity(SharedString::from(""));
            hs.set_form_socket(SharedString::from("/var/run/docker.sock"));
            hs.set_form_status(SharedString::from(""));
            hs.set_form_steps(SharedString::from(""));
            hs.set_form_busy(false);
            hs.set_form_confirm_delete(false);
            host_switch::open_picker(&s);
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_host_edit_open(move |id| {
            let Some(ui) = ui_w.upgrade() else { return };
            let cfg = s
                .lock()
                .ok()
                .and_then(|st| st.hosts.get(&id).map(|h| h.config.clone()));
            let Some(cfg) = cfg else { return };
            let hs = ui.global::<HostsState>();
            hs.set_editing(true);
            hs.set_dialog_open(true);
            hs.set_form_is_local(cfg.kind == crate::hosts::HostKind::Local);
            // 编辑已有主机时直接展开手动字段：隐藏用户当初填过的值没有意义。
            hs.set_form_advanced_open(cfg.kind != crate::hosts::HostKind::Local);
            host_switch::cancel_picker(&s);
            hs.set_form_id(SharedString::from(cfg.id.as_str()));
            let label = if cfg.kind == crate::hosts::HostKind::Local {
                crate::i18n::t("Local")
            } else {
                cfg.label.clone()
            };
            hs.set_form_label(SharedString::from(label.as_str()));
            if let Some(ssh) = cfg.ssh.as_ref() {
                hs.set_form_destination(SharedString::from(ssh.destination.as_str()));
                let port = ssh
                    .port
                    .map(|port| port.to_string())
                    .unwrap_or_else(|| "22".to_string());
                hs.set_form_port(SharedString::from(port.as_str()));
                let identity = ssh.identity_files.first().cloned().unwrap_or_default();
                hs.set_form_identity(SharedString::from(identity.as_str()));
                hs.set_form_socket(SharedString::from(ssh.remote_socket.as_str()));
            } else {
                hs.set_form_destination(SharedString::from(""));
                hs.set_form_port(SharedString::from("22"));
                hs.set_form_identity(SharedString::from(""));
                hs.set_form_socket(SharedString::from("/var/run/docker.sock"));
            }
            hs.set_form_status(SharedString::from(""));
            hs.set_form_steps(SharedString::from(""));
            hs.set_form_busy(false);
            hs.set_form_confirm_delete(false);
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_host_dialog_close(move || {
            if let Some(ui) = ui_w.upgrade() {
                ui.global::<HostsState>().set_dialog_open(false);
            }
            host_switch::cancel_picker(&s);
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_host_test(move || {
            let Some(ui) = ui_w.upgrade() else { return };
            host_switch::test_form(s.clone(), read_form(&ui));
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_host_save(move || {
            let Some(ui) = ui_w.upgrade() else { return };
            host_switch::save_host(s.clone(), read_form(&ui));
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_host_delete(move || {
            let Some(ui) = ui_w.upgrade() else { return };
            let id = ui.global::<HostsState>().get_form_id().to_string();
            if !id.is_empty() {
                host_switch::delete_host(s.clone(), id);
            }
        });
    }
    {
        let s = state.clone();
        actions.on_host_candidate_action(move |alias| {
            host_switch::candidate_action(s.clone(), alias.to_string());
        });
    }
    {
        let s = state.clone();
        actions.on_host_candidates_refresh(move || {
            host_switch::refresh_picker(&s);
        });
    }
    {
        let s = state.clone();
        actions.on_host_reprobe(move |id| {
            host_switch::reprobe_host(s.clone(), id.to_string());
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_host_remove(move |id| {
            let Some(ui) = ui_w.upgrade() else { return };
            let id = id.to_string();
            let label = s
                .lock()
                .ok()
                .and_then(|st| st.hosts.get(&id).map(|h| h.config.label.clone()))
                .unwrap_or_else(|| id.clone());
            ui.set_confirm_scope(4);
            ui.set_confirm_data(SharedString::from(id.as_str()));
            ui.set_confirm_title(SharedString::from(crate::i18n::t("Remove host")));
            ui.set_confirm_body(SharedString::from(crate::i18n::trf(
                "Remove host {0}?",
                &[&label],
            )));
            ui.set_confirm_detail(SharedString::from(crate::i18n::t(
                "The containers on that host are not affected.",
            )));
            ui.set_confirm_primary(SharedString::from(crate::i18n::t("Remove")));
            ui.set_confirm_cancel_label(SharedString::from(crate::i18n::t("Cancel")));
            ui.set_confirm_destructive(true);
            ui.set_confirm_open(true);
        });
    }
}

fn read_form(ui: &MainWindow) -> HostForm {
    let hs = ui.global::<HostsState>();
    let id = hs.get_form_id().to_string();
    HostForm {
        id: if id.is_empty() { None } else { Some(id) },
        label: hs.get_form_label().to_string(),
        destination: hs.get_form_destination().to_string(),
        port: hs.get_form_port().to_string(),
        identity_file: hs.get_form_identity().to_string(),
        remote_socket: hs.get_form_socket().to_string(),
    }
}
