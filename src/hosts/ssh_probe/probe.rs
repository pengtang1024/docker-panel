//! SSH + 远端 `docker info` 探测：构造 argv、带超时执行。

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::classify::classify;
use super::helpers::{invalid_target, ssh_failure, truncate, validate_alias, validate_socket};
use super::types::{
    ProbeFailure, ProbeStage, RemoteInfo, INFO_FORMAT, INVALID_IDENTITY, INVALID_SOCKET,
};

/// 同步执行 SSH 预检 + 远端 docker info；调用方负责 spawn_blocking。
#[allow(dead_code)]
pub fn probe(alias: &str, socket: &str) -> Result<RemoteInfo, ProbeFailure> {
    probe_with_identity(alias, socket, "")
}

/// 同 [`probe`]，但显式带一个私钥（`-i ... -o IdentitiesOnly=yes`）；
/// 用于自动发现里按 `<IP>_*` 匹配到的私钥。
pub fn probe_with_identity(
    alias: &str,
    socket: &str,
    identity_file: &str,
) -> Result<RemoteInfo, ProbeFailure> {
    /// 单次探测的墙钟上限（SSH 握手 + 远端 docker info）。
    const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
    /// 子进程存活轮询间隔。
    const POLL_INTERVAL: Duration = Duration::from_millis(100);

    let args = probe_args_with_identity(alias, socket, identity_file)?;
    let mut child = Command::new("ssh")
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| ssh_failure(format!("Failed to run ssh: {err}")))?;
    let deadline = Instant::now() + PROBE_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(POLL_INTERVAL),
            Ok(None) => {
                // 超时：杀掉并回收，绝不无限阻塞。
                let _ = child.kill();
                let _ = child.wait();
                return Err(ssh_failure(format!(
                    "ssh probe timed out after {}s",
                    PROBE_TIMEOUT.as_secs()
                )));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ssh_failure(format!("Failed to wait for ssh: {err}")));
            }
        }
    }
    let output = child
        .wait_with_output()
        .map_err(|err| ssh_failure(format!("Failed to read ssh output: {err}")))?;
    // 被信号终止时没有退出码；按 ssh 的通用失败码 255 归入 Ssh 阶段。
    let code = output.status.code().unwrap_or(255);
    classify(
        code,
        &String::from_utf8_lossy(&output.stdout),
        &String::from_utf8_lossy(&output.stderr),
    )
}

/// 参数校验 + 构造 ssh argv（不执行），便于单测。
#[cfg(test)]
pub fn probe_args(alias: &str, socket: &str) -> Result<Vec<String>, ProbeFailure> {
    probe_args_with_identity(alias, socket, "")
}

/// 同 [`probe_args`]，可选附加私钥参数。
pub(super) fn probe_args_with_identity(
    alias: &str,
    socket: &str,
    identity_file: &str,
) -> Result<Vec<String>, ProbeFailure> {
    validate_alias(alias).map_err(|_| invalid_target(alias))?;
    validate_socket(socket).map_err(|reason| ProbeFailure {
        stage: ProbeStage::Ssh,
        summary: INVALID_SOCKET,
        detail: truncate(&format!("{reason}: {socket}")),
    })?;
    let identity_file = identity_file.trim();
    if !identity_file.is_empty()
        && (identity_file.starts_with('-') || identity_file.chars().any(char::is_control))
    {
        return Err(ProbeFailure {
            stage: ProbeStage::Ssh,
            summary: INVALID_IDENTITY,
            detail: truncate(identity_file),
        });
    }
    // 全部固定选项：无交互（BatchMode / 0 次口令提示）、严格 known_hosts、
    // 5s 连接超时、不用连接复用（避免后台探测共享主连接）。
    let mut args = Vec::with_capacity(22);
    for option in [
        "BatchMode=yes",
        "StrictHostKeyChecking=yes",
        "ConnectTimeout=5",
        "ControlMaster=no",
        "ControlPath=none",
        "NumberOfPasswordPrompts=0",
    ] {
        args.push("-o".to_string());
        args.push(option.to_string());
    }
    if !identity_file.is_empty() {
        args.push("-i".to_string());
        args.push(identity_file.to_string());
        args.push("-o".to_string());
        args.push("IdentitiesOnly=yes".to_string());
    }
    args.push(alias.to_string());
    // 远端命令同样按 argv 直传：socket 只在 DOCKER_HOST 的值里，且已过白名单。
    args.push("env".to_string());
    args.push(format!("DOCKER_HOST=unix://{socket}"));
    args.push("docker".to_string());
    args.push("info".to_string());
    args.push("--format".to_string());
    // ssh 把远端命令参数用空格拼成一行交给远端 shell，格式串里的 `|` 若不加引号
    // 会被当成管道：docker 只看到第一段、后两段当作命令执行 → 每条探测都 127。
    args.push(format!("'{INFO_FORMAT}'"));
    Ok(args)
}
