//! 主机密钥校验与首次信任。
//!
//! 流程：先用 `ssh -G -F <config>` 解析生效的 HostName / Port / known_hosts 路径；
//! 已有该主机条目时直接交给 ssh 的 `StrictHostKeyChecking=yes` 验证（密钥变更由
//! 连接失败路径反馈）；没有任何条目时用 `ssh-keyscan` 取公钥、计算 SHA256 指纹，
//! 弹应用内确认框，用户确认后才追加到生效的 known_hosts。
//!
//! 所有外部命令用 argv 数组直传，不拼 shell。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use base64::Engine as _;
use sha2::{Digest, Sha256};

use crate::hosts::resolve_ssh_with_config;
use crate::i18n::{t, trf};
use crate::models::SshPromptView;

/// 一个主机公钥（类型 + base64 + 指纹 + 原始 known_hosts 行）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostKey {
    pub key_type: String,
    pub key_base64: String,
    pub fingerprint: String,
}

/// 一条主机的生效解析结果。
#[derive(Clone, Debug)]
pub struct HostKeyTarget {
    pub host_spec: String,
    pub hostname: String,
    pub port: u16,
    pub proxy_jump: String,
    pub user_files: Vec<PathBuf>,
    pub global_files: Vec<PathBuf>,
}

impl HostKeyTarget {
    pub fn display_host(&self) -> String {
        self.host_spec.clone()
    }
}

enum Check {
    Known,
    Unknown(Vec<HostKey>),
    Changed {
        old: Vec<HostKey>,
        new: Vec<HostKey>,
    },
}

/// 连接前的入口：确保目标主机密钥已经在 known_hosts 中，或经用户确认后写入。
///
/// 该函数会阻塞（ssh -G / ssh-keygen / ssh-keyscan / 等待 UI 弹窗），调用方
/// 必须放在 `spawn_blocking` 中，且 `allow_ui=false` 时绝不能弹窗。
pub fn ensure_trusted(config_file: &Path, target: &str, allow_ui: bool) -> Result<(), String> {
    let info = target_info(config_file, target)?;
    match inspect(&info, allow_ui)? {
        Check::Known => Ok(()),
        Check::Unknown(scanned) => {
            if !allow_ui {
                return Err(t("Unknown host key"));
            }
            let view = SshPromptView {
                title: t("Unknown host key"),
                message: trf(
                    "The authenticity of {0} cannot be established. Verify the fingerprint before connecting.",
                    &[info.display_host().as_str()],
                ),
                detail: key_detail(&scanned),
                input_label: String::new(),
                confirm_label: t("Trust and connect"),
                cancel_label: t("Cancel"),
                show_input: false,
                mask_input: false,
            };
            match crate::ssh::prompt::ask(view)? {
                crate::ssh::prompt::PromptAnswer::Confirmed => {
                    trust_scanned(&info, &scanned)?;
                    Ok(())
                }
                _ => Err(t("Host key not trusted")),
            }
        }
        Check::Changed { old, new } => {
            if !allow_ui {
                return Err(t("Host key not trusted"));
            }
            let view = SshPromptView {
                title: t("Host key changed"),
                message: trf(
                    "The host key for {0} has changed. This may indicate a man-in-the-middle attack. Verify the new fingerprint before continuing.",
                    &[info.display_host().as_str()],
                ),
                detail: format!(
                    "{}\n{}\n{}\n{}",
                    t("Current host key"),
                    key_detail(&old),
                    t("New host key"),
                    key_detail(&new)
                ),
                input_label: String::new(),
                confirm_label: t("Replace key and connect"),
                cancel_label: t("Cancel"),
                show_input: false,
                mask_input: false,
            };
            match crate::ssh::prompt::ask(view)? {
                crate::ssh::prompt::PromptAnswer::Confirmed => {
                    replace_scanned(&info, &new)?;
                    Ok(())
                }
                _ => Err(t("Host key not trusted")),
            }
        }
    }
}

