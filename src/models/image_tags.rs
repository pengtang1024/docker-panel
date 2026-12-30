//! 镜像 tag 清理策略：按语义版本挑选保留项、删除其余 tag。

/// 镜像 tag 清理策略：保留哪些 tag、删除哪些。
///
/// 规则：
///   1. "latest" 永远保留（Docker 默认拉这个）
///   2. 其余 tag 中解析语义化版本（`v3.0.4.10` → `[3,0,4,10]` 去前导 `v`/大小写 + 抽数字组）
///   3. 取数值最大的一个 tag 保留
///   4. 删除此两者之外的其它 tag
///
/// 返回 (keep_indices, remove_indices) — 都是原 slices 的下标。
pub fn tag_cleanup_indices(tags: &[String]) -> (Vec<usize>, Vec<usize>) {
    if tags.len() <= 1 {
        return (Vec::new(), Vec::new()); // 单 tag / 空 → 无清理可做
    }
    // Step 1: 分离 latest
    let mut keep: Vec<bool> = vec![false; tags.len()];
    let mut has_latest = false;
    for (i, t) in tags.iter().enumerate() {
        if t.eq_ignore_ascii_case("latest") {
            keep[i] = true;
            has_latest = true;
        }
    }

    // Step 2: 在剩余（非 latest）中找语义版本最高的
    let mut best_i: Option<usize> = None;
    let mut best_ver: Option<Vec<u64>> = None;
    for (i, t) in tags.iter().enumerate() {
        if keep[i] {
            continue;
        }
        if let Some(v) = parse_tag_version(t) {
            match best_ver {
                None => {
                    best_ver = Some(v);
                    best_i = Some(i);
                }
                Some(ref bv) => {
                    if v > *bv {
                        best_ver = Some(v);
                        best_i = Some(i);
                    }
                }
            }
        }
    }
    if let Some(i) = best_i {
        keep[i] = true;
    }

    // Step 3: 收集
    let mut keep_idx = Vec::new();
    let mut remove_idx = Vec::new();
    for (i, k) in keep.iter().enumerate() {
        if *k {
            keep_idx.push(i);
        } else {
            remove_idx.push(i);
        }
    }
    let _ = has_latest;
    (keep_idx, remove_idx)
}

/// 从 tag 字符串提取语义化版本的数字组。
/// `v3.0.4.10` → `Some(vec![3, 0, 4, 10])`
/// `20261210` → `Some(vec![20261210])`
/// `local` → `None`
pub fn parse_tag_version(tag: &str) -> Option<Vec<u64>> {
    // 去掉前导 v（大小写不敏感）
    let t = tag
        .strip_prefix('v')
        .or_else(|| tag.strip_prefix('V'))
        .unwrap_or(tag);
    let mut out = Vec::new();
    for part in t.split(|c: char| !c.is_ascii_digit()) {
        if !part.is_empty() {
            if let Ok(n) = part.parse::<u64>() {
                out.push(n);
            } else {
                return None; // 超大数字（u64 溢出）→ 放弃
            }
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}
