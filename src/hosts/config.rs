//! 主机配置类型与字段级校验。
//!
//! 只描述「一台主机长什么样」，不碰文件、不建连接；持久化在 [`super::store`]，
//! 建连在 [`super::connect`]。校验失败只影响单条主机，由注册表决定丢弃。

use serde::{Deserialize, Serialize};

use crate::i18n::t;

/// 主机类型：本地 / SSH。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HostKind {
    Local,
    Ssh,
}

/// SSH 连接参数。`destination` 可以是 `user@host`，也可以是 `~/.ssh/config` 别名。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshConfig {
    pub destination: String,
    #[serde(default = "default_port")]
    pub port: u16,
    /// 可选私钥路径；为空时使用 ssh-agent / ssh config。
    #[serde(default)]
    pub identity_file: String,
    #[serde(default = "default_remote_socket")]
    pub remote_socket: String,
    #[serde(default = "default_connect_timeout")]
    pub connect_timeout_secs: u64,
}

impl Default for SshConfig {
    fn default() -> Self {
        Self {
            destination: String::new(),
            port: default_port(),
            identity_file: String::new(),
            remote_socket: default_remote_socket(),
            connect_timeout_secs: default_connect_timeout(),
        }
    }
}

impl SshConfig {
    fn validate(&self) -> Result<(), String> {
        let dest = self.destination.trim();
        if dest.is_empty() {
            return Err(t("SSH target cannot be empty"));
        }
        if dest.starts_with('-') || dest.chars().any(|c| c.is_control()) {
            return Err(t("Invalid SSH target"));
        }
        if dest.chars().any(char::is_whitespace) {
            return Err(t("SSH target cannot contain spaces"));
        }
        if self.port == 0 {
            return Err(t("SSH port must be between 1 and 65535"));
        }
        if self.remote_socket.trim().is_empty() || !self.remote_socket.starts_with('/') {
            return Err(t("Remote Docker socket must be an absolute path"));
        }
        if self.remote_socket.contains(':') || self.remote_socket.contains('\n') {
            return Err(t("Remote Docker socket cannot contain a colon or newline"));
        }
        if !self.identity_file.trim().is_empty() {
            let key = self.identity_file.trim();
            if key.starts_with('-') || key.chars().any(|c| c.is_control()) {
                return Err(t("Invalid private key path"));
            }
        }
        if !(1..=60).contains(&self.connect_timeout_secs) {
            return Err(t("Connection timeout must be between 1 and 60 seconds"));
        }
        Ok(())
    }
}

/// 一台主机的持久化配置。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostConfig {
    pub id: String,
    pub label: String,
    pub kind: HostKind,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub ssh: Option<SshConfig>,
}

impl HostConfig {
    pub fn local() -> Self {
        Self {
            id: "local".into(),
            label: "本机".into(),
            kind: HostKind::Local,
            enabled: true,
            ssh: None,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let id = self.id.trim();
        if id.is_empty() || id.len() > 32 {
            return Err(t("Host ID must be 1-32 characters"));
        }
        if !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(t("Host ID may only contain letters, digits, - and _"));
        }
        if self.label.trim().is_empty() || self.label.chars().count() > 64 {
            return Err(t(
                "Host name cannot be empty and must be at most 64 characters",
            ));
        }
        match self.kind {
            HostKind::Local => {
                if id != "local" {
                    return Err(t("Local host ID must be 'local'"));
                }
                if self.ssh.is_some() {
                    return Err(t("Local host cannot have SSH settings"));
                }
            }
            HostKind::Ssh => {
                let ssh = self
                    .ssh
                    .as_ref()
                    .ok_or_else(|| t("SSH host is missing connection settings"))?;
                ssh.validate()?;
            }
        }
        Ok(())
    }
}

/// 生成一个稳定、可用于 socket 路径的主机 ID。
pub fn new_host_id(label: &str, destination: &str) -> String {
    let base = if label.trim().is_empty() {
        destination
    } else {
        label
    };
    let mut slug: String = base
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(12)
        .collect::<String>()
        .to_ascii_lowercase();
    if slug.is_empty() {
        slug.push_str("ssh");
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{slug}-{:x}", nanos & 0xffff_ffff)
}

fn default_true() -> bool {
    true
}

fn default_port() -> u16 {
    22
}

fn default_remote_socket() -> String {
    "/var/run/docker.sock".into()
}

fn default_connect_timeout() -> u64 {
    8
}
