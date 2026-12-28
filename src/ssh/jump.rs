//! ProxyJump 跳板机解析与逐跳主机密钥确认。

use std::collections::HashSet;
use std::path::Path;

use crate::hosts::resolve_ssh_with_config_port;
use crate::i18n::t;

use super::known_hosts;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Hop {
    alias: String,
    port: Option<u16>,
}

/// 先确认所有跳板机（含嵌套 ProxyJump）的主机密钥，再确认目标主机。
pub(super) fn ensure_trusted(
    config_file: &Path,
    target: &str,
    allow_ui: bool,
) -> Result<(), String> {
    let info = known_hosts::target_info(config_file, target)?;
    let mut seen = HashSet::new();
    ensure_info(config_file, &info, allow_ui, &mut seen, 0)
}

fn ensure_info(
    config_file: &Path,
    info: &known_hosts::HostKeyTarget,
    allow_ui: bool,
    seen: &mut HashSet<String>,
    depth: usize,
) -> Result<(), String> {
    if depth > 8 {
        return Err(t("Too many ProxyJump hops"));
    }
    for hop in parse_hops(&info.proxy_jump) {
        let key = format!("{}:{}", hop.alias, hop.port.unwrap_or_default());
        if !seen.insert(key) {
            continue;
        }
        let resolved = resolve_ssh_with_config_port(&hop.alias, Some(config_file), hop.port)?;
        let hop_info = known_hosts::target_from_resolved(&resolved, &hop.alias);
        ensure_info(config_file, &hop_info, allow_ui, seen, depth + 1)?;
        known_hosts::ensure_target_info(&hop_info, allow_ui)?;
    }
    known_hosts::ensure_target_info(info, allow_ui)
}

fn parse_hops(value: &str) -> Vec<Hop> {
    value.split(',').filter_map(parse_hop).collect()
}

fn parse_hop(spec: &str) -> Option<Hop> {
    let spec = spec.trim();
    if spec.is_empty() || spec.eq_ignore_ascii_case("none") {
        return None;
    }
    let spec = spec.strip_prefix("ssh://").unwrap_or(spec);
    let spec = spec.trim_end_matches('/');
    let spec = strip_brackets(spec);
    let mut alias = spec;
    let mut port = None;
    if let Some((host, maybe_port)) = spec.rsplit_once(':') {
        if let Ok(parsed) = maybe_port.parse::<u16>() {
            alias = host;
            port = Some(parsed);
        }
    }
    let alias = strip_brackets(alias.trim());
    if alias.is_empty() {
        return None;
    }
    Some(Hop {
        alias: alias.to_string(),
        port,
    })
}

/// `ssh -G` 会把 ProxyJump 主机或 IPv6 字面量包在方括号里。
fn strip_brackets(value: &str) -> &str {
    value
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proxy_jump_forms() {
        assert_eq!(parse_hops("none"), vec![]);
        assert_eq!(
            parse_hops("bastion"),
            vec![Hop {
                alias: "bastion".into(),
                port: None
            }]
        );
        assert_eq!(
            parse_hops("alice@jump.example:2222"),
            vec![Hop {
                alias: "alice@jump.example".into(),
                port: Some(2222)
            }]
        );
        assert_eq!(
            parse_hops("ssh://alice@jump.example:2222/,b2"),
            vec![
                Hop {
                    alias: "alice@jump.example".into(),
                    port: Some(2222)
                },
                Hop {
                    alias: "b2".into(),
                    port: None
                }
            ]
        );
        assert_eq!(
            parse_hops("[127.0.0.1]"),
            vec![Hop {
                alias: "127.0.0.1".into(),
                port: None
            }]
        );
        assert_eq!(
            parse_hops("[alice@jump.example:2222]"),
            vec![Hop {
                alias: "alice@jump.example".into(),
                port: Some(2222)
            }]
        );
    }
}
