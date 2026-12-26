//! 只读解析 `~/.ssh/config`，枚举「具体的 Host 别名」，并收集用于自动发现去重的
//! `HostName`/`User` 端点与 `UserKnownHostsFile` 路径。
//!
//! 供「添加主机」弹窗做一键选择：只收可以直接 `ssh <alias>` 的具体主机名，
//! 通配 / 否定模式（`*`、`?`、`!`）不是具体主机，一律跳过。
//!
//! 相对路径基准：OpenSSH 对用户配置按 `~/.ssh` 解析 Include 的相对路径，
//! 而默认主文件恰好位于 `~/.ssh`，所以这里统一以「当前被解析文件所在目录」
//! 为基准——默认场景与 ssh 行为一致，`discover_aliases_at` 对任意路径也自洽。
//!
//! std only：不新增依赖，也不修改或创建任何文件。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::connect::expand_tilde;

/// Include 的最大嵌套深度（循环另有已访问集合兜底，这里是纵深上限）。
const MAX_INCLUDE_DEPTH: usize = 8;

/// 默认配置文件路径：`$HOME/.ssh/config`。
pub fn config_path() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join(".ssh").join("config"))
}

/// 从指定文件发现别名（测试用；Include 相对路径仍按该文件所在目录解析）。
#[cfg(test)]
pub fn discover_aliases_at(path: &Path) -> Result<Vec<String>, String> {
    Ok(scan_config_at(path)?.aliases)
}

/// 一次配置扫描的结果：具体别名、可由别名覆盖的 `(host, user)` 端点，以及
/// `UserKnownHostsFile` 里出现过的原始路径。
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ConfigScan {
    pub aliases: Vec<String>,
    /// 小写 `(host, user)`；`host` 取 HostName，未写 HostName 时用别名本身。
    pub endpoints: Vec<(String, String)>,
    pub known_hosts_files: Vec<String>,
}

/// 从默认配置扫描；文件不存在返回空结果。
pub(crate) fn scan_config() -> Result<ConfigScan, String> {
    match config_path() {
        Some(path) => scan_config_at(&path),
        None => Ok(ConfigScan::default()),
    }
}

/// 从指定配置扫描（测试与自动发现入口）。
pub(crate) fn scan_config_at(path: &Path) -> Result<ConfigScan, String> {
    let mut scan = Scan::default();
    scan.file(path, 0, true)?;
    Ok(scan.finish())
}

/// 一个具体 Host 块里与自动发现去重相关的字段（首值生效）。
#[derive(Default)]
struct HostBlock {
    aliases: Vec<String>,
    hostname: Option<String>,
    user: Option<String>,
}

/// 一次扫描的累积状态：别名（保序去重）与已访问文件（防 Include 循环）。
#[derive(Default)]
struct Scan {
    aliases: Vec<String>,
    seen: HashSet<String>,
    visited: HashSet<PathBuf>,
    blocks: Vec<HostBlock>,
    current: Option<usize>,
    known_hosts_files: Vec<String>,
}

