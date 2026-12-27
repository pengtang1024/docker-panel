//! 建连与探测：本地 unix / SSH dial-stdio。
//!
//! SSH 走 bollard 的 ssh 传输（远端执行 `docker system dial-stdio`），
//! 不依赖本地端口转发（远端 sshd 常禁用 StreamLocalForwarding）。

use bollard::{Docker, KnownHosts, SshOptions};

use crate::i18n::{t, trf};

use super::config::{HostConfig, HostKind};

/// 连接成功后的运行期产物。
pub struct ConnectedHost {
    pub client: Docker,
    pub endpoint: crate::docker::ActiveTarget,
}

/// 一次探测的结果（机群概览 / 主机栏用）。
#[derive(Clone, Debug, Default)]
pub struct Probe {
    pub version: String,
    pub running: i32,
    pub total: i32,
}

/// 建立一台主机的运行期连接（本地直连 / SSH dial-stdio）。
///
/// `allow_ui = true` 允许 askpass 在需要密码/口令/2FA 时弹应用内提示；
/// 后台探测必须为 `false`，只使用已缓存的会话凭据，不打扰用户。
pub async fn connect_runtime_with_prompt(
    config: &HostConfig,
    allow_ui: bool,
) -> Result<ConnectedHost, String> {
    match config.kind {
        HostKind::Local => {
            let socket = crate::docker::local_socket_path();
            let client = Docker::connect_with_unix(
                &socket.to_string_lossy(),
                120,
                bollard::API_DEFAULT_VERSION,
            )
            .map_err(|e| trf("Failed to connect to local Docker: {0}", &[&e.to_string()]))?
            // bollard 0.22 的默认连接会做 API 版本协商；自定义 socket 路径
            // 需要显式协商，否则新版客户端会拒绝旧版守护进程。
            .negotiate_version()
            .await
            .map_err(|e| {
                trf(
                    "Failed to negotiate Docker API version: {0}",
                    &[&e.to_string()],
                )
            })?;
            Ok(ConnectedHost {
                client,
                endpoint: crate::docker::ActiveTarget::Unix(socket),
            })
        }
        HostKind::Ssh => {
            let ssh = config
                .ssh
                .as_ref()
                .ok_or_else(|| t("SSH host is missing connection settings"))?;
            let addr = ssh_url(&ssh.destination, ssh.port.unwrap_or(22));
            // per-host 覆盖项（User/Port/IdentityFile/ProxyJump/高级指令）写成
            // 独立 config 片段，通过 `-F` 交给系统 ssh；不改写 ~/.ssh/config。
            let config_file = crate::ssh::config::materialize(&config.id, ssh)?;
            // 主机密钥：已有 known_hosts 条目交给 ssh Strict 校验；没有时扫描指纹，
            // 用户确认后写入生效的 known_hosts；后台探测不允许弹窗。
            {
                let config_file = config_file.clone();
                let target = ssh.destination.clone();
                let checked = tokio::task::spawn_blocking(move || {
                    crate::ssh::known_hosts::ensure_trusted(&config_file, &target, allow_ui)
                })
                .await;
                match checked {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => return Err(e),
                    Err(_) => return Err(t("Host key not trusted")),
                }
            }
            let mut options = SshOptions::new()
                // 严格校验 known_hosts；未知主机密钥由 UI 提示先在终端确认。
                .with_known_hosts_check(KnownHosts::Strict)
                .with_config_file(config_file.to_string_lossy().into_owned())
                .with_connect_timeout(std::time::Duration::from_secs(
                    ssh.connect_timeout_secs.clamp(1, 60),
                ))
                .with_channel_acquire_timeout(std::time::Duration::from_secs(
                    ssh.connect_timeout_secs.clamp(1, 60) + 5,
                ));
            let auth_session =
                crate::ssh::askpass::register_session(&config.id, &config.label, allow_ui);
            if let Some(session) = auth_session.as_ref() {
                for (key, value) in &session.envs {
                    options = options.with_env(key.clone(), value.clone());
                }
                // 有 askpass helper 才允许交互认证；未知主机密钥仍由 Strict 拒绝。
                options = options.with_batch_mode(false);
            }
            // 非默认 socket 才覆盖远端命令：默认路径保持上游行为不变。
            let remote_socket = ssh.remote_socket.trim();
            if !remote_socket.is_empty() && remote_socket != "/var/run/docker.sock" {
                options = options.with_remote_command(vec![
                    "env".to_string(),
                    format!(
                        "DOCKER_HOST={}",
                        shell_quote(&format!("unix://{remote_socket}"))
                    ),
                    "docker".to_string(),
                    "system".to_string(),
                    "dial-stdio".to_string(),
                ]);
            }
            let outcome = async {
                let client = Docker::connect_with_ssh_options(
                    &addr,
                    10,
                    bollard::API_DEFAULT_VERSION,
                    options,
                )
                .map_err(|e| {
                    trf("Failed to create SSH Docker client: {0}", &[&e.to_string()])
                })?
                .negotiate_version()
                .await
                .map_err(|e| {
                    trf(
                        "SSH connection failed (check key/known_hosts and the remote docker CLI): {0}",
                        &[&e.to_string()],
                    )
                })?;
                // dial-stdio 需要远端 docker CLI；用一次 info 验证权限与守护进程状态。
                probe(&client).await?;
                Ok::<Docker, String>(client)
            }
            .await;
            let client = match outcome {
                Ok(client) => {
                    if let Some(session) = auth_session.as_ref() {
                        crate::ssh::askpass::commit_session(&session.token);
                    }
                    client
                }
                Err(e) => {
                    if let Some(session) = auth_session.as_ref() {
                        crate::ssh::askpass::discard_session(&session.token);
                    }
                    return Err(e);
                }
            };
            Ok(ConnectedHost {
                client,
                endpoint: crate::docker::ActiveTarget::Ssh(crate::docker::SshEndpoint {
                    destination: ssh.destination.clone(),
                    port: ssh.port.unwrap_or(22),
                    identity_file: ssh.identity_files.first().cloned().unwrap_or_default(),
                    remote_socket: ssh.remote_socket.clone(),
                    connect_timeout_secs: ssh.connect_timeout_secs,
                    config_file: Some(config_file),
                }),
            })
        }
    }
}

