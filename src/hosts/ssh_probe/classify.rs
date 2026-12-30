//! 退出码 / 输出归因与 docker info 解析。

use super::helpers::{last_line, truncate};
use super::types::{ProbeFailure, ProbeStage, RemoteInfo, HOST_UNREACHABLE};

/// 退出码 / stdout / stderr → 结果或归因，纯函数。
pub fn classify(code: i32, stdout: &str, stderr: &str) -> Result<RemoteInfo, ProbeFailure> {
    let detail = truncate(last_line(stderr));
    if code == 0 {
        return parse_info(stdout).ok_or(ProbeFailure {
            stage: ProbeStage::App,
            summary: "Unexpected docker info output",
            detail,
        });
    }
    // 顺序敏感：更具体的归因（host key / docker 权限）先于通用模式。
    let err = stderr.to_ascii_lowercase();
    let (stage, summary) = if err.contains("host key verification failed")
        || err.contains("remote host identification has changed")
    {
        (ProbeStage::HostKey, "Host key not trusted")
    } else if err.contains("docker") && err.contains("permission denied") {
        (
            ProbeStage::Permission,
            "Permission denied on the Docker socket",
        )
    } else if err.contains("permission denied")
        || err.contains("no supported authentication methods")
        || err.contains("agent refused")
    {
        (ProbeStage::Auth, "Authentication failed")
    } else if [
        "could not resolve hostname",
        "connection refused",
        "connection timed out",
        "no route to host",
        "network is unreachable",
        "connection reset",
    ]
    .iter()
    .any(|needle| err.contains(needle))
    {
        (ProbeStage::Ssh, HOST_UNREACHABLE)
    } else if err.contains("docker: not found")
        || err.contains("docker: command not found")
        || err.contains("executable file not found")
    {
        (ProbeStage::DockerCli, "Remote docker CLI not found")
    } else if err.contains("cannot connect to the docker daemon")
        || err.contains("is the docker daemon running")
        || err.contains("no such file or directory")
    {
        (ProbeStage::Socket, "Docker socket unavailable")
    } else if code == 255 {
        (ProbeStage::Ssh, HOST_UNREACHABLE)
    } else {
        (ProbeStage::App, "Application connection failed")
    };
    Err(ProbeFailure {
        stage,
        summary,
        detail,
    })
}

/// 解析 `version|running|total`：必须恰好三段，计数可解析，版本非空。
fn parse_info(stdout: &str) -> Option<RemoteInfo> {
    let line = stdout
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    let mut parts = line.split('|');
    let version = parts.next()?.trim();
    let running = parts.next()?.trim().parse().ok()?;
    let total = parts.next()?.trim().parse().ok()?;
    if version.is_empty() || parts.next().is_some() {
        return None;
    }
    Some(RemoteInfo {
        version: version.to_string(),
        running,
        total,
    })
}
