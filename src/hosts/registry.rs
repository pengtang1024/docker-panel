//! 运行期主机状态与注册表（内存模型）。
//!
//! 注册表是主机栏的唯一数据源：配置 + 当前客户端 + 状态 + 计数。
//! 读盘 / 落盘见 [`super::store`]，建连见 [`super::connect`]。

use std::collections::BTreeMap;

use bollard::Docker;

use super::config::{HostConfig, HostKind};
use super::connect::Probe;

/// UI 显示用的连接状态码（与 Slint 侧约定一致）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostStatus {
    Local,
    Connected,
    Connecting,
    Error,
    Disabled,
}

impl HostStatus {
    pub fn code(self) -> i32 {
        match self {
            Self::Local => 0,
            Self::Connected => 1,
            Self::Connecting => 2,
            Self::Error => 3,
            Self::Disabled => 4,
        }
    }
}

/// 运行期主机状态：配置 + 当前客户端 + 最近一次探测结果。
pub struct HostRuntime {
    pub config: HostConfig,
    pub status: HostStatus,
    pub last_error: String,
    pub version: String,
    pub running: i32,
    pub total: i32,
    pub client: Option<Docker>,
    /// 当前客户端对应的连接目标（激活主机时交给 `docker::set_active`）。
    pub endpoint: Option<crate::docker::ActiveTarget>,
}

impl HostRuntime {
    pub(super) fn new(config: HostConfig) -> Self {
        let status = if config.kind == HostKind::Local {
            HostStatus::Local
        } else {
            HostStatus::Disabled
        };
        Self {
            config,
            status,
            last_error: String::new(),
            version: String::new(),
            running: 0,
            total: 0,
            client: None,
            endpoint: None,
        }
    }

    /// 更新配置；连接相关字段变化时丢弃旧客户端，返回是否需要重连。
    pub fn replace_config(&mut self, config: HostConfig) -> bool {
        let conn_changed = self.config.kind != config.kind || self.config.ssh != config.ssh;
        self.config = config;
        if conn_changed {
            self.client = None;
            self.endpoint = None;
            self.status = if self.config.kind == HostKind::Local {
                HostStatus::Local
            } else {
                HostStatus::Disabled
            };
            self.last_error.clear();
            self.version.clear();
            self.running = 0;
            self.total = 0;
        }
        conn_changed
    }
}

/// 主机注册表：配置 + 运行期状态。
pub struct HostRegistry {
    pub(super) active_id: String,
    pub(super) hosts: BTreeMap<String, HostRuntime>,
}

impl HostRegistry {
    pub fn active_id(&self) -> &str {
        &self.active_id
    }

    pub fn set_active(&mut self, id: &str) -> bool {
        if self.hosts.contains_key(id) && self.active_id != id {
            self.active_id = id.to_string();
            true
        } else {
            false
        }
    }

    pub fn get(&self, id: &str) -> Option<&HostRuntime> {
        self.hosts.get(id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut HostRuntime> {
        self.hosts.get_mut(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &HostRuntime> {
        self.hosts.values()
    }

    pub fn configs(&self) -> Vec<HostConfig> {
        self.hosts.values().map(|h| h.config.clone()).collect()
    }

    pub fn add(&mut self, config: HostConfig) -> Result<(), String> {
        config.validate()?;
        if config.kind == HostKind::Local {
            return Err(crate::i18n::t("Cannot add the local host twice"));
        }
        if self.hosts.contains_key(&config.id) {
            return Err(crate::i18n::t("Host ID already exists"));
        }
        self.hosts
            .insert(config.id.clone(), HostRuntime::new(config));
        Ok(())
    }

    /// 更新配置，返回连接参数是否变化（需要重连）。
    pub fn update(&mut self, config: HostConfig) -> Result<bool, String> {
        config.validate()?;
        let runtime = self
            .hosts
            .get_mut(&config.id)
            .ok_or_else(|| crate::i18n::t("Host not found"))?;
        Ok(runtime.replace_config(config))
    }

    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        if id == "local" {
            return Err(crate::i18n::t("The local host cannot be removed"));
        }
        self.hosts
            .remove(id)
            .map(|_| ())
            .ok_or_else(|| crate::i18n::t("Host not found"))
    }

    pub fn set_status(&mut self, id: &str, status: HostStatus, error: String) -> bool {
        let Some(rt) = self.hosts.get_mut(id) else {
            return false;
        };
        let changed = rt.status != status || rt.last_error != error;
        rt.status = status;
        rt.last_error = error;
        changed
    }

    pub fn set_probe(&mut self, id: &str, probe: &Probe) -> bool {
        let Some(rt) = self.hosts.get_mut(id) else {
            return false;
        };
        let changed = rt.status != HostStatus::Connected
            || rt.version != probe.version
            || rt.running != probe.running
            || rt.total != probe.total
            || !rt.last_error.is_empty();
        rt.status = HostStatus::Connected;
        rt.last_error.clear();
        rt.version = probe.version.clone();
        rt.running = probe.running;
        rt.total = probe.total;
        changed
    }

    pub fn set_counts(&mut self, id: &str, running: i32, total: i32) -> bool {
        let Some(rt) = self.hosts.get_mut(id) else {
            return false;
        };
        let changed = rt.running != running || rt.total != total;
        rt.running = running;
        rt.total = total;
        changed
    }

    pub fn set_version(&mut self, id: &str, version: String) -> bool {
        let Some(rt) = self.hosts.get_mut(id) else {
            return false;
        };
        let changed = rt.version != version;
        rt.version = version;
        changed
    }
}

impl Default for HostRegistry {
    fn default() -> Self {
        let local = HostRuntime::new(HostConfig::local());
        let mut hosts = BTreeMap::new();
        hosts.insert("local".into(), local);
        Self {
            active_id: "local".into(),
            hosts,
        }
    }
}
