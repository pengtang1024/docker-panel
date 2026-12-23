//! 主机配置 / 注册表的最小行为测试（不碰真实 Docker、不读写磁盘）。

use super::config::{new_host_id, HostConfig, HostKind, SshConfig};
use super::connect::{expand_tilde, shell_quote, ssh_url};
use super::registry::{HostRegistry, HostRuntime};

#[test]
fn local_is_always_present() {
    let reg = HostRegistry::default();
    assert!(reg.get("local").is_some());
    assert_eq!(reg.active_id(), "local");
}

#[test]
fn rejects_invalid_ssh_target() {
    let cfg = HostConfig {
        id: "prod".into(),
        label: "prod".into(),
        kind: HostKind::Ssh,
        enabled: true,
        ssh: Some(SshConfig {
            destination: "-oProxyCommand=x".into(),
            ..SshConfig::default()
        }),
    };
    assert!(cfg.validate().is_err());
}

#[test]
fn cannot_remove_local() {
    let mut reg = HostRegistry::default();
    assert!(reg.remove("local").is_err());
}

#[test]
fn replace_config_only_reconnects_on_connection_change() {
    let mut rt = HostRuntime::new(HostConfig::local());
    let mut cfg = rt.config.clone();
    cfg.label = "改名".into();
    assert!(!rt.replace_config(cfg));
    let mut cfg = rt.config.clone();
    cfg.ssh = Some(SshConfig::default());
    cfg.kind = HostKind::Ssh;
    assert!(rt.replace_config(cfg));
}

#[test]
fn ssh_url_keeps_default_port_for_alias() {
    assert_eq!(ssh_url("pub-76.29", 22), "ssh://pub-76.29");
    assert_eq!(
        ssh_url("deploy@10.0.0.11", 2222),
        "ssh://deploy@10.0.0.11:2222"
    );
    // 已显式带端口时不再追加，避免 ssh://host:22:22
    assert_eq!(
        ssh_url("deploy@10.0.0.11:2200", 22),
        "ssh://deploy@10.0.0.11:2200"
    );
}

#[test]
fn expands_home_prefix_for_identity_file() {
    let home = std::env::var("HOME").unwrap_or_default();
    assert_eq!(
        expand_tilde("~/.ssh/id_ed25519"),
        format!("{home}/.ssh/id_ed25519")
    );
    assert_eq!(expand_tilde("/abs/key"), "/abs/key");
}

#[test]
fn quotes_remote_socket_for_shell() {
    assert_eq!(
        shell_quote("unix:///run/user/1000/docker.sock"),
        "unix:///run/user/1000/docker.sock"
    );
    assert_eq!(shell_quote("unix:///a b"), "'unix:///a b'");
    assert_eq!(shell_quote("a'b"), "'a'\\''b'");
}

#[test]
fn generated_host_id_is_path_safe() {
    let id = new_host_id("生产 A", "deploy@10.0.0.11");
    assert!(id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    assert!(id.len() <= 32);
}
