//! 隧道 worker：规则增删改、ssh -N 进程启动/停止/退出回收。

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};

use crate::hosts::HostConfig;
use crate::i18n::t;
use crate::models::{Msg, TunnelRuleInfo, TunnelUpdate};

use super::manager::{Command, Event};
use super::process::Running;
use super::rules::{self, TunnelRule};

pub(super) struct Worker {
    pub(super) tx: Sender<Msg>,
    pub(super) events: Sender<Event>,
    pub(super) rules: Vec<TunnelRule>,
    pub(super) running: HashMap<String, Running>,
    pub(super) statuses: HashMap<String, String>,
    pub(super) current_host: Option<String>,
    pub(super) last_status: String,
}

pub(super) fn run(receiver: Receiver<Event>, tx: Sender<Msg>, events: Sender<Event>) {
    let mut worker = Worker {
        tx,
        events,
        rules: rules::load(),
        running: HashMap::new(),
        statuses: HashMap::new(),
        current_host: None,
        last_status: String::new(),
    };
    while let Ok(event) = receiver.recv() {
        match event {
            Event::Command(command) => worker.handle(*command),
            Event::Exited { id, code, error } => worker.exited(id, code, error),
        }
    }
}

impl Worker {
    pub(super) fn snapshot(&self) {
        let rules = self
            .rules
            .iter()
            .filter(|rule| self.current_host.as_ref() == Some(&rule.host_id))
            .map(|rule| {
                let running = self.running.contains_key(&rule.id);
                let bind_text = format!("{}:{}", rule.bind_host, rule.bind_port);
                let target_text = if rule.kind == "dynamic" {
                    "SOCKS5".to_string()
                } else {
                    format!("{}:{}", rule.target_host, rule.target_port)
                };
                TunnelRuleInfo {
                    id: rule.id.clone(),
                    host_id: rule.host_id.clone(),
                    kind: rule.kind.clone(),
                    bind_host: rule.bind_host.clone(),
                    bind_port: rule.bind_port.to_string(),
                    target_host: rule.target_host.clone(),
                    target_port: rule.target_port.to_string(),
                    auto_start: rule.auto_start,
                    bind_text,
                    target_text,
                    running,
                    status: self.statuses.get(&rule.id).cloned().unwrap_or_default(),
                }
            })
            .collect();
        let _ = self.tx.send(Msg::Tunnel(TunnelUpdate {
            rules: Some(rules),
            status: self.last_status.clone(),
        }));
    }

    fn fail(&mut self, error: String) {
        self.last_status = error;
        self.snapshot();
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Open(host) => {
                self.current_host = Some(host.id.clone());
                self.last_status.clear();
                self.snapshot();
                let ids: Vec<String> = self
                    .rules
                    .iter()
                    .filter(|rule| rule.host_id == host.id && rule.auto_start)
                    .map(|rule| rule.id.clone())
                    .collect();
                for id in ids {
                    if !self.running.contains_key(&id) {
                        self.start_rule(&host, &id);
                    }
                }
                self.snapshot();
            }
            Command::Save {
                host,
                edit_id,
                kind,
                bind_host,
                bind_port,
                target_host,
                target_port,
                auto_start,
            } => self.save_rule(
                &host,
                edit_id,
                kind,
                bind_host,
                bind_port,
                target_host,
                target_port,
                auto_start,
            ),
            Command::Delete(id) => {
                self.stop_rule(&id);
                self.rules.retain(|rule| rule.id != id);
                self.statuses.remove(&id);
                self.last_status = t("Tunnel deleted");
                if let Err(error) = rules::save(&self.rules) {
                    self.fail(error);
                } else {
                    self.snapshot();
                }
            }
            Command::Start { host, id } => {
                self.start_rule(&host, &id);
                self.snapshot();
            }
            Command::Stop(id) => {
                self.stop_rule(&id);
                self.last_status = t("Tunnel stopped");
                self.snapshot();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn save_rule(
        &mut self,
        host: &HostConfig,
        edit_id: String,
        kind: String,
        bind_host: String,
        bind_port: String,
        target_host: String,
        target_port: String,
        auto_start: bool,
    ) {
        let valid_kind = matches!(kind.as_str(), "local" | "remote" | "dynamic");
        if !valid_kind {
            self.fail(t("Invalid tunnel type"));
            return;
        }
        let Ok(bind_port) = bind_port.trim().parse::<u16>() else {
            self.fail(t("Invalid port"));
            return;
        };
        if bind_port == 0 {
            self.fail(t("Invalid port"));
            return;
        }
        let target_host = target_host.trim().to_string();
        let target_port = target_port.trim().parse::<u16>().unwrap_or(0);
        if kind != "dynamic" && (target_host.is_empty() || target_port == 0) {
            self.fail(t("Target host and port are required"));
            return;
        }
        let bind_host = if bind_host.trim().is_empty() {
            "127.0.0.1".to_string()
        } else {
            bind_host.trim().to_string()
        };
        if let Some(id) = self
            .rules
            .iter()
            .find(|rule| rule.id == edit_id)
            .map(|rule| rule.id.clone())
        {
            self.stop_rule(&id);
            if let Some(rule) = self.rules.iter_mut().find(|rule| rule.id == id) {
                rule.kind = kind;
                rule.bind_host = bind_host;
                rule.bind_port = bind_port;
                rule.target_host = target_host;
                rule.target_port = target_port;
                rule.auto_start = auto_start;
            }
            self.last_status = t("Tunnel saved");
            if let Err(error) = rules::save(&self.rules) {
                self.fail(error);
            } else {
                self.snapshot();
            }
            return;
        }
        let mut id = rules::new_id();
        while self.rules.iter().any(|rule| rule.id == id) {
            id = rules::new_id();
        }
        self.rules.push(TunnelRule {
            id: id.clone(),
            host_id: host.id.clone(),
            kind,
            bind_host,
            bind_port,
            target_host,
            target_port,
            auto_start,
        });
        self.statuses.insert(id, t("Stopped"));
        self.last_status = t("Tunnel saved");
        if let Err(error) = rules::save(&self.rules) {
            self.fail(error);
        } else {
            self.snapshot();
        }
    }
}
