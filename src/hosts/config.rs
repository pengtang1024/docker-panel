//! 主机配置类型与字段级校验。
//!
//! 只描述「一台主机长什么样」，不碰文件、不建连接；持久化在 [`super::store`]，
//! 建连在 [`super::connect`]。校验失败只影响单条主机，由注册表决定丢弃。

use serde::{Deserialize, Deserializer, Serialize};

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
    /// 显式端口覆盖；`None` 交给 ssh 自己决定（ssh config / 默认 22）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// 显式用户覆盖；`None` 交给 ssh（`user@host` / ssh config / 当前用户）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// 私钥路径（可多个 `IdentityFile`）；空 = 走 ssh config / ssh-agent。
    /// 兼容旧字段名 `identity_file`（单个字符串）。
    #[serde(
        default,
        alias = "identity_file",
        deserialize_with = "one_or_many",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub identity_files: Vec<String>,
    /// 证书路径（`CertificateFile`）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub certificate_files: Vec<String>,
    /// `ProxyJump`（单跳/多跳；空 = 不使用，仍可由 ssh config 继承）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub proxy_jump: String,
    /// 额外 ssh_config 指令（每行一条，写进生成的 Host 块）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub extra_options: String,
    /// 认证方式（askpass 交互流程用；默认自动）。
    #[serde(default)]
    pub auth: AuthMode,
    #[serde(default = "default_remote_socket")]
    pub remote_socket: String,
    #[serde(default = "default_connect_timeout")]
    pub connect_timeout_secs: u64,
}

/// SSH 认证方式偏好；`Auto` 交给 ssh 按 `PreferredAuthentications` 自己选。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    #[default]
    Auto,
    Agent,
    Key,
    Password,
    KeyboardInteractive,
}

impl AuthMode {
    /// Slint 表单 `form_auth` 的整数值（0 Auto / 1 Agent / 2 Key / 3 Password / 4 KeyboardInteractive）。
    pub fn code(self) -> i32 {
        match self {
            Self::Auto => 0,
            Self::Agent => 1,
            Self::Key => 2,
            Self::Password => 3,
            Self::KeyboardInteractive => 4,
        }
    }

    pub fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Agent,
            2 => Self::Key,
            3 => Self::Password,
            4 => Self::KeyboardInteractive,
            _ => Self::Auto,
        }
    }
}

/// 兼容 `identity_file: String`（旧）和 `identity_files: [String]`（新）。
fn one_or_many<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    Ok(match OneOrMany::deserialize(deserializer)? {
        OneOrMany::One(value) if value.trim().is_empty() => Vec::new(),
        OneOrMany::One(value) => vec![value],
        OneOrMany::Many(values) => values
            .into_iter()
            .filter(|value| !value.trim().is_empty())
            .collect(),
    })
}

impl Default for SshConfig {
    fn default() -> Self {
        Self {
            destination: String::new(),
            port: None,
            user: None,
            identity_files: Vec::new(),
            certificate_files: Vec::new(),
            proxy_jump: String::new(),
            extra_options: String::new(),
            auth: AuthMode::Auto,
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
        if dest.starts_with('-')
            || dest
                .chars()
                .any(|c| c.is_control() || matches!(c, '*' | '?' | '!'))
        {
            return Err(t("Invalid SSH target"));
        }
        if dest.chars().any(char::is_whitespace) {
            return Err(t("SSH target cannot contain spaces"));
        }
        if self.port == Some(0) {
            return Err(t("SSH port must be between 1 and 65535"));
        }
        if let Some(user) = self.user.as_deref().map(str::trim) {
            if !user.is_empty()
                && (user.starts_with('-')
                    || user.chars().any(char::is_control)
                    || user.chars().any(char::is_whitespace))
            {
                return Err(t("Invalid SSH user"));
            }
        }
        if self.remote_socket.trim().is_empty() || !self.remote_socket.starts_with('/') {
            return Err(t("Remote Docker socket must be an absolute path"));
        }
        if self.remote_socket.contains(':') || self.remote_socket.contains('\n') {
            return Err(t("Remote Docker socket cannot contain a colon or newline"));
        }
        for key in self
            .identity_files
            .iter()
            .chain(self.certificate_files.iter())
        {
            let key = key.trim();
            if key.is_empty() {
                continue;
            }
            if key.starts_with('-') || key.chars().any(char::is_control) {
                return Err(t("Invalid private key path"));
            }
        }
        let jump = self.proxy_jump.trim();
        if !jump.is_empty()
            && (jump.starts_with('-')
                || jump.chars().any(char::is_control)
                || jump.chars().any(char::is_whitespace))
        {
            return Err(t("Invalid ProxyJump target"));
        }
        for line in self.extra_options.lines() {
            if line.chars().any(|c| c.is_control() && c != '\t') {
                return Err(t("Invalid extra SSH options"));
            }
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let keyword = trimmed.split_whitespace().next().unwrap_or_default();
            if ["host", "match", "include"]
                .iter()
                .any(|keyword_name| keyword.eq_ignore_ascii_case(keyword_name))
            {
                return Err(t("Invalid extra SSH options"));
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

    /// 旧版 `hosts.json`（schema 1）迁移：`port: 22` 旧语义是「不改写端口」，
    /// 新版用 `None` 表示继承；其余字段由 serde 默认值/别名补齐。
    pub(crate) fn migrate_legacy(&mut self) {
        if let Some(ssh) = self.ssh.as_mut() {
            if ssh.port == Some(22) {
                ssh.port = None;
            }
        }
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

fn default_remote_socket() -> String {
    "/var/run/docker.sock".into()
}

fn default_connect_timeout() -> u64 {
    8
}
