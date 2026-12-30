//! `ssh -G` 执行与生效参数解析。

use std::process::{Command, Stdio};

use super::helpers::{last_line, validate_alias};
use super::types::ResolvedSsh;

/// 同步执行 `ssh -G <alias>`；调用方负责 spawn_blocking。
// 预检 API 由主机接入 UI 调用，本模块先落地、暂未接线。
#[allow(dead_code)]
pub fn resolve(alias: &str) -> Result<ResolvedSsh, String> {
    resolve_with_config(alias, None)
}

/// 同 [`resolve`]，但可指定 per-host ssh config（`-F`），用于展示生效值。
pub fn resolve_with_config(
    alias: &str,
    config_file: Option<&std::path::Path>,
) -> Result<ResolvedSsh, String> {
    resolve_with_config_port(alias, config_file, None)
}

/// 同 [`resolve_with_config`]，可额外指定命令行端口（用于 ProxyJump 跳板机解析）。
pub fn resolve_with_config_port(
    alias: &str,
    config_file: Option<&std::path::Path>,
    port: Option<u16>,
) -> Result<ResolvedSsh, String> {
    validate_alias(alias)?;
    let mut command = Command::new("ssh");
    if let Some(config_file) = config_file {
        command.arg("-F").arg(config_file);
    }
    if let Some(port) = port {
        command.arg("-p").arg(port.to_string());
    }
    let output = command
        .arg("-G")
        .arg(alias)
        .stdin(Stdio::null())
        .output()
        .map_err(|err| format!("Failed to run ssh: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = last_line(&stderr);
        return Err(if detail.is_empty() {
            "ssh -G failed".to_string()
        } else {
            format!("ssh -G failed: {detail}")
        });
    }
    Ok(parse_ssh_g(&String::from_utf8_lossy(&output.stdout), alias))
}

/// 纯解析，便于单测。
pub fn parse_ssh_g(output: &str, alias: &str) -> ResolvedSsh {
    let mut resolved = ResolvedSsh {
        alias: alias.to_string(),
        hostname: alias.to_string(),
        port: 22,
        ..ResolvedSsh::default()
    };
    for line in output.lines() {
        let line = line.trim_start();
        let Some((key, value)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let value = value.trim();
        match key.to_ascii_lowercase().as_str() {
            "hostname" if !value.is_empty() => resolved.hostname = value.to_string(),
            "user" if !value.is_empty() => resolved.user = value.to_string(),
            // 解析失败（或缺失）回落 22。
            "port" => resolved.port = value.parse().unwrap_or(22),
            // 可能出现多次：取第一次非空值。
            "identityfile" if resolved.identity_file.is_empty() => {
                resolved.identity_file = value.to_string()
            }
            "proxyjump" => resolved.proxy_jump = value.to_string(),
            "userknownhostsfile" => {
                for path in value.split_whitespace() {
                    if !path.eq_ignore_ascii_case("none") && path != "/dev/null" {
                        resolved.user_known_hosts.push(path.to_string());
                    }
                }
            }
            "globalknownhostsfile" => {
                for path in value.split_whitespace() {
                    if !path.eq_ignore_ascii_case("none") && path != "/dev/null" {
                        resolved.global_known_hosts.push(path.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    resolved
}