/// 轻量探测：一次 `info` 拿到版本与容器计数。
pub async fn probe(client: &Docker) -> Result<Probe, String> {
    let info = tokio::time::timeout(std::time::Duration::from_secs(10), client.info())
        .await
        .map_err(|_| t("Timed out probing Docker"))?
        .map_err(|e| trf("Failed to probe Docker: {0}", &[&e.to_string()]))?;
    Ok(Probe {
        version: info.server_version.unwrap_or_default(),
        running: info.containers_running.unwrap_or(0) as i32,
        total: info.containers.unwrap_or(0) as i32,
    })
}

pub(super) fn ssh_url(destination: &str, port: u16) -> String {
    let dest = destination.trim();
    // 22 是默认端口：不拼 :22，让 ~/.ssh/config 的 Port 生效。
    // 已显式带端口（IPv6 除外）时不再追加。
    if port == 22 || dest.contains(':') {
        format!("ssh://{dest}")
    } else {
        format!("ssh://{dest}:{port}")
    }
}

/// `~` 不会被非 shell 的 ssh 参数展开，这里显式展开。
pub(super) fn expand_tilde(path: &str) -> String {
    let path = path.trim();
    if path == "~" {
        return std::env::var("HOME").unwrap_or_else(|_| path.to_string());
    }
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return format!("{home}/{rest}");
        }
    }
    path.to_string()
}

/// 远端 shell 会解释这条命令：给可能含特殊字符的值加单引号。
pub(super) fn shell_quote(value: &str) -> String {
    if value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | ':'))
    {
        return value.to_string();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}
