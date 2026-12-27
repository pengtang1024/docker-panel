//! 主机配置 / 注册表的最小行为测试（不碰真实 Docker、不读写磁盘）。

use super::config::{new_host_id, AuthMode, HostConfig, HostKind, SshConfig};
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

fn ssh_host(ssh: SshConfig) -> HostConfig {
    HostConfig {
        id: "prod".into(),
        label: "prod".into(),
        kind: HostKind::Ssh,
        enabled: true,
        ssh: Some(ssh),
    }
}

#[test]
fn legacy_ssh_json_migrates_identity_and_port() {
    let legacy = serde_json::json!({
        "destination": "web",
        "port": 22,
        "identity_file": "/keys/web",
        "remote_socket": "/var/run/docker.sock",
        "connect_timeout_secs": 8
    });
    let ssh: SshConfig = serde_json::from_value(legacy).expect("旧字段可读");
    assert_eq!(ssh.identity_files, vec!["/keys/web"]);
    assert_eq!(ssh.port, Some(22));
    assert_eq!(ssh.auth, AuthMode::Auto);

    let mut host = HostConfig {
        ssh: Some(ssh),
        ..ssh_host(SshConfig::default())
    };
    host.migrate_legacy();
    assert_eq!(host.ssh.expect("ssh").port, None);
}

#[test]
fn v2_ssh_config_round_trips() {
    let ssh = SshConfig {
        destination: "web".into(),
        port: Some(2222),
        user: Some("deploy".into()),
        identity_files: vec!["/keys/a".into(), "/keys/b".into()],
        certificate_files: vec!["/keys/a-cert.pub".into()],
        proxy_jump: "bastion".into(),
        extra_options: "ServerAliveInterval 30".into(),
        auth: AuthMode::Password,
        remote_socket: "/run/docker.sock".into(),
        connect_timeout_secs: 10,
    };
    let text = serde_json::to_string(&ssh).expect("序列化");
    assert!(text.contains("\"identity_files\""));
    assert!(text.contains("\"proxy_jump\""));
    assert!(!text.contains("\"identity_file\""));
    let back: SshConfig = serde_json::from_str(&text).expect("反序列化");
    assert_eq!(back, ssh);
}

#[test]
fn validates_v2_ssh_fields() {
    let base = || SshConfig {
        destination: "web".into(),
        ..SshConfig::default()
    };
    assert!(ssh_host(SshConfig {
        user: Some("bad user".into()),
        ..base()
    })
    .validate()
    .is_err());
    assert!(ssh_host(SshConfig {
        proxy_jump: "a b".into(),
        ..base()
    })
    .validate()
    .is_err());
    assert!(ssh_host(SshConfig {
        extra_options: "Host evil\n".into(),
        ..base()
    })
    .validate()
    .is_err());
    assert!(ssh_host(SshConfig {
        extra_options: "ServerAliveInterval 30\n".into(),
        ..base()
    })
    .validate()
    .is_ok());
    assert!(ssh_host(SshConfig {
        port: Some(0),
        ..base()
    })
    .validate()
    .is_err());
    assert!(ssh_host(SshConfig {
        destination: "bad*alias".into(),
        ..base()
    })
    .validate()
    .is_err());
}