fn target_info(config_file: &Path, target: &str) -> Result<HostKeyTarget, String> {
    let resolved = resolve_ssh_with_config(target, Some(config_file))?;
    let hostname = if resolved.hostname.trim().is_empty() {
        target
            .rsplit_once('@')
            .map(|(_, host)| host)
            .unwrap_or(target)
            .to_string()
    } else {
        resolved.hostname.clone()
    };
    let host_spec = host_spec(&hostname, resolved.port);
    let home = std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from);
    let mut user_files: Vec<PathBuf> = resolved
        .user_known_hosts
        .iter()
        .map(|path| expand_path(path, home.as_deref()))
        .collect();
    if user_files.is_empty() {
        if let Some(home) = home.as_deref() {
            user_files.push(home.join(".ssh").join("known_hosts"));
        }
    }
    let mut global_files: Vec<PathBuf> = resolved
        .global_known_hosts
        .iter()
        .map(|path| expand_path(path, home.as_deref()))
        .collect();
    if global_files.is_empty() {
        global_files.push(PathBuf::from("/etc/ssh/ssh_known_hosts"));
    }
    Ok(HostKeyTarget {
        host_spec,
        hostname,
        port: resolved.port,
        proxy_jump: resolved.proxy_jump,
        user_files,
        global_files,
    })
}

fn expand_path(path: &str, home: Option<&Path>) -> PathBuf {
    let path = path.trim();
    if path == "~" {
        return home
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(path));
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return home
            .map(|home| home.join(rest))
            .unwrap_or_else(|| PathBuf::from(path));
    }
    PathBuf::from(path)
}

/// known_hosts 的主机规格：非 22 端口使用 `[host]:port`。
pub fn host_spec(hostname: &str, port: u16) -> String {
    if port == 22 {
        hostname.to_string()
    } else {
        format!("[{hostname}]:{port}")
    }
}

fn inspect(info: &HostKeyTarget, allow_ui: bool) -> Result<Check, String> {
    let known = known_keys(info);
    if !allow_ui {
        return if known.is_empty() {
            Err(t("Unknown host key"))
        } else {
            Ok(Check::Known)
        };
    }
    let scanned = match scan_keys(info) {
        Ok(keys) if !keys.is_empty() => keys,
        Ok(_) | Err(_) if !known.is_empty() => return Ok(Check::Known),
        Ok(_) => return Err(trf("Failed to read host key: {0}", &[&info.hostname])),
        Err(e) => return Err(e),
    };
    if known.is_empty() {
        return Ok(Check::Unknown(scanned));
    }
    if known.iter().any(|known| {
        scanned
            .iter()
            .any(|new| known.key_type == new.key_type && known.key_base64 == new.key_base64)
    }) {
        return Ok(Check::Known);
    }
    Ok(Check::Changed {
        old: known,
        new: scanned,
    })
}

/// 从生效的用户 / 系统 known_hosts 里找目标主机的公钥。
fn known_keys(info: &HostKeyTarget) -> Vec<HostKey> {
    let mut keys = Vec::new();
    for file in info.user_files.iter().chain(info.global_files.iter()) {
        if !file.is_file() {
            continue;
        }
        let output = Command::new("ssh-keygen")
            .arg("-F")
            .arg(&info.host_spec)
            .arg("-f")
            .arg(file)
            .stdin(Stdio::null())
            .output();
        let Ok(output) = output else { continue };
        for key in parse_key_lines(&String::from_utf8_lossy(&output.stdout)) {
            if !keys.iter().any(|existing: &HostKey| {
                existing.key_type == key.key_type && existing.key_base64 == key.key_base64
            }) {
                keys.push(key);
            }
        }
    }
    keys
}

fn scan_keys(info: &HostKeyTarget) -> Result<Vec<HostKey>, String> {
    let output = Command::new("ssh-keyscan")
        .arg("-T")
        .arg("5")
        .arg("-p")
        .arg(info.port.to_string())
        .arg(&info.hostname)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| trf("Failed to read host key: {0}", &[&e.to_string()]))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let keys = parse_key_lines(&stdout);
    if keys.is_empty() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr.lines().last().unwrap_or_default().trim();
        if info.proxy_jump.trim().is_empty() {
            return Err(trf(
                "Failed to read host key: {0}",
                &[if detail.is_empty() {
                    info.hostname.as_str()
                } else {
                    detail
                }],
            ));
        }
        return Err(trf(
            "Failed to read host key through ProxyJump: {0}",
            &[info.hostname.as_str()],
        ));
    }
    Ok(keys)
}

