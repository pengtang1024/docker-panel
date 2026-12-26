//! 自动发现 `~/.ssh/config` 之外的主机：per-IP 私钥文件与已知主机里的 IP。
//!
//! 来源：
//! - `~/.ssh/<IP>_*` 私钥文件（内容以 `-----BEGIN ` 开头、非 `.pub`）→ 该 IP；
//! - 生效的 `UserKnownHostsFile`（配置里没写时用 `~/.ssh/known_hosts`）里的
//!   明文 IPv4 主机（22 端口）；哈希过的条目与自定义端口跳过，无法还原主机名。
//!
//! 约定：这类主机按本机 per-IP 私钥的既有用法以 `root` 探测；若实际用户不是 root，
//! 点候选行把目标改成 `user@IP`（并可改私钥）后「保存」即可。已在 ssh config 里被
//! 同 `(host, user)` 覆盖的主机不重复列出；同一台机器换了地址（host key 相同）时，
//! 复用已找到的 per-IP 私钥（例如 ZeroTier 地址沿用公网 IP 的私钥）。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use super::connect::expand_tilde;
use super::ssh_config::{self, ConfigScan};

/// 自动发现主机默认登录用户（本机 `<IP>_*` 私钥均对应 root）。
const DEFAULT_USER: &str = "root";
/// 私钥文件头（PEM / OpenSSH 私钥均以它开头）。
const PRIVATE_KEY_PREFIX: &[u8] = b"-----BEGIN ";

/// 一条自动发现的主机候选。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredHost {
    /// 候选/缓存唯一键（不展示）。
    pub key: String,
    /// 展示名：ssh config 别名或 IP。
    pub alias: String,
    /// 实际 ssh 目标：别名或 `user@IP`。
    pub destination: String,
    /// 自动发现匹配到的私钥绝对路径；空 = 走 ssh config / agent。
    pub identity_file: String,
}

/// 发现全部候选主机：ssh config 别名在前，自动发现的 IP 主机按 IP 排序在后。
pub fn discover_hosts() -> Result<Vec<DiscoveredHost>, String> {
    let scan = ssh_config::scan_config()?;
    let home = std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from);
    let ssh_dir = home.as_ref().map(|home| home.join(".ssh"));
    let effective = effective_known_hosts(&scan, home.as_deref());
    let mut shared = Vec::new();
    if let Some(home) = home.as_deref() {
        let default = home.join(".ssh").join("known_hosts");
        if !effective.contains(&default) {
            shared.push(default);
        }
    }
    Ok(assemble(scan, ssh_dir.as_deref(), &effective, &shared))
}

/// 生效的已知主机文件：配置里写了 `UserKnownHostsFile` 就用它，否则默认 `~/.ssh/known_hosts`。
fn effective_known_hosts(scan: &ConfigScan, home: Option<&Path>) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for raw in &scan.known_hosts_files {
        let raw = raw.trim();
        if raw.is_empty() || raw.eq_ignore_ascii_case("none") || raw == "/dev/null" {
            continue;
        }
        let path = PathBuf::from(expand_tilde(raw));
        let path = if path.is_absolute() {
            path
        } else if let Some(home) = home {
            home.join(path)
        } else {
            path
        };
        if !files.contains(&path) {
            files.push(path);
        }
    }
    if files.is_empty() {
        if let Some(home) = home {
            files.push(home.join(".ssh").join("known_hosts"));
        }
    }
    files
}

