//! 安装环境探测：判断构建来源、dpkg 托管状态、目录可写性与已装版本。

use std::fs;
use std::path::Path;
use std::process::Command;

pub(super) fn path_in_target_dir(exe: &Path) -> bool {
    exe.components()
        .any(|c| c.as_os_str() == std::ffi::OsStr::new("target"))
}

pub(super) fn dpkg_managed(exe: &Path) -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let Ok(out) = Command::new("dpkg-query").arg("-S").arg(exe).output() else {
        return false;
    };
    out.status.success() && String::from_utf8_lossy(&out.stdout).contains("docker-panel")
}

/// 确保目录存在且可写（不存在则尝试创建；失败视为不可写）。
pub(super) fn ensure_dir_writable(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    dir_writable(dir)
}

pub(super) fn dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".docker-panel-probe-{}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// 「清单版本已装到盘上、只差重启」的判定（纯逻辑，无 IO，全部分支可单测）。
///
/// 为什么只有受管布局才算已装：受管布局的重启走 `/usr/bin/docker-panel` 启动器、
/// 会挑到 dpkg 里装好的新版；独立副本重启回到自身，dpkg 状态与重启结果无关。
pub fn deb_restart_pending(
    managed_layout: bool,
    installed: Option<&str>,
    manifest_version: &str,
    running: &str,
) -> bool {
    if !managed_layout {
        return false;
    }
    installed.is_some_and(|installed| {
        !crate::update::version::is_newer(manifest_version, installed)
            && crate::update::version::is_newer(installed, running)
    })
}

/// 已安装的 docker-panel 版本（非 dpkg 管理 / 未安装返回 `None`）。
///
/// 用来避免「已经装好了还反复下载、反复授权」：清单版本 ≤ 已装版本时
/// 只提示「重启生效」，不再走安装路径（见 `update::build_info`）。
pub fn installed_deb_version() -> Option<String> {
    let out = Command::new("dpkg-query")
        .args(["-W", "-f=${Version}", "docker-panel"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!version.is_empty()).then_some(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_copy_never_reports_restart_pending() {
        // 本 bug 案例：独立副本 0.9.1 在跑、dpkg 已升到 0.9.3 —— 重启仍回到自身，不算已装
        assert!(!deb_restart_pending(false, Some("0.9.3"), "0.9.3", "0.9.1"));
    }

    #[test]
    fn managed_layout_with_dpkg_newer_than_running_is_pending() {
        assert!(deb_restart_pending(true, Some("0.9.3"), "0.9.3", "0.9.1"));
    }

    #[test]
    fn deb_older_than_manifest_is_not_pending() {
        assert!(!deb_restart_pending(true, Some("0.9.2"), "0.9.3", "0.9.1"));
    }

    #[test]
    fn already_restarted_is_not_pending() {
        assert!(!deb_restart_pending(true, Some("0.9.3"), "0.9.4", "0.9.3"));
    }

    #[test]
    fn missing_dpkg_state_is_not_pending() {
        assert!(!deb_restart_pending(true, None, "0.9.3", "0.9.1"));
        assert!(!deb_restart_pending(false, None, "0.9.3", "0.9.1"));
    }
}
