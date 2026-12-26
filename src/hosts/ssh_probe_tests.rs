//! `ssh_probe` 的行为测试：不依赖真实网络 / ssh。

use super::{
    classify, parse_ssh_g, probe_args, probe_args_with_identity, ProbeFailure, ProbeStage,
    RemoteInfo,
};

// ---------- parse_ssh_g / ResolvedSsh ----------

#[test]
fn parses_values_and_keeps_first_identity_file() {
    let output = "\
host web-1
hostname 10.0.0.11
user deploy
port 2222
identityfile /home/u/.ssh/id_ed25519
identityfile /home/u/.ssh/id_rsa
proxyjump none
";
    let resolved = parse_ssh_g(output, "web-1");
    assert_eq!(resolved.alias, "web-1");
    assert_eq!(resolved.hostname, "10.0.0.11");
    assert_eq!(resolved.user, "deploy");
    assert_eq!(resolved.port, 2222);
    assert_eq!(resolved.identity_file, "/home/u/.ssh/id_ed25519");
    assert_eq!(resolved.proxy_jump, "none");
    assert_eq!(resolved.proxy(), "");
    assert_eq!(resolved.target(), "deploy@10.0.0.11:2222");
}

#[test]
fn missing_keys_fall_back_to_defaults() {
    let resolved = parse_ssh_g("", "prod");
    assert_eq!(resolved.alias, "prod");
    assert_eq!(resolved.hostname, "prod");
    assert_eq!(resolved.user, "");
    assert_eq!(resolved.port, 22);
    assert_eq!(resolved.identity_file, "");
    assert_eq!(resolved.proxy_jump, "");
}

#[test]
fn invalid_port_falls_back_to_22() {
    let resolved = parse_ssh_g("port not-a-port\nhostname db\n", "alias");
    assert_eq!(resolved.port, 22);
    assert_eq!(resolved.hostname, "db");
}

#[test]
fn keys_are_case_insensitive() {
    let resolved = parse_ssh_g("HostName DB\nUSER admin\nPORT 2200\n", "a");
    assert_eq!(resolved.hostname, "DB");
    assert_eq!(resolved.user, "admin");
    assert_eq!(resolved.port, 2200);
}

#[test]
fn proxy_display_trims_and_hides_none() {
    let resolved = parse_ssh_g("proxyjump  jump.example:2200 \n", "a");
    assert_eq!(resolved.proxy(), "jump.example:2200");

    let mut resolved = parse_ssh_g("proxyjump none\n", "a");
    assert_eq!(resolved.proxy(), "");
    resolved.proxy_jump = " NONE ".into();
    assert_eq!(resolved.proxy(), "");
}

// ---------- probe_args ----------

#[test]
fn probe_args_builds_non_interactive_ssh_command() {
    let args = probe_args("web-1", "/var/run/docker.sock").expect("合法参数");
    assert_eq!(args[0], "-o");
    assert_eq!(args[1], "BatchMode=yes");
    assert_eq!(args.iter().filter(|arg| arg.as_str() == "-o").count(), 6);
    let alias_at = args.iter().position(|arg| arg == "web-1").expect("alias");
    let tail: Vec<&str> = args[alias_at..].iter().map(String::as_str).collect();
    assert_eq!(
        tail,
        [
            "web-1",
            "env",
            "DOCKER_HOST=unix:///var/run/docker.sock",
            "docker",
            "info",
            "--format",
            // 必须带引号：ssh 会把远端命令拼成一行交给远端 shell，未加引号的 | 会变成管道。
            "'{{.ServerVersion}}|{{.ContainersRunning}}|{{.Containers}}'",
        ]
    );
    // 回归：最后一个参数必须整体被单引号包住，远端 shell 才不会把 | 当管道。
    let format_arg = args.last().expect("format 参数");
    assert!(format_arg.starts_with('\'') && format_arg.ends_with('\''));
    assert_eq!(
        format_arg.trim_matches('\''),
        "{{.ServerVersion}}|{{.ContainersRunning}}|{{.Containers}}"
    );
}

#[test]
fn probe_args_with_identity_pins_the_key() {
    let args = probe_args_with_identity(
        "root@10.0.0.7",
        "/var/run/docker.sock",
        "~/.ssh/7_id_ed25519",
    )
    .expect("合法参数");
    let at = args.iter().position(|arg| arg == "-i").expect("-i");
    assert_eq!(args[at], "-i");
    assert_eq!(args[at + 1], "~/.ssh/7_id_ed25519");
    assert_eq!(args[at + 2], "-o");
    assert_eq!(args[at + 3], "IdentitiesOnly=yes");
    assert_eq!(args[at + 4], "root@10.0.0.7");
}

#[test]
fn probe_args_rejects_unsafe_identity_paths() {
    for identity in ["-bad", "/tmp/key\nname", "/tmp/key\u{7f}"] {
        let err = probe_args_with_identity("web-1", "/var/run/docker.sock", identity)
            .expect_err("应拒绝");
        assert_eq!(err.summary, "Invalid private key path");
    }
    // 空私钥 = 不传 -i（走 ssh config / agent）
    let args = probe_args_with_identity("web-1", "/var/run/docker.sock", "  ").expect("合法");
    assert!(!args.iter().any(|arg| arg == "-i"));
}