/// 汇总候选：ssh config 别名 + 未被别名覆盖的自动发现 IP。
fn assemble(
    scan: ConfigScan,
    ssh_dir: Option<&Path>,
    effective_known_hosts: &[PathBuf],
    shared_known_hosts: &[PathBuf],
) -> Vec<DiscoveredHost> {
    let mut hosts: Vec<DiscoveredHost> = scan
        .aliases
        .iter()
        .map(|alias| DiscoveredHost {
            key: format!("alias:{alias}"),
            alias: alias.clone(),
            destination: alias.clone(),
            identity_file: String::new(),
        })
        .collect();

    let direct_keys = ssh_dir.map(key_files).unwrap_or_default();
    let effective_records = read_known_hosts(effective_known_hosts);
    let mut all_records = effective_records.clone();
    all_records.extend(read_known_hosts(shared_known_hosts));

    // host key 相同的机器视为同一台，复用其 per-IP 私钥。
    let mut key_by_host_key: HashMap<(String, String), String> = HashMap::new();
    for record in &all_records {
        let Some(identity) = record
            .hosts
            .iter()
            .find_map(|(ip, _)| direct_keys.get(ip))
            .map(|path| path.to_string_lossy().into_owned())
        else {
            continue;
        };
        key_by_host_key
            .entry((record.key_type.clone(), record.key_blob.clone()))
            .or_insert(identity);
    }

    let mut ips: BTreeSet<Ipv4Addr> = direct_keys.keys().copied().collect();
    for record in &effective_records {
        for (ip, port) in &record.hosts {
            if *port == 22 {
                ips.insert(*ip);
            }
        }
    }

    let alias_names: HashSet<String> = scan
        .aliases
        .iter()
        .map(|alias| alias.to_ascii_lowercase())
        .collect();
    let endpoints: HashSet<(String, String)> = scan.endpoints.into_iter().collect();
    let root = DEFAULT_USER.to_string();
    for ip in ips {
        let ip_text = ip.to_string();
        if alias_names.contains(&ip_text) || endpoints.contains(&(ip_text.clone(), root.clone())) {
            continue;
        }
        let identity = direct_keys
            .get(&ip)
            .map(|path| path.to_string_lossy().into_owned())
            .or_else(|| {
                effective_records
                    .iter()
                    .filter(|record| record.hosts.contains(&(ip, 22)))
                    .find_map(|record| {
                        key_by_host_key
                            .get(&(record.key_type.clone(), record.key_blob.clone()))
                            .cloned()
                    })
            })
            .unwrap_or_default();
        hosts.push(DiscoveredHost {
            key: format!("ip:{ip_text}"),
            alias: ip_text.clone(),
            destination: format!("{DEFAULT_USER}@{ip_text}"),
            identity_file: identity,
        });
    }
    hosts
}

/// `~/.ssh` 下按 `<IP>_*` 命名且内容是私钥的文件 → IP。
fn key_files(ssh_dir: &Path) -> BTreeMap<Ipv4Addr, PathBuf> {
    let Ok(entries) = fs::read_dir(ssh_dir) else {
        return BTreeMap::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    let mut out = BTreeMap::new();
    for path in paths {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if name.ends_with(".pub") {
            continue;
        }
        let Some((prefix, _)) = name.split_once('_') else {
            continue;
        };
        let Ok(ip) = prefix.parse::<Ipv4Addr>() else {
            continue;
        };
        if !is_private_key(&path) {
            continue;
        }
        out.entry(ip).or_insert(path);
    }
    out
}

/// 只看文件头，避免把同名普通文件/证书误当私钥。
fn is_private_key(path: &Path) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut head = [0u8; 16];
    let Ok(read) = file.read(&mut head) else {
        return false;
    };
    head[..read].starts_with(PRIVATE_KEY_PREFIX)
}

/// known_hosts 里的一条明文记录（哈希主机名无法还原，已跳过）。
#[derive(Clone, Debug)]
struct KnownHostRecord {
    /// `(IPv4, 端口)`；端口未写为 22。
    hosts: Vec<(Ipv4Addr, u16)>,
    key_type: String,
    key_blob: String,
}

fn read_known_hosts(paths: &[PathBuf]) -> Vec<KnownHostRecord> {
    let mut out = Vec::new();
    for path in paths {
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let tokens: Vec<&str> = line.split_whitespace().collect();
            // @cert-authority / @revoked 等标记行不参与自动发现。
            if tokens.len() < 3 || tokens[0].starts_with('@') {
                continue;
            }
            let hosts: Vec<(Ipv4Addr, u16)> = tokens[0]
                .split(',')
                .filter(|part| !part.starts_with('|'))
                .filter_map(|part| {
                    let (host, port) = split_host_port(part);
                    Some((host.parse::<Ipv4Addr>().ok()?, port))
                })
                .collect();
            if hosts.is_empty() {
                continue;
            }
            out.push(KnownHostRecord {
                hosts,
                key_type: tokens[1].to_string(),
                key_blob: tokens[2].to_string(),
            });
        }
    }
    out
}

/// `[host]:port` → `(host, port)`；普通主机名/无端口默认 22。
fn split_host_port(raw: &str) -> (&str, u16) {
    if let Some(rest) = raw.strip_prefix('[') {
        if let Some((host, tail)) = rest.split_once(']') {
            let port = tail
                .strip_prefix(':')
                .and_then(|port| port.parse().ok())
                .unwrap_or(22);
            return (host, port);
        }
    }
    (raw, 22)
}

#[cfg(test)]
#[path = "discovery_tests.rs"]
mod tests;
