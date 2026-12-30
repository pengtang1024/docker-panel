/// 把 `v0.6.0` / `0.6.0` 归一化成 `0.6.0`；非法版本返回 None。
pub fn normalize_tag(tag: &str) -> Option<String> {
    let t = tag.trim();
    let t = t.strip_prefix('v').unwrap_or(t);
    let (major, minor, patch) = parse_version(t)?;
    Some(format!("{major}.{minor}.{patch}"))
}

/// 严格解析 `major.minor.patch`（每段 u64，禁止预发布后缀）。
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim();
    let mut parts = s.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// 严格大于才返回 true。两个版本都必须是合法语义版本；
/// 解析失败一律返回 false（宁可漏提示，也不进入循环提示）。
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}
