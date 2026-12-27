//! 隧道进程生命周期：启动、停止、退出回收。

use std::io::Read;
use std::process::{Child, Command as ProcessCommand, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::hosts::HostConfig;
use crate::i18n::t;
use crate::ssh::{askpass, known_hosts};

use super::manager::Event;
use super::rules::TunnelRule;
use super::worker::Worker;

pub(super) struct Running {
    pub(super) child: Arc<Mutex<Child>>,
    pub(super) auth: Option<askpass::AskpassSession>,
}

impl Worker {
    pub(super) fn start_rule(&mut self, host: &HostConfig, id: &str) {
        if self.running.contains_key(id) {
            return;
        }
        let Some(rule) = self.rules.iter().find(|rule| rule.id == id).cloned() else {
            return;
        };
        match self.spawn_rule(host, &rule) {
            Ok(()) => {
                self.statuses.insert(id.to_string(), t("Running"));
            }
            Err(error) => {
                self.statuses.insert(id.to_string(), error);
            }
        }
    }

    pub(super) fn spawn_rule(
        &mut self,
        host: &HostConfig,
        rule: &TunnelRule,
    ) -> Result<(), String> {
        let ssh = host
            .ssh
            .clone()
            .ok_or_else(|| t("Tunnels are only available for SSH hosts"))?;
        let config_file = crate::ssh::config::materialize(&host.id, &ssh)?;
        known_hosts::ensure_trusted(&config_file, &ssh.destination, true)?;
        let auth = askpass::register_session(&host.id, &host.label, true);
        let bind_host = if rule.bind_host.trim().is_empty() {
            "127.0.0.1"
        } else {
            rule.bind_host.trim()
        };
        let mut command = ProcessCommand::new("ssh");
        command.arg("-N");
        command.arg("-F").arg(&config_file);
        command.arg("-o").arg("ExitOnForwardFailure=yes");
        command.arg("-o").arg("BatchMode=no");
        command.arg("-o").arg("StrictHostKeyChecking=yes");
        match rule.kind.as_str() {
            "local" => {
                command.arg("-L").arg(format!(
                    "{bind_host}:{}:{}:{}",
                    rule.bind_port, rule.target_host, rule.target_port
                ));
            }
            "remote" => {
                command.arg("-R").arg(format!(
                    "{bind_host}:{}:{}:{}",
                    rule.bind_port, rule.target_host, rule.target_port
                ));
            }
            "dynamic" => {
                command
                    .arg("-D")
                    .arg(format!("{bind_host}:{}", rule.bind_port));
            }
            _ => return Err(t("Invalid tunnel type")),
        }
        command.arg(ssh.destination.trim());
        command.stdin(Stdio::null());
        command.stdout(Stdio::null());
        command.stderr(Stdio::piped());
        if let Some(session) = auth.as_ref() {
            for (key, value) in &session.envs {
                command.env(key, value);
            }
        }
        let mut child = command.spawn().map_err(|e| {
            if let Some(auth) = auth.as_ref() {
                askpass::discard_session(&auth.token);
            }
            format!("{}: {e}", t("Tunnel start failed"))
        })?;
        let stderr = child.stderr.take();
        let shared = Arc::new(Mutex::new(child));
        let monitor_child = shared.clone();
        let events = self.events.clone();
        let id = rule.id.clone();
        thread::spawn(move || {
            let mut error = stderr;
            let (code, text) = loop {
                let status = match monitor_child.lock() {
                    Ok(mut child) => child.try_wait(),
                    Err(_) => break (None, "child lock poisoned".to_string()),
                };
                match status {
                    Ok(Some(status)) => {
                        let mut text = String::new();
                        if let Some(mut stream) = error.take() {
                            let _ = stream.read_to_string(&mut text);
                        }
                        break (status.code(), text);
                    }
                    Ok(None) => thread::sleep(Duration::from_millis(200)),
                    Err(e) => break (None, e.to_string()),
                }
            };
            let last_line = text
                .lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("")
                .trim()
                .to_string();
            let _ = events.send(Event::Exited {
                id,
                code,
                error: last_line,
            });
        });
        self.running.insert(
            rule.id.clone(),
            Running {
                child: shared,
                auth,
            },
        );
        Ok(())
    }

    pub(super) fn stop_rule(&mut self, id: &str) {
        if let Some(running) = self.running.remove(id) {
            if let Ok(mut child) = running.child.lock() {
                let _ = child.kill();
            }
            if let Some(auth) = running.auth.as_ref() {
                askpass::discard_session(&auth.token);
            }
        }
        self.statuses.insert(id.to_string(), t("Stopped"));
    }

    pub(super) fn exited(&mut self, id: String, code: Option<i32>, error: String) {
        let Some(running) = self.running.remove(&id) else {
            return;
        };
        if let Some(auth) = running.auth.as_ref() {
            askpass::discard_session(&auth.token);
        }
        let status = if code == Some(0) {
            t("Stopped")
        } else if error.is_empty() {
            format!("{} ({code:?})", t("Tunnel exited"))
        } else {
            format!("{}: {error}", t("Tunnel exited"))
        };
        self.statuses.insert(id, status);
        self.snapshot();
    }
}
