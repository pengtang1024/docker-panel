//! 主机弹窗表单：保存（新增 / 编辑）与「测试连接」。
//!
//! 表单在 Rust 侧是纯数据 [`HostForm`]，不直接依赖 Slint 生成类型；
//! SSH 目标先经 [`parse_ssh_target`] 归一（粘贴整条 ssh 命令也能用），
//! 校验失败只回写弹窗状态，不落盘、不影响已有主机。

use crate::hosts::{self, HostConfig, HostKind, SshConfig};
use crate::i18n::{t, trf};
use crate::models::Msg;
use crate::ui_state::SharedState;

use super::probe::connect_and_update;
use super::target::parse_ssh_target;
use super::{send_msg, switch_to, HostForm, CONNECT_LOCK};

/// 归一后的 SSH 表单字段（去掉协议头 / 拆端口 / 补默认值）。
#[derive(Debug)]
struct Normalized {
    label: String,
    destination: String,
    port: u16,
    identity_file: String,
    remote_socket: String,
}

/// 把表单里的原始字符串归一成可校验的 SSH 参数。
fn normalize(form: &HostForm) -> Result<Normalized, String> {
    let parsed = parse_ssh_target(&form.destination);
    let destination = parsed.destination.trim().to_string();
    if destination.is_empty() {
        return Err(t("SSH target cannot be empty"));
    }
    let raw_port = parsed
        .port
        .map(|p| p.to_string())
        .unwrap_or_else(|| form.port.trim().to_string());
    let port: u16 = match raw_port.as_str() {
        "" => 22,
        raw => raw.parse().map_err(|_| t("SSH port must be a number"))?,
    };
    let identity_file = if form.identity_file.trim().is_empty() {
        parsed.identity.unwrap_or_default()
    } else {
        form.identity_file.trim().to_string()
    };
    let remote_socket = if form.remote_socket.trim().is_empty() {
        "/var/run/docker.sock".to_string()
    } else {
        form.remote_socket.trim().to_string()
    };
    let label = {
        let raw = form.label.trim();
        if raw.is_empty() {
            default_label(&destination)
        } else {
            raw.to_string()
        }
    };
    Ok(Normalized {
        label,
        destination,
        port,
        identity_file,
        remote_socket,
    })
}

/// 名称为空时从目标推导一个可读名称：`deploy@10.0.0.5:2222` → `10.0.0.5`。
fn default_label(destination: &str) -> String {
    let host = destination.rsplit('@').next().unwrap_or(destination);
    // 方括号 IPv6 先取 [...] 内部，再按冒号截端口；普通主机名直接截端口。
    let short = if let Some(open) = host.find('[') {
        let inner = &host[open + 1..];
        inner.split(']').next().unwrap_or(inner)
    } else {
        host.split(':').next().unwrap_or(host)
    };
    // 未加括号的 IPv6（root@::1）会被冒号截成空串：此时保留完整目标。
    let host = if short.trim_matches('.').is_empty() {
        host
    } else {
        short
    };
    let host = host.trim_matches('.').trim();
    if host.is_empty() {
        "SSH".to_string()
    } else {
        host.chars().take(64).collect()
    }
}

/// 保存主机表单（新增 / 编辑）。成功后自动连接。
pub fn save_host(state: SharedState, form: HostForm) {
    match apply_form(&state, form) {
        Ok((id, was_active_edit)) => {
            super::cancel_picker(&state);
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
            cfg.label = n.label;
            cfg.kind = HostKind::Ssh;
            cfg.ssh = Some(SshConfig {
                destination: n.destination,
                port: n.port,
                identity_file: n.identity_file,
                remote_socket: n.remote_socket,
                connect_timeout_secs: 8,
            });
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
            let cfg = HostConfig {
                id: id.clone(),
                label: n.label,
                kind: HostKind::Ssh,
                enabled: true,
                ssh: Some(SshConfig {
                    destination: n.destination,
                    port: n.port,
                    identity_file: n.identity_file,
                    remote_socket: n.remote_socket,
                    connect_timeout_secs: 8,
                }),
            };
            cfg.validate()?;
            s.hosts.add(cfg)?;
            let _ = s.hosts.save();
            Ok((id, false))
        }
    }
}

/// 测试表单里的 SSH 连接，不落盘、不加入主机列表。
pub fn test_form(state: SharedState, form: HostForm) {
    let n = match normalize(&form) {
        Ok(n) => n,
        Err(e) => {
            finish_form(&state, e);
            return;
        }
    };
    send_msg(&state, Msg::HostFormBusy(true));
    let rt = match state.lock() {
        Ok(s) => s.rt.handle().clone(),
        Err(_) => {
            send_msg(&state, Msg::HostFormBusy(false));
            send_msg(&state, Msg::HostFormStatus(t("State lock failed")));
            return;
        }
    };
    rt.spawn(async move {
        let cfg = HostConfig {
            id: hosts::new_host_id("test", &n.destination),
            label: "test".into(),
            kind: HostKind::Ssh,
            enabled: true,
            ssh: Some(SshConfig {
                destination: n.destination,
                port: n.port,
                identity_file: n.identity_file,
                remote_socket: n.remote_socket,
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
                    Ok(p) => {
                        let version = if p.version.is_empty() {
                            "—".to_string()
                        } else {
                            p.version
                        };
                        trf(
                            "Connection successful · Docker v{0} · {1}/{2} containers",
                            &[&version, &p.running.to_string(), &p.total.to_string()],
                        )
                    }
                    Err(e) => trf("SSH connected, but failed to read Docker info: {0}", &[&e]),
                };
                finish_form(&state, text);
            }
            Err(e) => finish_form(&state, trf("Connection failed: {0}", &[&e])),
        }
    });
}

fn finish_form(state: &SharedState, text: String) {
    send_msg(state, Msg::HostFormBusy(false));
    send_msg(state, Msg::HostFormStatus(text));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_falls_back_to_target_host() {
        assert_eq!(default_label("deploy@10.0.0.5:2222"), "10.0.0.5");
        assert_eq!(default_label("root@[::1]:22"), "::1");
        assert_eq!(default_label("prod-web"), "prod-web");
        assert_eq!(default_label("@"), "SSH");
    }

    #[test]
    fn normalize_parses_pasted_command() {
        let form = HostForm {
            destination: "ssh -p 2222 deploy@10.0.0.5".into(),
            label: String::new(),
            ..Default::default()
        };
        let n = normalize(&form).unwrap();
        assert_eq!(n.destination, "deploy@10.0.0.5");
        assert_eq!(n.port, 2222);
        assert_eq!(n.label, "10.0.0.5");
        assert_eq!(n.remote_socket, "/var/run/docker.sock");
    }

    #[test]
    fn form_port_wins_over_default_but_not_over_explicit_target_port() {
        let form = HostForm {
            destination: "deploy@10.0.0.5".into(),
            port: "2200".into(),
            ..Default::default()
        };
        assert_eq!(normalize(&form).unwrap().port, 2200);
        let form = HostForm {
            destination: "deploy@10.0.0.5:2211".into(),
            port: "2200".into(),
            ..Default::default()
        };
        assert_eq!(normalize(&form).unwrap().port, 2211);
    }

    #[test]
    fn empty_target_is_rejected() {
        let form = HostForm {
            destination: "  ".into(),
            ..Default::default()
        };
        assert_eq!(
            normalize(&form).unwrap_err(),
            t("SSH target cannot be empty")
        );
    }
}
