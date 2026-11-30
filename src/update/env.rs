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
