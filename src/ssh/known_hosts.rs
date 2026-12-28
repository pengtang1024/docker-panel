//! 主机密钥校验与首次信任。
//!
//! 流程：先用 `ssh -G -F <config>` 解析生效的 HostName / Port / known_hosts 路径；
//! 已有该主机条目时直接交给 ssh 的 `StrictHostKeyChecking=yes` 验证（密钥变更由
//! 连接失败路径反馈）；没有任何条目时用 `ssh-keyscan` 取公钥、计算 SHA256 指纹，
//! 弹应用内确认框，用户确认后才追加到生效的 known_hosts。
//!
//! 所有外部命令用 argv 数组直传，不拼 shell。

use std::path::{Path, PathBuf};

use crate::hosts::resolve_ssh_with_config;
use crate::i18n::{t, trf};
use crate::models::SshPromptView;

use super::host_keys::{
    key_detail, known_keys, replace_scanned, scan_keys, trust_scanned, HostKey,
};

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
    super::jump::ensure_trusted(config_file, target, allow_ui)
}

/// 只校验一个已解析的主机密钥（跳板机链由 `jump` 模块逐跳调用）。
pub(crate) fn ensure_target_info(info: &HostKeyTarget, allow_ui: bool) -> Result<(), String> {
    match inspect(info, allow_ui)? {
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
                    trust_scanned(info, &scanned)?;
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
                    replace_scanned(info, &new)?;
                    Ok(())
                }
                _ => Err(t("Host key not trusted")),
            }
        }
    }
}

pub(crate) fn target_info(config_file: &Path, target: &str) -> Result<HostKeyTarget, String> {
    let resolved = resolve_ssh_with_config(target, Some(config_file))?;
    Ok(target_from_resolved(&resolved, target))
}

/// 把 `ssh -G` 的解析结果转成主机密钥校验目标。
pub(crate) fn target_from_resolved(
    resolved: &crate::hosts::ResolvedSsh,
    target: &str,
) -> HostKeyTarget {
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
    HostKeyTarget {
        host_spec,
        hostname,
        port: resolved.port,
        proxy_jump: resolved.proxy_jump.clone(),
        user_files,
        global_files,
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_spec_adds_brackets_for_nondefault_port() {
        assert_eq!(host_spec("example.com", 22), "example.com");
        assert_eq!(host_spec("example.com", 2222), "[example.com]:2222");
    }
}
