//! 隧道规则持久化（tunnels.json，0600）。

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TunnelRule {
    pub id: String,
    pub host_id: String,
    pub kind: String,
    pub bind_host: String,
    pub bind_port: u16,
    pub target_host: String,
    pub target_port: u16,
    pub auto_start: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct RulesDoc {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    rules: Vec<TunnelRule>,
}

pub(super) fn load() -> Vec<TunnelRule> {
    let Some(path) = rules_path() else {
        return Vec::new();
    };
    let Ok(text) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let Ok(doc) = serde_json::from_str::<RulesDoc>(&text) else {
        return Vec::new();
    };
    doc.rules
        .into_iter()
        .filter(|rule| {
            matches!(rule.kind.as_str(), "local" | "remote" | "dynamic")
                && !rule.id.is_empty()
                && rule.bind_port > 0
        })
        .collect()
}

pub(super) fn save(rules: &[TunnelRule]) -> Result<(), String> {
    let path = rules_path().ok_or_else(|| "cannot resolve config path".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
        restrict_dir(parent);
    }
    let doc = RulesDoc {
        schema_version: 1,
        rules: rules.to_vec(),
    };
    let text = serde_json::to_string_pretty(&doc).map_err(|e| format!("{e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text).map_err(|e| format!("{e}"))?;
    restrict_file(&tmp);
    fs::rename(&tmp, &path).map_err(|e| format!("{e}"))
}

pub(super) fn new_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    format!("t{millis}")
}

fn rules_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("docker-panel").join("tunnels.json"))
}

#[cfg(unix)]
fn restrict_dir(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
}

#[cfg(unix)]
fn restrict_file(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}
