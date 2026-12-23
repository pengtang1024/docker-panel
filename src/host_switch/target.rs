//! SSH 目标串归一化：把用户粘贴的 `ssh user@host -p 2222`、
//! `user@host:2222`、`ssh://user@host:2222` 拆成目标 / 端口 / 私钥。
//!
//! 纯字符串处理，不执行命令、不碰文件；解析失败一律退化为「原样目标」，
//! 真正的合法性仍由 [`crate::hosts::SshConfig`] 的校验兜底。

/// 解析结果。`destination` 一定去掉 `ssh` 前缀与 `ssh://` 协议头。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedTarget {
    pub destination: String,
    /// 目标串里显式给出的端口（`-p` / `:2222` / `ssh://...:2222`）。
    pub port: Option<u16>,
    /// `-i` 指定的私钥路径。
    pub identity: Option<String>,
}

/// ssh 的参数里不带值的布尔开关：遇到时只跳过自身。
const SSH_FLAGS: &[&str] = &[
    "-4", "-6", "-A", "-a", "-C", "-f", "-G", "-g", "-K", "-k", "-M", "-N", "-n", "-q", "-s", "-T",
    "-t", "-V", "-v", "-X", "-x", "-Y", "-y",
];

/// 解析一条 SSH 目标（也可以是完整 ssh 命令）。
pub fn parse_ssh_target(input: &str) -> ParsedTarget {
    let mut out = ParsedTarget::default();
    let mut user_opt: Option<String> = None;
    let mut tokens = split_args(input.trim()).into_iter().peekable();
    if tokens.peek().is_some_and(|t| t.eq_ignore_ascii_case("ssh")) {
        tokens.next();
    }
    let tokens: Vec<String> = tokens.collect();
    let mut i = 0;
    while i < tokens.len() {
        let token = &tokens[i];
        if let Some(rest) = token.strip_prefix("-p") {
            if rest.is_empty() {
                if let Some(v) = tokens.get(i + 1) {
                    out.port = v.parse().ok().filter(|p| *p > 0);
                    i += 2;
                    continue;
                }
            } else {
                out.port = rest.parse().ok().filter(|p| *p > 0);
            }
            i += 1;
            continue;
        }
        if let Some(rest) = token.strip_prefix("-i") {
            if rest.is_empty() {
                if let Some(v) = tokens.get(i + 1) {
                    out.identity = Some(v.clone());
                    i += 2;
                    continue;
                }
            } else {
                out.identity = Some(rest.to_string());
            }
            i += 1;
            continue;
        }
        if let Some(rest) = token.strip_prefix("-l") {
            if rest.is_empty() {
                if let Some(v) = tokens.get(i + 1) {
                    user_opt = Some(v.clone());
                    i += 2;
                    continue;
                }
            } else {
                user_opt = Some(rest.to_string());
            }
            i += 1;
            continue;
        }
        if token == "-o" || token == "-J" || token == "-F" || token == "-O" || token == "-W" {
            i += 2; // 带一个参数，整体跳过
            continue;
        }
        if token.starts_with('-') && SSH_FLAGS.contains(&token.as_str()) {
            i += 1;
            continue;
        }
        if token.starts_with('-') {
            i += 1; // 未知开关：只跳过自己，避免吞掉真正的目标
            continue;
        }
        // 第一个非开关参数就是目标；后面的可能是远端命令，忽略。
        let (mut destination, port) = split_destination(token);
        if out.port.is_none() {
            out.port = port;
        }
        if let Some(user) = user_opt.take() {
            if !destination.contains('@') {
                destination = format!("{user}@{destination}");
            }
        }
        out.destination = destination;
        break;
    }
    out
}

/// 去掉协议头 / 路径，并拆出 `:port`（兼容 `[::1]:22` 这类 IPv6 写法）。
fn split_destination(dest: &str) -> (String, Option<u16>) {
    let d = dest
        .strip_prefix("ssh://")
        .or_else(|| dest.strip_prefix("SSH://"))
        .unwrap_or(dest);
    let d = d.split('/').next().unwrap_or(d);
    // [IPv6]:port 或 user@[IPv6]:port：端口只看 ']' 之后
    if let Some(end) = d.find(']') {
        if let Some(port) = d[end + 1..]
            .strip_prefix(':')
            .and_then(|p| p.parse::<u16>().ok())
            .filter(|p| *p > 0)
        {
            return (d[..=end].to_string(), Some(port));
        }
        return (d.to_string(), None);
    }
    // 只有一个冒号且后缀是合法端口时才拆，避免误伤未加括号的 IPv6
    if d.matches(':').count() == 1 {
        if let Some((host, raw)) = d.rsplit_once(':') {
            if let Ok(port) = raw.parse::<u16>() {
                if port > 0 {
                    return (host.to_string(), Some(port));
                }
            }
        }
    }
    (d.to_string(), None)
}

/// 按 shell 习惯切分，支持单 / 双引号与反斜杠转义。
fn split_args(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in input.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && quote != Some('\'') {
            escaped = true;
            continue;
        }
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => cur.push(ch),
            None if ch == '\'' || ch == '"' => quote = Some(ch),
            None if ch.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_alias_stays() {
        let p = parse_ssh_target("prod-web");
        assert_eq!(p.destination, "prod-web");
        assert_eq!(p.port, None);
    }

    #[test]
    fn pasted_ssh_command_with_port_and_key() {
        let p = parse_ssh_target("ssh -i ~/.ssh/id_ed25519 -p 2222 deploy@10.0.0.5");
        assert_eq!(p.destination, "deploy@10.0.0.5");
        assert_eq!(p.port, Some(2222));
        assert_eq!(p.identity.as_deref(), Some("~/.ssh/id_ed25519"));
    }

    #[test]
    fn inline_port_and_scheme() {
        let p = parse_ssh_target("ssh://root@db-1:2200");
        assert_eq!(p.destination, "root@db-1");
        assert_eq!(p.port, Some(2200));
        let p = parse_ssh_target("root@db-1:2200");
        assert_eq!(p.destination, "root@db-1");
        assert_eq!(p.port, Some(2200));
    }

    #[test]
    fn user_from_dash_l() {
        let p = parse_ssh_target("ssh -l deploy 10.0.0.5");
        assert_eq!(p.destination, "deploy@10.0.0.5");
    }

    #[test]
    fn ipv6_brackets_keep_host() {
        let p = parse_ssh_target("ssh://root@[::1]:2200");
        assert_eq!(p.destination, "root@[::1]");
        assert_eq!(p.port, Some(2200));
        let p = parse_ssh_target("root@[::1]");
        assert_eq!(p.destination, "root@[::1]");
        assert_eq!(p.port, None);
    }

    #[test]
    fn quoted_key_path() {
        let p = parse_ssh_target("ssh -i \"~/.ssh/my key\" host");
        assert_eq!(p.destination, "host");
        assert_eq!(p.identity.as_deref(), Some("~/.ssh/my key"));
    }

    #[test]
    fn empty_input() {
        assert_eq!(parse_ssh_target("   "), ParsedTarget::default());
    }
}
