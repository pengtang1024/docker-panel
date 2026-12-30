use super::notes::soften_long_tokens;
use super::*;
use crate::update::{InstallEnv, InstallKind, UnsupportedReason, UpdateAsset};

fn asset(name: &str) -> UpdateAsset {
    UpdateAsset {
        name: name.into(),
        url: format!("https://example.invalid/{name}"),
        size: 1,
    }
}

fn env() -> InstallEnv {
    InstallEnv {
        debug_build: false,
        os: "linux",
        arch: "amd64",
        dpkg_managed: true,
        pkexec_available: true,
        exe_dir_writable: false,
        runtime_dir_writable: false,
    }
}

#[test]
fn version_normalization_and_compare() {
    assert_eq!(normalize_tag("v0.6.0").as_deref(), Some("0.6.0"));
    assert_eq!(normalize_tag("0.6.0").as_deref(), Some("0.6.0"));
    assert_eq!(normalize_tag("v1.2"), None);
    assert!(is_newer("0.6.0", "0.5.0"));
    assert!(!is_newer("0.5.0", "0.5.0"));
    assert!(!is_newer("0.4.9", "0.5.0"));
    assert!(!is_newer("garbage", "0.5.0"));
}

#[test]
fn selects_arch_specific_deb() {
    let assets = vec![
        asset("docker-panel_0.6.0_arm64.deb"),
        asset("docker-panel_0.6.0_amd64.deb"),
        asset("checksums.txt"),
    ];
    let picked = select_asset(&assets, InstallKind::Deb, "amd64").unwrap();
    assert_eq!(picked.name, "docker-panel_0.6.0_amd64.deb");
    assert!(select_asset(&assets, InstallKind::Deb, "riscv64").is_none());
}

#[test]
fn selects_raw_binary_only_by_exact_name() {
    let assets = vec![asset("docker-panel"), asset("docker-panel_0.6.0_amd64.deb")];
    assert_eq!(
        select_asset(&assets, InstallKind::Binary, "amd64")
            .unwrap()
            .name,
        "docker-panel"
    );
}

#[test]
fn parses_sha256_lines() {
    let a = "a".repeat(64);
    let b = "B".repeat(64);
    let text = format!("{a}  docker-panel_0.6.0_amd64.deb\r\n{b} *docker-panel\r\nshort bad\n");
    assert_eq!(
        checksum_for(&text, "docker-panel_0.6.0_amd64.deb").as_deref(),
        Some(a.as_str())
    );
    assert_eq!(
        checksum_for(&text, "docker-panel").as_deref(),
        Some(b.to_ascii_lowercase().as_str())
    );
    assert_eq!(checksum_for(&text, "missing"), None);
    assert_eq!(checksum_for("zz", "x"), None);
}

#[test]
fn truncates_notes_on_char_boundary() {
    assert_eq!(truncate_notes("hello\r\nworld", 100), "hello\nworld");
    assert_eq!(truncate_notes("abcdef", 3), "abc…");
    assert_eq!(truncate_notes("中文说明", 2), "中文…");
}

#[test]
fn long_tokens_get_zero_width_breaks() {
    let out = truncate_notes(
        "Full Changelog: https://github.com/pengtang1024/docker-panel/compare/0.5.0...0.6.1",
        10_000,
    );
    // 无空白长串被切开：不再存在超过 32 字符的连续非空白 token
    for token in out.split_whitespace() {
        let run: usize = token
            .split('\u{200B}')
            .map(|p| p.chars().count())
            .max()
            .unwrap_or(0);
        assert!(run <= 32, "token run too long: {token}");
    }
    // 正常短词不受影响
    assert_eq!(soften_long_tokens("hello world", 32), "hello world");
}

#[test]
fn plan_prefers_deb_when_dpkg_managed() {
    let assets = vec![
        asset("docker-panel_0.6.0_amd64.deb"),
        asset("checksums.txt"),
    ];
    let p = plan_install(&assets, &env());
    assert_eq!(p.kind, InstallKind::Deb);
    assert_eq!(p.asset.unwrap().name, "docker-panel_0.6.0_amd64.deb");
}

/// 目录可写时哪怕系统里也有 dpkg 包，也要走静默自替换：
/// 这是「装好之后升级不再弹框」的唯一路径。
#[test]
fn plan_prefers_silent_binary_when_dir_writable() {
    let assets = vec![
        asset("docker-panel_0.6.0_amd64.deb"),
        asset("docker-panel"),
        asset("checksums.txt"),
    ];
    let mut e = env();
    e.dpkg_managed = true;
    e.exe_dir_writable = true;
    let p = plan_install(&assets, &e);
    assert_eq!(p.kind, InstallKind::Binary);
    assert_eq!(p.asset.unwrap().name, "docker-panel");
}

#[test]
fn plan_rejects_unsupported_environments() {
    let assets = vec![asset("docker-panel_0.6.0_amd64.deb")];

    let mut e = env();
    e.debug_build = true;
    assert_eq!(
        plan_install(&assets, &e).reason,
        Some(UnsupportedReason::DevBuild)
    );

    let mut e = env();
    e.os = "macos";
    assert_eq!(
        plan_install(&assets, &e).reason,
        Some(UnsupportedReason::Platform)
    );

    let mut e = env();
    e.pkexec_available = false;
    assert_eq!(
        plan_install(&assets, &e).reason,
        Some(UnsupportedReason::NoPkexec)
    );

    let mut e = env();
    e.arch = "riscv64";
    assert_eq!(
        plan_install(&assets, &e).reason,
        Some(UnsupportedReason::NoDeb)
    );

    let mut e = env();
    e.dpkg_managed = false;
    e.exe_dir_writable = false;
    assert_eq!(
        plan_install(&assets, &e).reason,
        Some(UnsupportedReason::NotWritable)
    );

    let mut e = env();
    e.dpkg_managed = false;
    e.exe_dir_writable = true;
    assert_eq!(
        plan_install(&assets, &e).reason,
        Some(UnsupportedReason::NoBinary)
    );

    let no_sum = vec![asset("docker-panel_0.6.0_amd64.deb")];
    let e = env();
    assert_eq!(
        plan_install(&no_sum, &e).reason,
        Some(UnsupportedReason::NoChecksums)
    );
}

#[test]
fn plan_uses_binary_for_writable_non_dpkg_install() {
    let assets = vec![asset("docker-panel"), asset("checksums.txt")];
    let mut e = env();
    e.dpkg_managed = false;
    e.exe_dir_writable = true;
    let p = plan_install(&assets, &e);
    assert_eq!(p.kind, InstallKind::Binary);
    assert_eq!(p.asset.unwrap().name, "docker-panel");
}
