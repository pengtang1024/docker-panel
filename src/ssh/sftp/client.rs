//! SFTP 连接：spawn 系统 ssh 的 sftp 子系统，并交给 russh-sftp 协议层。

use std::process::Stdio;

use russh_sftp::client::SftpSession;
use tokio::runtime::Runtime;

use crate::hosts::HostConfig;
use crate::i18n::t;
use crate::ssh::{askpass, known_hosts};

pub(super) struct Connection {
    pub session: SftpSession,
    pub child: tokio::process::Child,
    pub auth: Option<askpass::AskpassSession>,
}

impl Drop for Connection {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
        if let Some(auth) = self.auth.as_ref() {
            askpass::discard_session(&auth.token);
        }
    }
}

pub(super) fn connect(rt: &Runtime, host: &HostConfig) -> Result<Connection, String> {
    let ssh = host
        .ssh
        .clone()
        .ok_or_else(|| t("SFTP is only available for SSH hosts"))?;
    let config_file = crate::ssh::config::materialize(&host.id, &ssh)?;
    known_hosts::ensure_trusted(&config_file, &ssh.destination, true)?;
    let auth = askpass::register_session(&host.id, &host.label, true);

    let mut command = tokio::process::Command::new("ssh");
    command.arg("-F");
    command.arg(&config_file);
    command.arg("-s");
    command.arg("-o");
    command.arg("BatchMode=no");
    command.arg("-o");
    command.arg("StrictHostKeyChecking=yes");
    command.arg(ssh.destination.trim());
    command.arg("sftp");
    command.stdin(Stdio::piped());
    command.stdout(Stdio::piped());
    command.stderr(Stdio::inherit());
    command.kill_on_drop(true);
    if let Some(session) = auth.as_ref() {
        for (key, value) in &session.envs {
            command.env(key, value);
        }
    }
    let mut child = {
        // tokio::process::Command 需要 reactor 上下文；worker 线程不是 async 任务。
        let _guard = rt.enter();
        command
            .spawn()
            .map_err(|e| format!("{}: {e}", t("SFTP connection failed")))?
    };
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| format!("{}: stdout unavailable", t("SFTP connection failed")))?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| format!("{}: stdin unavailable", t("SFTP connection failed")))?;
    let stream = tokio::io::join(stdout, stdin);
    let session = match rt.block_on(SftpSession::new(stream)) {
        Ok(session) => session,
        Err(error) => {
            let _ = child.start_kill();
            if let Some(auth) = auth.as_ref() {
                askpass::discard_session(&auth.token);
            }
            return Err(format!("{}: {error}", t("SFTP handshake failed")));
        }
    };
    session.set_timeout(30);
    Ok(Connection {
        session,
        child,
        auth,
    })
}
