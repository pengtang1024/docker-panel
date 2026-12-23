//! `ssh_config` 解析的行为测试。
//!
//! 每个用例在 `std::env::temp_dir()` 下建唯一目录，`TempDir` 的 Drop 负责清理。

use std::fs;
use std::path::{Path, PathBuf};

use super::discover_aliases_at;
use crate::hosts::ssh_config_path;

/// 唯一临时目录：进程 id + 时间戳 + 用例标签，Drop 时整体删除。
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "docker-panel-ssh-config-{tag}-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("创建临时目录");
        Self(dir)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn write(&self, name: &str, content: &str) -> PathBuf {
        let path = self.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("创建配置目录");
        }
        fs::write(&path, content).expect("写入测试配置");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn parse(path: &Path) -> Vec<String> {
    discover_aliases_at(path).expect("解析应成功")
}

#[test]
fn collects_plain_hosts() {
    let tmp = TempDir::new("plain");
    let file = tmp.write("config", "Host web\n  HostName 10.0.0.1\nHost db\n");
    assert_eq!(parse(&file), vec!["web", "db"]);
}

#[test]
fn collects_every_pattern_on_one_host_line() {
    let tmp = TempDir::new("multi");
    let file = tmp.write("config", "Host a b c\nHost one\nHost two three\n");
    assert_eq!(parse(&file), vec!["a", "b", "c", "one", "two", "three"]);
}

#[test]
fn skips_wildcards_and_negations() {
    let tmp = TempDir::new("wildcards");
    let file = tmp.write(
        "config",
        "Host *\nHost dev-* !dev-bad\nHost good !bad-?\nHost web?\n",
    );
    assert_eq!(parse(&file), vec!["good"]);
}

#[test]
fn keywords_are_case_insensitive_and_match_is_ignored() {
    let tmp = TempDir::new("keywords");
    let file = tmp.write("config", "hOsT Web\nMATCH host web\nHOST db\n");
    assert_eq!(parse(&file), vec!["Web", "db"]);
}

#[test]
fn include_supports_glob_nesting_and_order() {
    let tmp = TempDir::new("include");
    tmp.write(
        "conf.d/10-alpha.conf",
        "Host alpha\nInclude extra/nested.conf\n",
    );
    tmp.write("conf.d/20-beta.conf", "Host beta\n");
    tmp.write("conf.d/extra/nested.conf", "Host nested\n");
    let main = tmp.write("config", "Host main\nInclude conf.d/*.conf\n");
    assert_eq!(parse(&main), vec!["main", "alpha", "nested", "beta"]);
}

#[test]
fn include_accepts_absolute_paths() {
    let tmp = TempDir::new("absolute");
    let extra = tmp.write("extra.conf", "Host extra\n");
    let main = tmp.write("config", &format!("Include {}\n", extra.display()));
    assert_eq!(parse(&main), vec!["extra"]);
}

#[test]
fn include_cycle_terminates() {
    let tmp = TempDir::new("cycle");
    tmp.write("a.conf", "Host a\nInclude b.conf\n");
    tmp.write("b.conf", "Host b\nInclude a.conf\nInclude b.conf\n");
    let main = tmp.write("config", "Include a.conf\nHost main\n");
    assert_eq!(parse(&main), vec!["a", "b", "main"]);
}

#[test]
fn missing_include_is_skipped() {
    let tmp = TempDir::new("missing-include");
    let main = tmp.write(
        "config",
        "Include no-such-file\nInclude no-such-dir/*.conf\nHost ok\n",
    );
    assert_eq!(parse(&main), vec!["ok"]);
}

#[test]
fn missing_main_file_is_empty_not_error() {
    let tmp = TempDir::new("missing-main");
    let aliases = discover_aliases_at(&tmp.join("nope")).expect("缺失文件应返回空");
    assert!(aliases.is_empty());
}

#[test]
fn comments_and_quotes() {
    let tmp = TempDir::new("quotes");
    let file = tmp.write(
        "config",
        "# Host ignored\n\
         Host web # trailing comment\n\
         Host \"with # hash\"\n\
         Host 'single quoted'\n\
         Host \"escaped \\\"quote\\\"\"\n",
    );
    assert_eq!(
        parse(&file),
        vec!["web", "with # hash", "single quoted", "escaped \"quote\""]
    );
}

#[test]
fn aliases_dedupe_case_insensitively_keep_first_spelling() {
    let tmp = TempDir::new("dedupe");
    let file = tmp.write("config", "Host Web\nHost web\nHost WEB\nHost other\n");
    assert_eq!(parse(&file), vec!["Web", "other"]);
}

#[test]
fn default_config_path_points_at_ssh_config() {
    if let Some(path) = ssh_config_path() {
        assert!(path.ends_with(".ssh/config"), "unexpected path: {path:?}");
    }
}
