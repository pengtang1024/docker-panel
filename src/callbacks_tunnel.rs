//! 隧道页 UI 回调。

use slint::ComponentHandle;

use crate::hosts::HostConfig;
use crate::slint_gen::{AppActions, MainWindow, TunnelState};
use crate::ui_state::SharedState;

fn active_host(state: &SharedState) -> Option<HostConfig> {
    crate::lock::acquire(state, "callbacks")
        .and_then(|st| st.hosts.get(st.hosts.active_id()).map(|h| h.config.clone()))
}

pub fn bind(ui: &MainWindow, actions: &AppActions, state: &SharedState) {
    {
        let s = state.clone();
        actions.on_tunnel_refresh(move || {
            if let Some(host) = active_host(&s) {
                crate::ssh::tunnel::open(host);
            }
        });
    }
    {
        let s = state.clone();
        let ui_w = ui.as_weak();
        actions.on_tunnel_save(move || {
            let (Some(host), Some(ui)) = (active_host(&s), ui_w.upgrade()) else {
                return;
            };
            let ts = ui.global::<TunnelState>();
            crate::ssh::tunnel::save(
                host,
                crate::ssh::tunnel::SaveForm {
                    edit_id: ts.get_edit_id().to_string(),
                    kind: ts.get_kind().to_string(),
                    bind_host: ts.get_bind_host().to_string(),
                    bind_port: ts.get_bind_port().to_string(),
                    target_host: ts.get_target_host().to_string(),
                    target_port: ts.get_target_port().to_string(),
                    auto_start: ts.get_auto_start(),
                },
            );
        });
    }
    {
        let s = state.clone();
        actions.on_tunnel_start(move |id| {
            if let Some(host) = active_host(&s) {
                crate::ssh::tunnel::start(host, id.to_string());
            }
        });
    }
    {
        actions.on_tunnel_stop(move |id| {
            crate::ssh::tunnel::stop(id.to_string());
        });
    }
    {
        actions.on_tunnel_delete(move |id| {
            crate::ssh::tunnel::delete(id.to_string());
        });
    }
}
