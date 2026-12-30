use crate::host_switch::probe::connect_and_update;
use crate::host_switch::{cancel_picker, send_msg, switch_to, HostForm};
use crate::hosts::{self, HostConfig, HostKind, SshConfig};
use crate::i18n::{t, trf};
use crate::models::Msg;
use crate::ui_state::SharedState;

use super::normalize::{apply_normalized, normalize};

/// 保存主机表单（新增 / 编辑）。成功后自动连接。
pub fn save_host(state: SharedState, form: HostForm) {
    match apply_form(&state, form) {
        Ok((id, was_active_edit)) => {
            cancel_picker(&state);
            send_msg(&state, Msg::HostFormBusy(false));
            send_msg(&state, Msg::HostFormStatus(t("Saved")));
            send_msg(&state, Msg::HostDialogClose);
            send_msg(&state, Msg::HostsChanged);
            if was_active_edit {
                switch_to(state, id, true);
            } else {
                let state_s = state.clone();
                if let Ok(s) = state.lock() {
                    s.rt.spawn(async move {
                        let _ = connect_and_update(&state_s, &id, true).await;
                    });
                }
            }
        }
        Err(e) => {
            send_msg(&state, Msg::HostFormBusy(false));
            send_msg(&state, Msg::HostFormStatus(e));
        }
    }
}

fn apply_form(state: &SharedState, form: HostForm) -> Result<(String, bool), String> {
    let is_local = form.id.as_deref() == Some("local");
    let normalized = if is_local {
        None
    } else {
        Some(normalize(&form)?)
    };

    let Ok(mut s) = state.lock() else {
        return Err(t("State lock failed"));
    };
    match form.id.as_deref() {
        Some("local") => {
            let label = form.label.trim();
            if label.is_empty() {
                return Err(t("Host name cannot be empty"));
            }
            let mut cfg = s
                .hosts
                .get("local")
                .ok_or_else(|| t("Local host not found"))?
                .config
                .clone();
            cfg.label = label.to_string();
            s.hosts.update(cfg)?;
            let _ = s.hosts.save();
            Ok(("local".into(), false))
        }
        Some(id) => {
            let n = normalized.expect("非本机必有归一结果");
            let active = s.hosts.active_id() == id;
            let mut cfg = s
                .hosts
                .get(id)
                .ok_or_else(|| t("Host not found"))?
                .config
                .clone();
            // 保留表单里没有暴露的 v2 字段（user / 证书 / 跳板 / 高级指令 / 认证方式）。
            let mut ssh = cfg.ssh.unwrap_or_else(SshConfig::default);
            apply_normalized(&mut ssh, &n);
            cfg.label = n.label;
            cfg.kind = HostKind::Ssh;
            cfg.ssh = Some(ssh);
            cfg.validate()?;
            let reconnect = s.hosts.update(cfg)?;
            let _ = s.hosts.save();
            Ok((id.to_string(), active && reconnect))
        }
        None => {
            let n = normalized.expect("新增 SSH 主机必有归一结果");
            // 同一别名重复添加只会得到两行一模一样的机器，直接拦下并说明。
            if let Some(existing) = s.hosts.iter().find(|h| {
                h.config
                    .ssh
                    .as_ref()
                    .is_some_and(|ssh| ssh.destination.eq_ignore_ascii_case(&n.destination))
            }) {
                return Err(trf(
                    "A host with the same target already exists: {0}",
                    &[&existing.config.label],
                ));
            }
            let id = hosts::new_host_id(&n.label, &n.destination);
            let mut ssh = SshConfig::default();
            apply_normalized(&mut ssh, &n);
            let cfg = HostConfig {
                id: id.clone(),
                label: n.label,
                kind: HostKind::Ssh,
                enabled: true,
                ssh: Some(ssh),
            };
            cfg.validate()?;
            s.hosts.add(cfg)?;
            let _ = s.hosts.save();
            Ok((id, false))
        }
    }
}