/// 解析 known_hosts / ssh-keyscan 输出中的公钥行（忽略注释与空行）。
fn parse_key_lines(text: &str) -> Vec<HostKey> {
    let mut keys = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(_host) = parts.next() else { continue };
        let Some(key_type) = parts.next() else {
            continue;
        };
        let Some(key_base64) = parts.next() else {
            continue;
        };
        let fingerprint = fingerprint(key_base64);
        let key = HostKey {
            key_type: key_type.to_string(),
            key_base64: key_base64.to_string(),
            fingerprint,
        };
        if !keys.iter().any(|existing: &HostKey| {
            existing.key_type == key.key_type && existing.key_base64 == key.key_base64
        }) {
            keys.push(key);
        }
    }
    keys
}

/// OpenSSH 风格 `SHA256:<base64>` 指纹。
fn fingerprint(key_base64: &str) -> String {
    let Ok(blob) = base64::engine::general_purpose::STANDARD.decode(key_base64) else {
        return "SHA256:?".to_string();
    };
    let digest = Sha256::digest(&blob);
    format!(
        "SHA256:{}",
        base64::engine::general_purpose::STANDARD_NO_PAD.encode(digest)
    )
}

/// 用户确认后把扫描到的公钥追加到第一个用户 known_hosts。
fn trust_scanned(info: &HostKeyTarget, keys: &[HostKey]) -> Result<(), String> {
    let Some(file) = info.user_files.first() else {
        return Err("No user known_hosts file configured".to_string());
    };
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create known_hosts dir: {e}"))?;
    }
    let mut append = String::new();
    for key in keys {
        let line = format!("{} {} {}", info.host_spec, key.key_type, key.key_base64);
        append.push_str(&line);
        append.push('\n');
    }
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut handle = options
        .open(file)
        .map_err(|e| format!("open known_hosts: {e}"))?;
    handle
        .write_all(append.as_bytes())
        .map_err(|e| format!("write known_hosts: {e}"))?;
    Ok(())
}

/// 用扫描到的新密钥替换用户 known_hosts 里的旧条目（`ssh-keygen -R` 后追加）。
fn replace_scanned(info: &HostKeyTarget, keys: &[HostKey]) -> Result<(), String> {
    for file in &info.user_files {
        if !file.is_file() {
            continue;
        }
        let _ = Command::new("ssh-keygen")
            .arg("-R")
            .arg(&info.host_spec)
            .arg("-f")
            .arg(file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    trust_scanned(info, keys)
}

/// 展示用公钥类型简称（避免指纹行在弹窗里折行）。
fn key_type_label(key_type: &str) -> &str {
    match key_type {
        "ssh-ed25519" => "ED25519",
        "ssh-rsa" => "RSA",
        "ecdsa-sha2-nistp256" => "ECDSA256",
        "ecdsa-sha2-nistp384" => "ECDSA384",
        "ecdsa-sha2-nistp521" => "ECDSA521",
        "sk-ssh-ed25519@openssh.com" => "ED25519-SK",
        "sk-ecdsa-sha2-nistp256@openssh.com" => "ECDSA256-SK",
        other => other,
    }
}

fn key_detail(keys: &[HostKey]) -> String {
    keys.iter()
        .map(|key| format!("{}  ({})", key.fingerprint, key_type_label(&key.key_type)))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_fingerprints_key_lines() {
        let key = "AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
        let text = format!("# comment\n\n[host]:2222 ssh-ed25519 {key} comment\n");
        let keys = parse_key_lines(&text);
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].key_type, "ssh-ed25519");
        assert!(keys[0].fingerprint.starts_with("SHA256:"));
        assert_ne!(keys[0].fingerprint, "SHA256:?");
    }

    #[test]
    fn host_spec_adds_brackets_for_nondefault_port() {
        assert_eq!(host_spec("example.com", 22), "example.com");
        assert_eq!(host_spec("example.com", 2222), "[example.com]:2222");
    }

    #[test]
    fn shortens_common_key_type_labels() {
        assert_eq!(key_type_label("ssh-ed25519"), "ED25519");
        assert_eq!(key_type_label("ecdsa-sha2-nistp256"), "ECDSA256");
        assert_eq!(key_type_label("custom"), "custom");
    }
}
