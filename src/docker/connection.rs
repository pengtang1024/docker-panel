//! Docker 连接目标解析：按 DOCKER_HOST scheme 决定传输方式
//!
//! - 空 / unix:// → 本机 Unix socket（Docker::connect_with_unix_defaults）
//! - ssh://      → bollard 原生 SSH 传输（connect_with_ssh）
//! - tcp:// / http:// / 其它 → 明确报错，不静默回退本机
//!
//! 为什么不用 bollard 的 connect_with_defaults()：它对 tcp:// 自动走明文 HTTP，
//! 等同把 Docker 根权限暴露到网络，本项目刻意不支持这种失败模式。
//! 解析是纯函数（parse_target），环境变量读取集中在 resolve_target，便于单测。

use std::path::PathBuf;

/// 解析后的连接目标（只描述「连哪里」，不持有连接）
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// 空 host（走 bollard 默认 socket）或显式 unix:// 路径
    Unix { explicit_socket: Option<PathBuf> },
    Ssh {
        host: String,
        keypair: Option<PathBuf>,
    },
}

/// 纯函数解析：不读环境变量，全部由参数决定。
/// `home` 用于展开 DOCKER_SSH_KEY 里的 `~`，传 None 表示不展开。
pub fn parse_target(
    docker_host: &str,
    ssh_key: &str,
    home: Option<&str>,
) -> Result<Target, String> {
    let host = docker_host.trim();
    if host.is_empty() {
        return Ok(Target::Unix {
            explicit_socket: None,
        });
    }
    if let Some(rest) = host.strip_prefix("unix://") {
        let socket = rest.trim_end_matches('/');
        if socket.is_empty() {
            return Err("DOCKER_HOST unix:// 缺少 socket 路径".to_string());
        }
        return Ok(Target::Unix {
            explicit_socket: Some(PathBuf::from(socket)),
        });
    }
    if let Some(rest) = host.strip_prefix("ssh://") {
        let remote = rest.trim_end_matches('/');
        if remote.is_empty() {
            return Err("DOCKER_HOST ssh:// 缺少 user@host".to_string());
        }
        let keypair = if ssh_key.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(expand_home(ssh_key.trim(), home)))
        };
        return Ok(Target::Ssh {
            host: remote.to_string(),
            keypair,
        });
    }
    Err(format!(
        "不支持的 DOCKER_HOST={host}；仅支持本机 unix:// 与远端 ssh://（tcp/http 为明文远控，刻意不支持）"
    ))
}

/// 从进程环境解析连接目标（唯一的 env 读取点）
pub fn resolve_target() -> Result<Target, String> {
    let host = std::env::var("DOCKER_HOST").unwrap_or_default();
    let key = std::env::var("DOCKER_SSH_KEY").unwrap_or_default();
    let home = std::env::var("HOME").ok();
    parse_target(&host, &key, home.as_deref())
}

/// 展开 `~` / `~/...` 前缀（纯函数，不碰环境）
fn expand_home(path: &str, home: Option<&str>) -> String {
    match (path, home) {
        ("~", Some(h)) => h.to_string(),
        (p, Some(h)) if p.starts_with("~/") => format!("{}/{}", h.trim_end_matches('/'), &p[2..]),
        _ => path.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_host_uses_bollard_default_socket() {
        assert_eq!(
            parse_target("", "", None).unwrap(),
            Target::Unix {
                explicit_socket: None
            }
        );
    }

    #[test]
    fn explicit_unix_path() {
        assert_eq!(
            parse_target("unix:///run/user/1000/docker.sock", "", None).unwrap(),
            Target::Unix {
                explicit_socket: Some(PathBuf::from("/run/user/1000/docker.sock"))
            }
        );
    }

    #[test]
    fn ssh_host_with_key() {
        assert_eq!(
            parse_target(
                "ssh://root@192.168.192.193",
                "~/.ssh/id_ed",
                Some("/home/pt")
            )
            .unwrap(),
            Target::Ssh {
                host: "root@192.168.192.193".to_string(),
                keypair: Some(PathBuf::from("/home/pt/.ssh/id_ed")),
            }
        );
    }

    #[test]
    fn ssh_host_without_key() {
        let t = parse_target("ssh://user@host:2222/", "  ", None).unwrap();
        assert_eq!(
            t,
            Target::Ssh {
                host: "user@host:2222".to_string(),
                keypair: None
            }
        );
    }

    #[test]
    fn tcp_and_http_are_rejected() {
        for h in [
            "tcp://127.0.0.1:2375",
            "http://host:2375",
            "https://host:2376",
            "nonsense",
        ] {
            assert!(parse_target(h, "", None).is_err(), "should reject {h}");
        }
    }

    #[test]
    fn empty_ssh_or_unix_authority_is_rejected() {
        assert!(parse_target("ssh://", "", None).is_err());
        assert!(parse_target("unix://", "", None).is_err());
    }
}
