//! `discovery` 的行为测试：在临时目录里造 config / 私钥 / known_hosts。

use std::fs;
use std::path::PathBuf;

use super::*;
use crate::hosts::ssh_config::scan_config_at;

const PRIVATE_KEY: &str =
    "-----BEGIN OPENSSH PRIVATE KEY-----\ntest\n-----END OPENSSH PRIVATE KEY-----\n";

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "docker-panel-discovery-{tag}-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("创建临时目录");
        Self(dir)
    }

    fn write(&self, name: &str, content: &str) -> PathBuf {
        let path = self.0.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("创建配置目录");
        }
        fs::write(&path, content).expect("写入测试文件");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn find<'a>(hosts: &'a [DiscoveredHost], alias: &str) -> &'a DiscoveredHost {
    hosts
        .iter()
        .find(|host| host.alias == alias)
        .unwrap_or_else(|| panic!("找不到候选 {alias}"))
}

#[test]
fn discovers_key_files_and_known_hosts_without_duplicates() {
    let tmp = TempDir::new("sources");
    let home = tmp.0.clone();
    let ssh_dir = home.join(".ssh");
    let effective = tmp.write("effective_hosts", "10.0.0.7 ssh-ed25519 AAAAKEY7\n");
    let config = tmp.write(
        ".ssh/config",
        &format!(
            "Host web\n  HostName 10.0.0.1\n  User root\n\
             Host gitbox\n  HostName 10.0.0.2\n  User git\n\
             Host 10.0.0.5\n  User root\n\
             Host *\n  UserKnownHostsFile {}\n",
            effective.display()
        ),
    );
    tmp.write(".ssh/10.0.0.1_id_ed25519", PRIVATE_KEY); // 被 web (host+root) 覆盖
    tmp.write(".ssh/10.0.0.2_id_ed25519", PRIVATE_KEY); // 同名但 user 不同 → 保留 root
    tmp.write(".ssh/10.0.0.3_other_id_ed25519", PRIVATE_KEY);
    tmp.write(".ssh/10.0.0.4_id_ed25519", "not a private key\n");
    tmp.write(".ssh/10.0.0.5_id_ed25519", PRIVATE_KEY); // 别名本身是 IP → 覆盖
    tmp.write(".ssh/10.0.0.6_id_ed25519.pub", "ssh-ed25519 AAAA");
    tmp.write(
        "effective_hosts",
        "10.0.0.7 ssh-ed25519 AAAAKEY7\n\
         10.0.0.2 ssh-ed25519 AAAAKEY2\n\
         |1|abc|def ssh-ed25519 AAAA\n\
         [10.0.0.8]:2222 ssh-ed25519 AAAA\n\
         # comment\n",
    );

    let scan = scan_config_at(&config).expect("解析 config");
    let files = effective_known_hosts(&scan, Some(&home));
    assert_eq!(files, vec![effective.clone()]);
    let hosts = assemble(scan, Some(&ssh_dir), &files, &[]);

    // config 别名保持原顺序在前
    assert_eq!(hosts[0].alias, "web");
    assert_eq!(hosts[1].alias, "gitbox");
    assert_eq!(hosts[2].alias, "10.0.0.5");
    assert!(hosts[0].identity_file.is_empty());

    // 自动发现：10.0.0.2 (root) / 10.0.0.3 / 10.0.0.7；1、5 被覆盖，4/6/8 不成立
    let two = find(&hosts, "10.0.0.2");
    assert_eq!(two.destination, "root@10.0.0.2");
    assert_eq!(
        PathBuf::from(&two.identity_file),
        ssh_dir.join("10.0.0.2_id_ed25519")
    );
    let three = find(&hosts, "10.0.0.3");
    assert_eq!(
        PathBuf::from(&three.identity_file),
        ssh_dir.join("10.0.0.3_other_id_ed25519")
    );
    let seven = find(&hosts, "10.0.0.7");
    assert_eq!(seven.destination, "root@10.0.0.7");
    assert!(seven.identity_file.is_empty());
    for missing in ["10.0.0.1", "10.0.0.4", "10.0.0.6", "10.0.0.8"] {
        assert!(
            hosts.iter().all(|host| host.alias != missing),
            "不应出现 {missing}"
        );
    }
    assert_eq!(
        hosts.iter().filter(|host| host.alias == "10.0.0.2").count(),
        1
    );
}

#[test]
fn reuses_key_for_same_host_key_on_another_address() {
    let tmp = TempDir::new("hostkey");
    let home = tmp.0.clone();
    let ssh_dir = home.join(".ssh");
    let effective = tmp.write("effective_hosts", "10.0.0.9 ssh-ed25519 SAMEKEY\n");
    let default_known = tmp.write(".ssh/known_hosts", "10.0.0.3 ssh-ed25519 SAMEKEY\n");
    let config = tmp.write(
        ".ssh/config",
        &format!("Host *\n  UserKnownHostsFile {}\n", effective.display()),
    );
    tmp.write(".ssh/10.0.0.3_id_ed25519", PRIVATE_KEY);

    let scan = scan_config_at(&config).expect("解析 config");
    let files = effective_known_hosts(&scan, Some(&home));
    let hosts = assemble(scan, Some(&ssh_dir), &files, &[default_known]);

    let key = ssh_dir.join("10.0.0.3_id_ed25519");
    assert_eq!(PathBuf::from(&find(&hosts, "10.0.0.3").identity_file), key);
    assert_eq!(PathBuf::from(&find(&hosts, "10.0.0.9").identity_file), key);
}

#[test]
fn falls_back_to_default_known_hosts_when_config_sets_none() {
    let tmp = TempDir::new("default-known");
    let home = tmp.0.clone();
    let config = tmp.write(".ssh/config", "Host web\n  HostName 10.0.0.1\n");
    let scan = scan_config_at(&config).expect("解析 config");
    assert_eq!(
        effective_known_hosts(&scan, Some(&home)),
        vec![home.join(".ssh").join("known_hosts")]
    );
}
