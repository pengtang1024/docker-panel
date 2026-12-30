use crate::host_switch::{send_msg, HostForm, CONNECT_LOCK};
use crate::hosts::{self, HostConfig, HostKind, SshConfig};
use crate::i18n::{t, trf};
use crate::models::Msg;
use crate::ui_state::SharedState;

use super::normalize::{apply_normalized, normalize};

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
        // 直接走完整连接（含主机密钥确认 / askpass / Docker 探测）。不再单独
        // 用 BatchMode 预检：密码、口令与 2FA 主机必须能在测试连接里交互。
        finish_steps(&state, steps_connecting());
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
                finish_steps(&state, steps_failed(connect_failure_step(&e)));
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

fn steps_connecting() -> String {
    steps_line(["…", "…", "…", "…", "…"])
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

/// 从完整连接错误文案粗略归因到五步链（连接本身已由 bollard/askpass 完成）。
fn connect_failure_step(err: &str) -> usize {
    let lower = err.to_ascii_lowercase();
    if lower.contains("docker") && (lower.contains("socket") || lower.contains("daemon")) {
        return 4;
    }
    if lower.contains("docker")
        && (lower.contains("not found")
            || lower.contains("dial-stdio")
            || lower.contains("executable")
            || lower.contains("command"))
    {
        return 3;
    }
    if [
        "host key",
        "unknown host key",
        "not trusted",
        "authentication",
        "permission denied",
        "password",
        "askpass",
        "publickey",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
    {
        return 2;
    }
    5
}
