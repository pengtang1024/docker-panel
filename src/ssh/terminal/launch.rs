//! 终端启动目标与进程/SSH 命令构造（0.22.0 容器 Shell 与 SSH shell 共用）。

use std::io::Read;
use std::sync::mpsc::Sender;

use portable_pty::CommandBuilder;

use crate::hosts::{HostConfig, SshConfig};
use crate::ssh::{askpass, known_hosts};

use super::manager::Command;

/// 会话目标：SSH 主机交互 shell，或运行中容器的 `docker exec` shell。
pub(super) enum Target {
    Ssh {
        host: HostConfig,
        ssh: SshConfig,
    },
    Container {
        host: HostConfig,
        container_id: String,
        title: String,
    },
}

/// 构造 SSH 命令（可选远端命令）；返回 askpass 会话用于结束时清理。
pub(super) fn ssh_command(
    host: &HostConfig,
    ssh: &SshConfig,
    remote: Option<String>,
) -> Result<(CommandBuilder, Option<askpass::AskpassSession>), String> {
    let config_file = crate::ssh::config::materialize(&host.id, ssh)?;
    known_hosts::ensure_trusted(&config_file, &ssh.destination, true)?;

    let mut command = CommandBuilder::new("ssh");
    command.arg("-F");
    command.arg(&config_file);
    command.arg("-tt");
    command.arg("-o");
    command.arg("BatchMode=no");
    command.arg("-o");
    command.arg("StrictHostKeyChecking=yes");
    command.arg("-o");
    command.arg("RequestTTY=force");
    command.env("TERM", "xterm-256color");
    let auth = askpass::register_session(&host.id, &host.label, true);
    if let Some(session) = auth.as_ref() {
        for (key, value) in &session.envs {
            command.env(key, value);
        }
    }
    command.arg(ssh.destination.trim());
    if let Some(remote) = remote {
        command.arg(remote);
    }
    Ok((command, auth))
}

pub(super) fn read_pty(mut reader: Box<dyn Read + Send>, commands: Sender<Command>) {
    let mut buffer = [0u8; 8192];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                if commands
                    .send(Command::Output(buffer[..count].to_vec()))
                    .is_err()
                {
                    return;
                }
            }
            Err(_) => break,
        }
    }
    let _ = commands.send(Command::Eof);
}
