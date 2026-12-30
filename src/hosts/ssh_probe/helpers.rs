//! 参数校验、失败构造与文本处理等纯函数。

use super::types::{ProbeFailure, ProbeStage, DETAIL_MAX, HOST_UNREACHABLE, INVALID_TARGET};

/// alias 只作为 ssh 的位置参数：非空、不以 `-` 开头、不含空白或控制字符。
pub(super) fn validate_alias(alias: &str) -> Result<(), String> {
    if alias.is_empty() || alias.starts_with('-') {
        return Err(INVALID_TARGET.to_string());
    }
    if alias.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(INVALID_TARGET.to_string());
    }
    Ok(())
}

/// socket 会被远端 shell 解释：只允许绝对路径 + `[A-Za-z0-9/._-]`。
pub(super) fn validate_socket(socket: &str) -> Result<(), String> {
    if !socket.starts_with('/') {
        return Err("socket must be an absolute path".to_string());
    }
    if !socket
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
    {
        return Err("socket contains characters outside [A-Za-z0-9/._-]".to_string());
    }
    Ok(())
}

pub(super) fn invalid_target(alias: &str) -> ProbeFailure {
    ProbeFailure {
        stage: ProbeStage::Ssh,
        summary: INVALID_TARGET,
        detail: truncate(alias),
    }
}

/// 进程级失败（起不来 / 超时 / 读不到输出）统一归入 Ssh 阶段。
#[allow(dead_code)]
pub(super) fn ssh_failure(detail: String) -> ProbeFailure {
    ProbeFailure {
        stage: ProbeStage::Ssh,
        summary: HOST_UNREACHABLE,
        detail: truncate(&detail),
    }
}

/// 最后一条非空行（去掉首尾空白）。
pub(super) fn last_line(text: &str) -> &str {
    text.lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
}

/// 按字符截断，保证不切断 UTF-8。
pub(super) fn truncate(text: &str) -> String {
    text.chars().take(DETAIL_MAX).collect()
}
