//! 主机弹窗表单：保存（新增 / 编辑）与「测试连接」。
//!
//! 表单在 Rust 侧是纯数据 [`HostForm`]，不直接依赖 Slint 生成类型；
//! 校验失败只回写弹窗状态，不落盘、不影响已有主机。

use crate::hosts::{self, HostConfig, HostKind, SshConfig};
use crate::models::Msg;
use crate::ui_state::SharedState;

use super::probe::connect_and_update;
use super::{send_msg, switch_to, HostForm, CONNECT_LOCK};

/// 保存主机表单（新增 / 编辑）。成功后自动连接。
pub fn save_host(state: SharedState, form: HostForm) {
    let result = apply_form(&state, form);
    match result {
        Ok((id, was_active_edit)) => {
            send_msg(&state, Msg::HostFormBusy(false));
            send_msg(&state, Msg::HostFormStatus("已保存".into()));
            send_msg(&state, Msg::HostDialogClose);
            send_msg(&state, Msg::HostsChanged);
            if was_active_edit {
                switch_to(state, id, true);
            } else {
                let state_s = state.clone();
                if let Ok(s) = state.lock() {
                    s.rt.spawn(async move {
                        let _ = connect_and_update(&state_s, &id).await;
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
    let label = form.label.trim().to_string();
    if label.is_empty() {
        return Err("主机名称不能为空".into());
    }
    let port: u16 = match form.port.trim() {
        "" => 22,
        raw => raw.parse().map_err(|_| "SSH 端口必须是数字".to_string())?,
    };
    let remote_socket = if form.remote_socket.trim().is_empty() {
        "/var/run/docker.sock".to_string()
    } else {
        form.remote_socket.trim().to_string()
    };
    let ssh = SshConfig {
        destination: form.destination.trim().to_string(),
        port,
        identity_file: form.identity_file.trim().to_string(),
        remote_socket,
        connect_timeout_secs: 8,
    };

    let Ok(mut s) = state.lock() else {
        return Err("状态锁失败".into());
    };
    match form.id.as_deref() {
        Some("local") => {
            let mut cfg = s.hosts.get("local").ok_or("本地主机不存在")?.config.clone();
            cfg.label = label;
            s.hosts.update(cfg)?;
            let _ = s.hosts.save();
            Ok(("local".into(), false))
        }
        Some(id) => {
            let active = s.hosts.active_id() == id;
            let mut cfg = s.hosts.get(id).ok_or("主机不存在")?.config.clone();
            cfg.label = label;
            cfg.kind = HostKind::Ssh;
            cfg.ssh = Some(ssh);
            cfg.validate()?;
            let reconnect = s.hosts.update(cfg)?;
            let _ = s.hosts.save();
            Ok((id.to_string(), active && reconnect))
        }
        None => {
            let id = hosts::new_host_id(&label, &ssh.destination);
            let cfg = HostConfig {
                id: id.clone(),
                label,
                kind: HostKind::Ssh,
                enabled: true,
                ssh: Some(ssh),
            };
            s.hosts.add(cfg)?;
            let _ = s.hosts.save();
            Ok((id, false))
        }
    }
}

/// 测试表单里的 SSH 连接，不落盘、不加入主机列表。
pub fn test_form(state: SharedState, form: HostForm) {
    send_msg(&state, Msg::HostFormBusy(true));
    let rt = match state.lock() {
        Ok(s) => s.rt.handle().clone(),
        Err(_) => {
            send_msg(&state, Msg::HostFormBusy(false));
            send_msg(&state, Msg::HostFormStatus("状态锁失败".into()));
            return;
        }
    };
    rt.spawn(async move {
        let port: u16 = match form.port.trim() {
            "" => 22,
            raw => match raw.parse() {
                Ok(p) => p,
                Err(_) => {
                    finish_form(&state, "SSH 端口必须是数字".into());
                    return;
                }
            },
        };
        let cfg = HostConfig {
            id: hosts::new_host_id("test", &form.destination),
            label: "test".into(),
            kind: HostKind::Ssh,
            enabled: true,
            ssh: Some(SshConfig {
                destination: form.destination.trim().to_string(),
                port,
                identity_file: form.identity_file.trim().to_string(),
                remote_socket: if form.remote_socket.trim().is_empty() {
                    "/var/run/docker.sock".into()
                } else {
                    form.remote_socket.trim().to_string()
                },
                connect_timeout_secs: 8,
            }),
        };
        if let Err(e) = cfg.validate() {
            finish_form(&state, e);
            return;
        }
        let _guard = CONNECT_LOCK.lock().await;
        match hosts::connect_runtime(&cfg).await {
            Ok(connected) => {
                let probe = hosts::probe(&connected.client).await;
                let text = match probe {
                    Ok(p) => format!(
                        "连接成功 · Docker v{} · {}/{} 容器",
                        if p.version.is_empty() {
                            "—"
                        } else {
                            &p.version
                        },
                        p.running,
                        p.total
                    ),
                    Err(e) => format!("SSH 已连接，但读取 Docker 信息失败: {e}"),
                };
                finish_form(&state, text);
            }
            Err(e) => finish_form(&state, format!("连接失败: {e}")),
        }
    });
}

fn finish_form(state: &SharedState, text: String) {
    send_msg(state, Msg::HostFormBusy(false));
    send_msg(state, Msg::HostFormStatus(text));
}
