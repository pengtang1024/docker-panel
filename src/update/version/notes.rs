/// 从 `checksums.txt`（sha256sum 格式）里找目标文件的 SHA-256。
///
/// 兼容 `hash  name` 与 `hash *name`（binary 模式），大小写不敏感。
pub fn checksum_for(checksums: &str, asset_name: &str) -> Option<String> {
    for line in checksums.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut it = line.split_whitespace();
        let hash = it.next()?;
        let name = it.next()?;
        let name = name.trim_start_matches('*');
        if name != asset_name {
            continue;
        }
        if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
        return None;
    }
    None
}

/// 更新说明截断：按字符边界，避免把一个 UTF-8 字符劈成两半。
/// 给长连续 token（URL 等）每 `max_run` 个字符插入一个零宽空格。
///
/// UI 的说明文案是纯文本 `wrap: word-wrap` 渲染：只会在空白处断行，
/// `Full Changelog: https://.../compare/0.5.0...0.6.1` 这类无空白长串会把整行撑出
/// 容器宽度，视觉上就是「排版乱」。零宽空格对阅读无感，但给换行器提供了断点。
pub(super) fn soften_long_tokens(s: &str, max_run: usize) -> String {
    if s.chars().count() <= max_run {
        return s.to_string();
    }
    let zwsp = '\u{200B}';
    let mut out = String::with_capacity(s.len() + s.len() / max_run * 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && i % max_run == 0 && !ch.is_whitespace() {
            out.push(zwsp);
        }
        out.push(ch);
    }
    out
}

pub fn truncate_notes(notes: &str, max_chars: usize) -> String {
    let normalized = notes.replace("\r\n", "\n").replace('\r', "\n");
    let trimmed = normalized.trim();
    let softened = soften_long_tokens(trimmed, 32);
    if softened.chars().count() <= max_chars {
        return softened;
    }
    let mut out: String = softened.chars().take(max_chars).collect();
    out.push('…');
    out
}
