//! `ResourceSort` 位打包契约的往返 / 越界回落测试。
//!
//! 编码：低 3 位 = 列下标，第 3 位 = 降序标记（与 `ui/list-area.slint`
//! 的 `SortCodec` 共用同一套约定）。注意 **8 / 9 是合法编码**
//! （列 0 / 列 1 的降序），真正越界的是 3..=7、11+、255 与负数。

use super::ResourceSort;

/// 三个视图的合法列下标都是 0..=2
const FIELDS: [u8; 3] = [0, 1, 2];

#[test]
fn roundtrip_every_column_and_direction() {
    for field in FIELDS {
        for desc in [false, true] {
            let sort = ResourceSort { field, desc };
            assert_eq!(ResourceSort::from_config(sort.to_config()), sort);
            assert_eq!(
                ResourceSort::from_config(i64::from(sort.to_ui())),
                sort,
                "to_ui 与 to_config 必须是同一编码"
            );
        }
    }
}

#[test]
fn packed_layout_is_column_plus_desc_bit() {
    for field in FIELDS {
        assert_eq!(
            ResourceSort { field, desc: false }.to_ui(),
            i32::from(field)
        );
        assert_eq!(
            ResourceSort { field, desc: true }.to_ui(),
            i32::from(field) + 8
        );
    }
}

#[test]
fn eight_and_nine_are_legal_desc_encodings() {
    assert_eq!(
        ResourceSort::from_config(8),
        ResourceSort {
            field: 0,
            desc: true
        }
    );
    assert_eq!(
        ResourceSort::from_config(9),
        ResourceSort {
            field: 1,
            desc: true
        }
    );
    assert_eq!(
        ResourceSort::from_config(10),
        ResourceSort {
            field: 2,
            desc: true
        }
    );
}

#[test]
fn out_of_range_falls_back_to_default() {
    let default = ResourceSort::default();
    // 3..=7：列下标越界；11+ / 255：高位置位；负数：非法
    for v in [3, 4, 5, 6, 7, 11, 12, 255, -1, -8, i64::MIN] {
        assert_eq!(ResourceSort::from_config(v), default, "值 {v} 应回落默认");
    }
}

// —— 镜像 tag 清理策略测试 ——
use super::{parse_tag_version, tag_cleanup_indices};

#[test]
fn parses_v_prefix_semver() {
    assert_eq!(parse_tag_version("v3.0.4.10"), Some(vec![3, 0, 4, 10]));
    assert_eq!(parse_tag_version("V1.2.3"), Some(vec![1, 2, 3]));
    assert_eq!(parse_tag_version("3.0.4"), Some(vec![3, 0, 4]));
}

#[test]
fn parses_date_based() {
    assert_eq!(parse_tag_version("20261210"), Some(vec![20261210]));
    assert_eq!(parse_tag_version("20261210-codefix"), Some(vec![20261210]));
    assert_eq!(parse_tag_version("20261210b"), Some(vec![20261210]));
}

#[test]
fn rejects_non_numeric() {
    assert_eq!(parse_tag_version("latest"), None);
    assert_eq!(parse_tag_version("local"), None);
    assert_eq!(parse_tag_version("ptty"), None);
}

#[test]
fn cleanup_picks_highest_semver() {
    let tags = vec!["v3.0.4.9".into(), "v3.0.4.10".into(), "v3.0.4.8".into()];
    let (keep, rm) = tag_cleanup_indices(&tags);
    assert_eq!(keep.len(), 1);
    assert_eq!(tags[keep[0]], "v3.0.4.10");
    assert_eq!(rm.len(), 2);
}

#[test]
fn cleanup_always_keeps_latest() {
    let tags = vec!["v3.0.4.9".into(), "latest".into(), "v3.0.4.10".into()];
    let (keep, rm) = tag_cleanup_indices(&tags);
    assert_eq!(keep.len(), 2);
    let kept: Vec<&String> = keep.iter().map(|i| &tags[*i]).collect();
    assert!(kept.contains(&&"latest".to_string()));
    assert!(kept.contains(&&"v3.0.4.10".to_string()));
    assert_eq!(rm.len(), 1);
}

#[test]
fn cleanup_noop_for_single_tag() {
    let tags = vec!["single".to_string()];
    let (keep, rm) = tag_cleanup_indices(&tags);
    assert!(keep.is_empty());
    assert!(rm.is_empty());
}

#[test]
fn cleanup_compares_numeric_not_lexicographic() {
    // 字符串 "v3.0.4.9" > "v3.0.4.10"（'9' > '1'），但语义版本 3.0.4.10 > 3.0.4.9
    let tags = vec!["v3.0.4.9".into(), "v3.0.4.10".into()];
    let (keep, _rm) = tag_cleanup_indices(&tags);
    assert_eq!(tags[keep[0]], "v3.0.4.10");
}