#[test]
fn probe_args_rejects_unsafe_sockets() {
    for socket in [
        "",
        "var/run/docker.sock",
        "/var/run/docker.sock:2375",
        "/var/run/docker.sock; rm -rf /",
        "/tmp/my socket.sock",
        "/tmp/$(id).sock",
        "/tmp/a'b.sock",
        "/tmp/a\"b.sock",
        "/tmp/a\nb.sock",
        "/tmp/a`id`.sock",
    ] {
        let err = probe_args("web-1", socket).expect_err("应拒绝");
        assert_eq!(err.stage, ProbeStage::Ssh, "socket {socket:?}");
        assert_eq!(err.summary, "Invalid Docker socket", "socket {socket:?}");
    }
}

#[test]
fn probe_args_rejects_invalid_aliases() {
    for alias in ["", "-oProxyCommand=x", "web 1", "web\t1", "web\n1"] {
        let err = probe_args(alias, "/var/run/docker.sock").expect_err("应拒绝");
        assert_eq!(err.stage, ProbeStage::Ssh, "alias {alias:?}");
        assert_eq!(err.summary, "Invalid SSH target", "alias {alias:?}");
    }
}

// ---------- classify ----------

fn failure(code: i32, stderr: &str) -> ProbeFailure {
    classify(code, "", stderr).expect_err("应失败")
}

#[test]
fn classify_success_parses_counts() {
    assert_eq!(
        classify(0, "27.1.1|3|10\n", ""),
        Ok(RemoteInfo {
            version: "27.1.1".into(),
            running: 3,
            total: 10,
        })
    );
    // stderr 有告警但退出码为 0：仍算成功。
    assert_eq!(
        classify(0, "27.1.1 | 0 | 2\n", "warning: something\n"),
        Ok(RemoteInfo {
            version: "27.1.1".into(),
            running: 0,
            total: 2,
        })
    );
}

#[test]
fn classify_bad_output_is_app_stage() {
    for stdout in [
        "",
        "garbage",
        "27.1.1|3",
        "27.1.1|3|10|extra",
        "27.1.1|x|10",
        "|3|10",
    ] {
        let err = classify(0, stdout, "some warning\n").expect_err("格式错误");
        assert_eq!(err.stage, ProbeStage::App, "stdout {stdout:?}");
        assert_eq!(err.summary, "Unexpected docker info output");
    }
}

#[test]
fn classify_host_key_problems() {
    for stderr in [
        "Host key verification failed.\n",
        "@@@@@@@@\nWarning: remote host identification has changed!\n",
    ] {
        let err = failure(255, stderr);
        assert_eq!(err.stage, ProbeStage::HostKey, "stderr {stderr:?}");
        assert_eq!(err.summary, "Host key not trusted");
    }
}

#[test]
fn classify_docker_permission_beats_generic_auth() {
    let err = failure(
        1,
        "permission denied while trying to connect to the docker daemon socket\n",
    );
    assert_eq!(err.stage, ProbeStage::Permission);
    assert_eq!(err.summary, "Permission denied on the Docker socket");
}

#[test]
fn classify_auth_failures() {
    for stderr in [
        "Permission denied (publickey).\n",
        "no supported authentication methods available\n",
        "sign_and_send_pubkey: agent refused operation\n",
    ] {
        let err = failure(255, stderr);
        assert_eq!(err.stage, ProbeStage::Auth, "stderr {stderr:?}");
        assert_eq!(err.summary, "Authentication failed");
    }
}

#[test]
fn classify_unreachable_network_errors() {
    for stderr in [
        "ssh: Could not resolve hostname nope: Name or service not known\n",
        "ssh: connect to host 10.0.0.1 port 22: Connection refused\n",
        "ssh: connect to host 10.0.0.1 port 22: Connection timed out\n",
        "ssh: connect to host 10.0.0.1 port 22: No route to host\n",
        "ssh: connect to host 10.0.0.1 port 22: Network is unreachable\n",
        "Connection reset by 10.0.0.1 port 22\n",
    ] {
        let err = failure(255, stderr);
        assert_eq!(err.stage, ProbeStage::Ssh, "stderr {stderr:?}");
        assert_eq!(err.summary, "Host unreachable");
    }
}

#[test]
fn classify_missing_remote_docker_cli() {
    for stderr in [
        "sh: 1: docker: not found\n",
        "bash: docker: command not found\n",
        "exec: \"docker\": executable file not found in $PATH\n",
    ] {
        let err = failure(127, stderr);
        assert_eq!(err.stage, ProbeStage::DockerCli, "stderr {stderr:?}");
        assert_eq!(err.summary, "Remote docker CLI not found");
    }
}

#[test]
fn classify_socket_unavailable() {
    for stderr in [
        "Cannot connect to the Docker daemon at unix:///var/run/docker.sock. Is the docker daemon running?\n",
        "docker: dial unix /var/run/docker.sock: connect: no such file or directory\n",
    ] {
        let err = failure(1, stderr);
        assert_eq!(err.stage, ProbeStage::Socket, "stderr {stderr:?}");
        assert_eq!(err.summary, "Docker socket unavailable");
    }
}

#[test]
fn classify_unknown_falls_back_by_exit_code() {
    let err = failure(255, "some ssh failure\n");
    assert_eq!(err.stage, ProbeStage::Ssh);
    assert_eq!(err.summary, "Host unreachable");

    let err = failure(1, "some app failure\n");
    assert_eq!(err.stage, ProbeStage::App);
    assert_eq!(err.summary, "Application connection failed");

    let err = failure(1, "");
    assert_eq!(err.stage, ProbeStage::App);
    assert_eq!(err.detail, "");
}

#[test]
fn detail_is_last_nonempty_line_trimmed_and_truncated() {
    let err = failure(1, "first\n  second line  \n\n");
    assert_eq!(err.detail, "second line");

    let long = "x".repeat(200);
    let err = failure(1, &format!("{long}\n"));
    assert_eq!(err.detail.chars().count(), 160);
}
