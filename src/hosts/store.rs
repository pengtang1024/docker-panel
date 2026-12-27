//! `hosts.json` 读写：原子写 + 字段级校验回落。
//!
//! 文件里没有任何口令或密钥内容，只记录目标 / 端口 / 私钥**路径**；
//! 权限固定 `0600`（目录 `0700`）。

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::config::HostConfig;
use super::registry::{HostRegistry, HostRuntime};

/// 磁盘形态：`schema_version` / `active_id` / `hosts[]`。
#[derive(Serialize, Deserialize)]
pub(super) struct HostDoc {
    #[serde(default = "default_schema")]
    schema_version: u32,
    #[serde(default = "default_active")]
    active_id: String,
    #[serde(default)]
    hosts: Vec<HostConfig>,
}

impl HostRegistry {
    /// 读盘；文件缺失 / 损坏一律回落「只有本机」，单条非法只丢弃该条。
    pub fn load() -> Self {
        let Some(path) = hosts_path() else {
            return Self::default();
        };
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(_) => return Self::default(),
        };
        match serde_json::from_str::<HostDoc>(&text) {
            Ok(doc) => Self::from_doc(doc),
            Err(_) => Self::default(),
        }
    }

    fn from_doc(doc: HostDoc) -> Self {
        let legacy = doc.schema_version < 2;
        let mut hosts = std::collections::BTreeMap::new();
        for mut cfg in doc.hosts {
            if legacy {
                cfg.migrate_legacy();
            }
            if cfg.validate().is_ok() {
                hosts
                    .entry(cfg.id.clone())
                    .or_insert_with(|| HostRuntime::new(cfg));
            }
        }
        hosts
            .entry("local".into())
            .or_insert_with(|| HostRuntime::new(HostConfig::local()));
        let active_id = if hosts.contains_key(doc.active_id.trim()) {
            doc.active_id
        } else {
            "local".into()
        };
        Self { active_id, hosts }
    }

    /// 原子落盘（临时文件 + rename），失败只返回错误、不破坏已有文件。
    pub fn save(&self) -> Result<(), String> {
        let Some(path) = hosts_path() else {
            return Err("无法确定配置文件路径".into());
        };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("创建配置目录失败: {e}"))?;
            restrict_dir(dir);
        }
        let doc = HostDoc {
            schema_version: 2,
            active_id: self.active_id.clone(),
            hosts: self.configs(),
        };
        let text =
            serde_json::to_string_pretty(&doc).map_err(|e| format!("序列化主机配置失败: {e}"))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, text).map_err(|e| format!("写入主机配置失败: {e}"))?;
        restrict_file(&tmp);
        fs::rename(&tmp, &path).map_err(|e| format!("保存主机配置失败: {e}"))
    }
}

fn hosts_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("docker-panel").join("hosts.json"))
}

#[cfg(unix)]
fn restrict_dir(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
}

#[cfg(not(unix))]
fn restrict_dir(_path: &std::path::Path) {}

#[cfg(unix)]
fn restrict_file(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_file(_path: &std::path::Path) {}

fn default_schema() -> u32 {
    1
}

fn default_active() -> String {
    "local".into()
}
