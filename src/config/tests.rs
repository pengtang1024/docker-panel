use super::*;

/// 字段级回落：缺字段 / 非法类型 / 越界值都回落到默认值，合法字段原样保留。
#[test]
fn load_falls_back_per_field() {
    let json = r#"{
            "theme": 9,
            "view": "dark",
            "filter": "bogus",
            "sort_field": 99,
            "sort_desc": false,
            "sort_images": 11,
            "last_update_check": -5,
            "search": "nginx",
            "compose_collapsed": ["project:web", 42]
        }"#;
    let v: serde_json::Value = serde_json::from_str(json).unwrap();
    let cfg = AppConfig::from_value(&v);
    let d = AppConfig::default();

    assert_eq!(cfg.theme, d.theme, "theme 越界 9 应回落 0");
    assert_eq!(cfg.view, d.view, "view 类型错应回落 0");
    assert_eq!(cfg.filter, d.filter, "filter 非法值应回落 all");
    assert_eq!(cfg.sort_field, d.sort_field, "sort_field 越界应回落");
    assert!(!cfg.sort_desc, "合法 bool 原样保留");
    assert_eq!(cfg.sort_images, d.sort_images, "sort_images 越界 11 应回落");
    assert_eq!(cfg.last_update_check, d.last_update_check, "负数应回落");
    assert_eq!(cfg.search, "nginx", "合法字符串原样保留");
    assert_eq!(
        cfg.compose_collapsed,
        vec!["project:web".to_string()],
        "非字符串数组项应被过滤"
    );
    // 完全缺字段 → 与默认一致
    let empty = AppConfig::from_value(&serde_json::json!({}));
    assert_eq!(empty.theme, d.theme);
    assert_eq!(empty.filter, d.filter);
    assert!(empty.compose_collapsed.is_empty());
}

/// 损坏 JSON → load 返回默认配置（不返回 None、不 panic）。
#[test]
fn load_from_broken_json_returns_default() {
    let dir = std::env::temp_dir().join(format!(
        "docker-panel-config-broken-{}-{}",
        std::process::id(),
        "load_falls_back"
    ));
    let path = dir.join("config.json");
    let _ = fs::create_dir_all(&dir);
    fs::write(&path, "{ this is not json").unwrap();
    let cfg = AppConfig::load_from(path.clone()).expect("损坏文件应回落默认而不是 None");
    let d = AppConfig::default();
    assert_eq!(cfg.theme, d.theme);
    assert_eq!(cfg.filter, d.filter);
    assert!(cfg.compose_collapsed.is_empty());
    let _ = fs::remove_file(&path);
    let _ = fs::remove_dir(&dir);
}

/// 文件不存在 → None（首次启动，调用方使用内置默认）。
#[test]
fn load_from_missing_file_returns_none() {
    let path = std::env::temp_dir().join(format!(
        "docker-panel-config-missing-{}-{}",
        std::process::id(),
        "none"
    ));
    let _ = fs::remove_file(&path);
    assert!(AppConfig::load_from(path).is_none());
}

/// save → load 往返逐字段一致（含转义字符与数组）。
#[test]
fn save_load_round_trip_preserves_all_fields() {
    let dir = std::env::temp_dir().join(format!(
        "docker-panel-config-roundtrip-{}",
        std::process::id()
    ));
    let path = dir.join("config.json");
    let cfg = AppConfig {
        theme: 2,
        language: "zh_CN".into(),
        view: 3,
        filter: "running".into(),
        sort_field: 4,
        sort_desc: false,
        search: "a\"b\\c\nd".into(),
        log_follow: false,
        compose_collapsed: vec!["project:web".into(), "svc:web/api".into()],
        sort_images: 9,
        sort_networks: 8,
        sort_volumes: 7,
        check_updates: false,
        auto_install: false,
        auto_restart: false,
        last_update_check: 1_700_000_000,
    };
    cfg.save_to(&path);
    let back = AppConfig::load_from(path.clone()).expect("保存后应可加载");

    // AppConfig 派生 PartialEq：一次断言覆盖全部 15 个字段
    assert_eq!(back, cfg);

    let _ = fs::remove_file(&path);
    let _ = fs::remove_dir(&dir);
}

#[test]
fn language_field_validates_and_falls_back() {
    let valid = serde_json::json!({ "language": "zh_CN" });
    assert_eq!(AppConfig::from_value(&valid).language, "zh_CN");
    let auto = serde_json::json!({ "language": "auto" });
    assert_eq!(AppConfig::from_value(&auto).language, "auto");
    let bad = serde_json::json!({ "language": "xx_YY" });
    assert_eq!(AppConfig::from_value(&bad).language, "auto");
    let missing = serde_json::json!({});
    assert_eq!(AppConfig::from_value(&missing).language, "auto");
}
