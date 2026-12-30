use crate::hosts::{HostConfig, HostKind};
use crate::i18n::t;
use crate::models::TerminalUpdate;

use super::super::session;
use super::registry::{
    activate_existing, activate_with_tx, register_session, send_tabs, send_update, sender,
    session_count,
};

/// 为当前主机打开终端：已存在该主机的会话则激活，否则新建。
pub fn open(host: HostConfig) {
    ensure(host, false);
}

/// 新建一个会话标签（即使该主机已有会话）。
pub fn open_new(host: HostConfig) {
    ensure(host, true);
}

/// 在运行中容器里打开 `docker exec` 交互 shell；同一容器重复打开只激活已有标签。
pub fn open_container(host: HostConfig, container_id: String, container_name: String) {
    let Some(tx) = sender() else {
        return;
    };
    if host.kind == HostKind::Ssh && host.ssh.is_none() {
        send_update(
            &tx,
            TerminalUpdate {
                status: t("SSH host is missing connection settings"),
                ..TerminalUpdate::default()
            },
        );
        return;
    }
    let key = format!("{}::container::{}", host.id, container_id);
    if let Some(id) = activate_existing(&key) {
        activate_with_tx(&tx, id);
        return;
    }
    let title = if host.kind == HostKind::Ssh {
        format!("{} · {}", container_name, host.label)
    } else {
        container_name
    };
    let Some((id, input, rx)) = register_session(key, title.clone()) else {
        return;
    };
    send_tabs(&tx, &t("Starting…"));
    session::spawn(
        id,
        session::Target::Container {
            host,
            container_id,
            title,
        },
        tx,
        rx,
        input,
    );
}

fn ensure(host: HostConfig, force_new: bool) {
    let Some(tx) = sender() else {
        return;
    };
    if host.kind != HostKind::Ssh {
        send_update(
            &tx,
            TerminalUpdate {
                status: t("Terminal is only available for SSH hosts"),
                ..TerminalUpdate::default()
            },
        );
        return;
    }
    let Some(ssh) = host.ssh.clone() else {
        return;
    };
    if !force_new {
        if let Some(id) = activate_existing(&host.id) {
            activate_with_tx(&tx, id);
            return;
        }
    }
    let Some(count) = session_count(&host.id) else {
        return;
    };
    let title = if count == 0 {
        host.label.clone()
    } else {
        format!("{} #{}", host.label, count + 1)
    };
    let Some((id, input, rx)) = register_session(host.id.clone(), title) else {
        return;
    };
    send_tabs(&tx, &t("Starting…"));
    session::spawn(id, session::Target::Ssh { host, ssh }, tx, rx, input);
}
