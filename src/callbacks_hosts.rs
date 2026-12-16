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
        let ui_w = ui.as_weak();
        actions.on_host_add_open(move || {
            let Some(ui) = ui_w.upgrade() else { return };
            let hs = ui.global::<HostsState>();
            hs.set_editing(false);
            hs.set_dialog_open(true);
            hs.set_form_is_local(false);
            hs.set_form_id(SharedString::from(""));
            hs.set_form_label(SharedString::from(""));
            hs.set_form_destination(SharedString::from(""));
            hs.set_form_port(SharedString::from("22"));
            hs.set_form_identity(SharedString::from(""));
            hs.set_form_socket(SharedString::from("/var/run/docker.sock"));
            hs.set_form_status(SharedString::from(""));
            hs.set_form_busy(false);
            hs.set_form_confirm_delete(false);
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
            hs.set_form_id(SharedString::from(cfg.id.as_str()));
            hs.set_form_label(SharedString::from(cfg.label.as_str()));
            if let Some(ssh) = cfg.ssh.as_ref() {
                hs.set_form_destination(SharedString::from(ssh.destination.as_str()));
                hs.set_form_port(SharedString::from(ssh.port.to_string()));
                hs.set_form_identity(SharedString::from(ssh.identity_file.as_str()));
                hs.set_form_socket(SharedString::from(ssh.remote_socket.as_str()));
            } else {
                hs.set_form_destination(SharedString::from(""));
                hs.set_form_port(SharedString::from("22"));
                hs.set_form_identity(SharedString::from(""));
                hs.set_form_socket(SharedString::from("/var/run/docker.sock"));
            }
            hs.set_form_status(SharedString::from(""));
            hs.set_form_busy(false);
            hs.set_form_confirm_delete(false);
        });
    }
    {
        let ui_w = ui.as_weak();
        actions.on_host_dialog_close(move || {
            if let Some(ui) = ui_w.upgrade() {
                ui.global::<HostsState>().set_dialog_open(false);
            }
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
