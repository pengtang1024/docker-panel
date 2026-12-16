//! 主机配置类型与字段级校验。
//!
//! 只描述「一台主机长什么样」，不碰文件、不建连接；持久化在 [`super::store`]，
//! 建连在 [`super::connect`]。校验失败只影响单条主机，由注册表决定丢弃。

use serde::{Deserialize, Serialize};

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
            return Err("SSH 目标不能为空".into());
        }
        if dest.starts_with('-') || dest.chars().any(|c| c.is_control()) {
            return Err("SSH 目标格式非法".into());
        }
        if dest.chars().any(char::is_whitespace) {
            return Err("SSH 目标不能包含空格".into());
        }
        if self.port == 0 {
            return Err("SSH 端口必须在 1..=65535 之间".into());
        }
        if self.remote_socket.trim().is_empty() || !self.remote_socket.starts_with('/') {
            return Err("远程 Docker socket 必须是绝对路径".into());
        }
        if self.remote_socket.contains(':') || self.remote_socket.contains('\n') {
            return Err("远程 Docker socket 不能包含冒号或换行".into());
        }
        if !self.identity_file.trim().is_empty() {
            let key = self.identity_file.trim();
            if key.starts_with('-') || key.chars().any(|c| c.is_control()) {
                return Err("私钥路径格式非法".into());
            }
        }
        if !(1..=60).contains(&self.connect_timeout_secs) {
            return Err("连接超时必须在 1..=60 秒之间".into());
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
            return Err("主机 ID 长度必须在 1..=32 之间".into());
        }
        if !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err("主机 ID 只能包含字母、数字、-、_".into());
        }
        if self.label.trim().is_empty() || self.label.chars().count() > 64 {
            return Err("主机名称不能为空且最多 64 个字符".into());
        }
        match self.kind {
            HostKind::Local => {
                if id != "local" {
                    return Err("本地主机 ID 必须是 local".into());
                }
                if self.ssh.is_some() {
                    return Err("本地主机不能带 SSH 配置".into());
                }
            }
            HostKind::Ssh => {
                let ssh = self.ssh.as_ref().ok_or("SSH 主机缺少连接参数")?;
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
