//! 主机弹窗表单：保存（新增 / 编辑）与「测试连接」。
//!
//! 表单在 Rust 侧是纯数据 [`HostForm`]，不直接依赖 Slint 生成类型；
//! SSH 目标先经 [`parse_ssh_target`] 归一（粘贴整条 ssh 命令也能用），
//! 校验失败只回写弹窗状态，不落盘、不影响已有主机。

use crate::hosts::{self, AuthMode, HostConfig, HostKind, ProbeFailure, ProbeStage, SshConfig};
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
    user: Option<String>,
    identity_files: Vec<String>,
    certificate_files: Vec<String>,
    proxy_jump: String,
    extra_options: String,
    auth: AuthMode,
    timeout_secs: u64,
    remote_socket: String,
}

fn split_lines(raw: &str) -> Vec<String> {
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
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
    let mut identity_files = split_lines(&form.identity_file);
    if identity_files.is_empty() {
        if let Some(identity) = parsed.identity {
            let identity = identity.trim();
            if !identity.is_empty() {
                identity_files.push(identity.to_string());
            }
        }
    }
    let user = form.user.trim();
    let user = (!user.is_empty()).then(|| user.to_string());
    let certificate_files = split_lines(&form.certificate_files);
    let proxy_jump = form.proxy_jump.trim().to_string();
    let extra_options = form.extra_options.trim().to_string();
    let timeout_secs: u64 = match form.timeout.trim() {
        "" => 8,
        raw => raw
            .parse()
            .map_err(|_| t("Connection timeout must be between 1 and 60 seconds"))?,
    };
    if !(1..=60).contains(&timeout_secs) {
        return Err(t("Connection timeout must be between 1 and 60 seconds"));
    }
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
        user,
        identity_files,
        certificate_files,
        proxy_jump,
        extra_options,
        auth: form.auth,
        timeout_secs,
        remote_socket,
    })
}

fn apply_normalized(ssh: &mut SshConfig, n: &Normalized) {
    ssh.destination = n.destination.clone();
    // 旧表单默认 22 的含义是「不覆盖 ssh config 的端口」，None 才是继承。
    ssh.port = (n.port != 22).then_some(n.port);
    ssh.user = n.user.clone();
    ssh.identity_files = n.identity_files.clone();
    ssh.certificate_files = n.certificate_files.clone();
    ssh.proxy_jump = n.proxy_jump.clone();
    ssh.extra_options = n.extra_options.clone();
    ssh.auth = n.auth;
    ssh.connect_timeout_secs = n.timeout_secs;
    ssh.remote_socket = n.remote_socket.clone();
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
            ssh: Some({
                let mut ssh = SshConfig::default();
                apply_normalized(&mut ssh, &n);
                ssh
            }),
        };
        if let Err(e) = cfg.validate() {
            finish_form(&state, e);
            return;
        }
        // ①-④ 先用系统 ssh 预检（能拿到 stderr 做归因），⑤ 再由 bollard 真正建连。
        let (dest, socket, identity) = cfg
            .ssh
            .as_ref()
            .map(|ssh| {
                (
                    ssh.destination.clone(),
                    ssh.remote_socket.clone(),
                    ssh.identity_files.first().cloned().unwrap_or_default(),
                )
            })
            .unwrap_or_default();
        let preflight = tokio::task::spawn_blocking(move || {
            hosts::probe_ssh_with_identity(&dest, &socket, &identity)
        })
        .await;
        match preflight {
            Ok(Ok(_)) => {}
            Ok(Err(failure)) => {
                finish_steps(&state, steps_failed(failure_step(&failure)));
                let text = if failure.detail.is_empty() {
                    t(failure.summary)
                } else {
                    format!("{} · {}", t(failure.summary), failure.detail)
                };
                finish_form(&state, text);
                return;
            }
            Err(_) => {
                finish_steps(&state, steps_failed(1));
                finish_form(&state, t("Application connection failed"));
                return;
            }
        }
        finish_steps(&state, steps_pending());
        let _guard = CONNECT_LOCK.lock().await;
        match hosts::connect_runtime_with_prompt(&cfg, true).await {
            Ok(connected) => {
                let probe = hosts::probe(&connected.client).await;
                match probe {
                    Ok(p) => {
                        finish_steps(&state, steps_ok());
                        let version = if p.version.is_empty() {
                            "—".to_string()
                        } else {
                            p.version
                        };
                        finish_form(
                            &state,
                            trf(
                                "Connection successful · Docker v{0} · {1}/{2} containers",
                                &[&version, &p.running.to_string(), &p.total.to_string()],
                            ),
                        );
                    }
                    Err(e) => {
                        finish_steps(&state, steps_failed(5));
                        finish_form(
                            &state,
                            trf("SSH connected, but failed to read Docker info: {0}", &[&e]),
                        );
                    }
                }
            }
            Err(e) => {
                finish_steps(&state, steps_failed(5));
                finish_form(&state, trf("Connection failed: {0}", &[&e]));
            }
        }
    });
}

fn finish_form(state: &SharedState, text: String) {
    send_msg(state, Msg::HostFormBusy(false));
    send_msg(state, Msg::HostFormStatus(text));
}

fn finish_steps(state: &SharedState, steps: String) {
    send_msg(state, Msg::HostFormSteps(steps));
}

/// 五步：①SSH 可达 ②SSH 认证 ③远端 docker CLI ④Docker socket ⑤应用连接。
fn steps_line(marks: [&str; 5]) -> String {
    let names = ["①", "②", "③", "④", "⑤"];
    names
        .iter()
        .zip(marks)
        .map(|(name, mark)| format!("{name}{mark}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn steps_pending() -> String {
    steps_line(["✓", "✓", "✓", "✓", "…"])
}

fn steps_ok() -> String {
    steps_line(["✓", "✓", "✓", "✓", "✓"])
}

fn steps_failed(step: usize) -> String {
    let mut marks = ["–"; 5];
    for (i, mark) in marks.iter_mut().enumerate() {
        *mark = if i + 1 < step {
            "✓"
        } else if i + 1 == step {
            "✕"
        } else {
            "–"
        };
    }
    steps_line(marks)
}

fn failure_step(failure: &ProbeFailure) -> usize {
    // 参数层错误（socket 白名单不通过）落在第④步，而不是「SSH 不可达」。
    if failure.summary == "Invalid Docker socket" {
        return 4;
    }
    match failure.stage {
        ProbeStage::Ssh => 1,
        ProbeStage::Auth | ProbeStage::HostKey => 2,
        ProbeStage::DockerCli => 3,
        ProbeStage::Socket | ProbeStage::Permission => 4,
        ProbeStage::App => 5,
    }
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
