//! 极简 .po 解析：支持 msgid/msgstr/msgid_plural/msgstr[n] 多行条目；
//! msgstr[n] 按序号存入以 \x00 分隔的串，供 trfp 按复数规则选择。
use std::collections::HashMap;

/// 极简 .po 解析：支持 msgid/msgstr/msgid_plural/msgstr[n] 多行条目；
/// msgstr[n] 按序号存入以 \x00 分隔的串，供 trfp 按复数规则选择。
#[allow(unused_assignments)] // flush!() 在文件末尾最后一次调用后，fuzzy/state 重置不再被读取
pub(super) fn parse_po(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut fuzzy = false;
    let mut msgid = String::new();
    let mut msgid_plural = String::new();
    let mut msgstr = String::new();
    let mut plural_forms: Vec<(usize, String)> = Vec::new();
    // state: 0=idle 1=msgid 2=msgid_plural 3=msgstr(含 [n])
    let mut state = 0u8;
    let mut has_plural = false;

    macro_rules! flush {
        () => {{
            let is_fuzzy = fuzzy;
            if !msgid.is_empty() && !is_fuzzy {
                if has_plural {
                    let mut forms: Vec<(usize, String)> = plural_forms.clone();
                    forms.sort_by_key(|(idx, _)| *idx);
                    let values: Vec<String> = forms.into_iter().map(|(_, text)| text).collect();
                    map.insert(format!("{msgid}\x00{msgid_plural}"), values.join("\x00"));
                } else {
                    map.entry(msgid.clone()).or_insert_with(|| msgstr.clone());
                }
            }
            msgid.clear();
            msgid_plural.clear();
            msgstr.clear();
            plural_forms.clear();
            has_plural = false;
            fuzzy = false;
            state = 0;
        }};
    }

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            flush!();
            continue;
        }
        if line.starts_with('#') {
            if line.contains("fuzzy") {
                fuzzy = true;
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("msgid_plural ") {
            msgid_plural = parse_po_string(rest);
            has_plural = true;
            state = 2;
        } else if let Some(rest) = line.strip_prefix("msgid ") {
            if state != 0 {
                flush!();
            }
            msgid = parse_po_string(rest);
            state = 1;
        } else if let Some(rest) = line.strip_prefix("msgstr[") {
            // msgstr[0] "..."：序号决定复数形式下标
            if let Some((idx, _)) = rest.split_once(']') {
                if let Ok(idx) = idx.trim().parse::<usize>() {
                    plural_forms.push((idx, extract_quoted(rest)));
                }
            }
            state = 3;
        } else if line.starts_with("msgstr") {
            msgstr = extract_quoted(line);
            state = 3;
        } else if line.starts_with('"') {
            // 上一字符串的续行
            let content = parse_po_string(line);
            match state {
                1 => msgid.push_str(&content),
                2 => msgid_plural.push_str(&content),
                3 if plural_forms.last().is_some() => {
                    if let Some(last) = plural_forms.last_mut() {
                        last.1.push_str(&content);
                    }
                }
                3 => msgstr.push_str(&content),
                _ => {}
            }
        }
    }
    flush!();
    // 空 msgid 的 header 不应被当作翻译
    map.remove("");
    map
}

fn extract_quoted(line: &str) -> String {
    let start = match line.find('"') {
        Some(i) => i + 1,
        None => return String::new(),
    };
    let body = &line[start..];
    let end = body.rfind('"').unwrap_or(body.len());
    unescape(&body[..end])
}

fn parse_po_string(token: &str) -> String {
    let token = token.trim();
    let start = token.find('"').map(|i| i + 1).unwrap_or(0);
    let end = token.rfind('"').unwrap_or(token.len());
    if start >= end {
        return String::new();
    }
    unescape(&token[start..end])
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}