impl Scan {
    /// `required` = 主文件：除「文件不存在」外读失败返回 Err；
    /// Include 进来的文件读失败一律静默跳过（与 ssh 行为一致）。
    fn file(&mut self, path: &Path, depth: usize, required: bool) -> Result<(), String> {
        if depth > MAX_INCLUDE_DEPTH {
            return Ok(());
        }
        // 规范路径做循环判定（软链也能收敛）；文件不存在时保留原路径。
        let key = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if !self.visited.insert(key) {
            return Ok(());
        }
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if !required || err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(err) => {
                return Err(format!("无法读取 SSH 配置 {}: {err}", path.display()));
            }
        };
        let base = path.parent().unwrap_or(Path::new("."));
        for line in text.lines() {
            let mut tokens = tokenize(line);
            if tokens.is_empty() {
                continue;
            }
            let keyword = tokens.remove(0).to_ascii_lowercase();
            match keyword.as_str() {
                // Host 后可跟多个模式，逐个处理；只收具体别名。
                "host" => {
                    let mut names = Vec::new();
                    for pattern in tokens {
                        if is_concrete(&pattern) {
                            self.alias(&pattern);
                            names.push(pattern);
                        }
                    }
                    if names.is_empty() {
                        self.current = None;
                    } else {
                        self.blocks.push(HostBlock {
                            aliases: names,
                            hostname: None,
                            user: None,
                        });
                        self.current = Some(self.blocks.len() - 1);
                    }
                }
                "hostname" => {
                    if let Some(index) = self.current {
                        if let Some(block) = self.blocks.get_mut(index) {
                            if block.hostname.is_none() {
                                block.hostname = tokens.first().cloned();
                            }
                        }
                    }
                }
                "user" => {
                    if let Some(index) = self.current {
                        if let Some(block) = self.blocks.get_mut(index) {
                            if block.user.is_none() {
                                block.user = tokens.first().cloned();
                            }
                        }
                    }
                }
                "userknownhostsfile" => self.known_hosts_files.extend(tokens),
                "match" => self.current = None,
                // Include 可带多个路径；缺失的文件静默跳过。
                "include" => {
                    let current = self.current;
                    for raw in tokens {
                        for included in expand_include(&raw, base) {
                            self.file(&included, depth + 1, false)?;
                        }
                    }
                    self.current = current;
                }
                // Match / 其它关键字不产生别名。
                _ => {}
            }
        }
        Ok(())
    }

    /// 汇总别名、去重端点与 UserKnownHostsFile。
    fn finish(self) -> ConfigScan {
        let mut endpoints = Vec::new();
        for block in &self.blocks {
            let Some(user) = block.user.as_deref() else {
                continue;
            };
            for alias in &block.aliases {
                let host = block.hostname.as_deref().unwrap_or(alias);
                endpoints.push((host.to_ascii_lowercase(), user.to_ascii_lowercase()));
            }
        }
        endpoints.sort();
        endpoints.dedup();
        ConfigScan {
            aliases: self.aliases,
            endpoints,
            known_hosts_files: self.known_hosts_files,
        }
    }

    /// 大小写不敏感去重，保留第一次出现的原始拼写。
    fn alias(&mut self, name: &str) {
        if self.seen.insert(name.to_ascii_lowercase()) {
            self.aliases.push(name.to_string());
        }
    }
}

/// 具体别名：不含通配（`*` / `?`），也不是否定（`!`）模式。
fn is_concrete(pattern: &str) -> bool {
    !pattern.is_empty() && !pattern.chars().any(|c| matches!(c, '*' | '?' | '!'))
}

/// 按空白切分一行：处理单/双引号，丢弃引号外的 `#` 注释。
fn tokenize(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else if q == '"' && c == '\\' {
                // 双引号内只认 \" 与 \\，其它反斜杠原样保留。
                match chars.next() {
                    Some(next @ ('"' | '\\')) => current.push(next),
                    Some(next) => {
                        current.push('\\');
                        current.push(next);
                    }
                    None => current.push('\\'),
                }
            } else {
                current.push(c);
            }
            continue;
        }
        match c {
            '#' => break,
            '\'' | '"' => {
                quote = Some(c);
                started = true;
            }
            c if c.is_whitespace() => {
                if started {
                    tokens.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            c => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        tokens.push(current);
    }
    tokens
}

/// 展开 Include 的一个参数：`~`、相对路径（按 `base`）、文件名里的 `*` / `?`。
fn expand_include(raw: &str, base: &Path) -> Vec<PathBuf> {
    let path = PathBuf::from(expand_tilde(raw));
    let path = if path.is_absolute() {
        path
    } else {
        base.join(path)
    };
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return vec![path];
    };
    if !name.contains('*') && !name.contains('?') {
        return vec![path];
    }
    // 只对文件名做通配：目录部分照原样列举。
    let dir = path.parent().unwrap_or(base);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut matches: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|entry| entry.is_file())
        .filter(|entry| {
            entry
                .file_name()
                .is_some_and(|file| glob_match(&name, &file.to_string_lossy()))
        })
        .collect();
    matches.sort();
    matches
}

/// 极简通配：`*` 任意长度、`?` 单个字符；只用于文件名，不跨目录。
fn glob_match(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    let (mut p, mut n) = (0, 0);
    let mut star: Option<usize> = None;
    let mut star_n = 0;
    while n < name.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == name[n]) {
            p += 1;
            n += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            star_n = n;
            p += 1;
        } else if let Some(star_p) = star {
            p = star_p + 1;
            star_n += 1;
            n = star_n;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

#[cfg(test)]
#[path = "ssh_config_tests.rs"]
mod tests;
