//! 更新重启的拉起逻辑：打开下载页、定位正式安装路径、延时脱离式重启。

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::i18n;

use super::{launcher_path, managed, runtime_root};

/// 打开 release 下载页。
pub fn open_url(url: &str) -> Result<(), String> {
    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.arg(url);
        c
    } else if cfg!(target_os = "windows") {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", "", url]);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| i18n::trf("Failed to open browser: {0}", &[&e.to_string()]))
}

/// 定位当前可执行文件路径。
///
/// Linux 下安装器（dpkg / 裸二进制自替换）都是**同路径 rename** 原子替换：运行中的旧进程
/// 读 `/proc/self/exe` 会得到 `/usr/bin/docker-panel (deleted)`（旧 inode 已从目录消失）。
/// 直接拿去 spawn 必然失败（重启按钮无反应）。剥掉后缀启动的才是同路径下替换后的新二进制。
fn current_exe_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| {
        i18n::trf(
            "Failed to locate current executable: {0}",
            &[&e.to_string()],
        )
    })?;
    if let Some(stripped) = exe.to_string_lossy().strip_suffix(" (deleted)") {
        let clean = PathBuf::from(stripped);
        if clean.is_file() {
            return Ok(clean);
        }
    }
    Ok(exe)
}

/// 更新重启的拉起延时：给旧进程留出退出时间，避免新旧窗口短暂并存。
const RELAUNCH_DELAY_SECS: u64 = 2;

/// 自替换时旧二进制被改名成的备份后缀（见 `install_binary`）。
const PREVIOUS_SUFFIX: &str = ".previous";

/// 把「正在运行的旧副本路径」规范化成「安装路径」。
///
/// `install_binary` 的顺序是：旧 exe → `<exe>.previous`，再把新二进制 rename 到 `<exe>`。
/// 替换完成后，旧进程的 `/proc/self/exe` 已经指向 `.previous` 那个 inode；如果重启直接
/// exec 它，重启出来的还是**旧版本**（文件是新的、跑的是旧的）。所以这里剥掉后缀，
/// 重启一律指向正式路径。
fn canonical_install_path(exe: &Path) -> PathBuf {
    let name = exe.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    match name.strip_suffix(PREVIOUS_SUFFIX) {
        Some(stripped) if !stripped.is_empty() => exe.with_file_name(stripped),
        _ => exe.to_path_buf(),
    }
}

/// 启动自愈：如果本进程是从 `.previous` 旧副本跑起来的（0.8.0 的升级重启缺陷），
/// 在正式路径已经是另一份文件时拉起它并让当前进程退出。
///
/// 返回 `true` 表示已经安排重启、调用方应立即返回。
pub fn relaunch_into_canonical() -> bool {
    let Ok(current) = std::env::current_exe() else {
        return false;
    };
    let canonical = canonical_install_path(&current);
    if canonical == current || !canonical.is_file() {
        return false;
    }
    // 直接 exec 换镜像：此时还没拿单实例锁，不存在「子进程抢不到锁」的竞态，
    // 也不会短暂出现两个实例。
    use std::os::unix::process::CommandExt as _;
    let err = Command::new(&canonical).exec();
    eprintln!(
        "docker-panel: 切换到正式安装路径 {} 失败：{err}",
        canonical.display()
    );
    false
}

/// 由独立短命进程延时拉起当前可执行文件（更新安装完成后由 `main` 调用）。
///
/// **调用前必须已释放单实例锁**（见 `single_instance::release_then`）：新进程启动时
/// 会重新 `acquire()`，锁还被旧进程持有时它只会打印 `already running` 后退出。
/// 用短命 launcher 而不是旧进程直接 spawn，是为了让拉起动作不依赖旧进程的退出速度
/// （旧进程还要 join 后台线程、drop tokio runtime）。launcher 只 sleep 一次就 `exec`，
/// 不产生重试循环 —— 锁被别的实例长期持有时新进程立刻退出，不会堆积进程。
pub fn restart_detached() -> Result<(), String> {
    // 启动器布局（deb 种子 / 用户副本）：重启必须再走启动器，它才会挑到刚装的那一版。
    // 直接 exec 当前 exe 会回到旧路径（种子或 `(deleted)` 的旧 inode）。
    let root = runtime_root();
    // 自替换后 /proc/self/exe 指向 `.previous`，必须换成正式安装路径，否则重启出来的是旧版本。
    let exe = canonical_install_path(&current_exe_path()?);
    let exe = if managed::managed_install(&exe, &root) {
        let launcher = launcher_path();
        if !launcher.is_file() {
            return Err(i18n::trf(
                "Failed to restart application: {0}",
                &[&format!("launcher not found: {}", launcher.display())],
            ));
        }
        launcher
    } else {
        exe
    };
    launcher_command(&exe, RELAUNCH_DELAY_SECS)
        .spawn()
        .map(|_| ())
        .map_err(|e| i18n::trf("Failed to restart application: {0}", &[&e.to_string()]))
}

/// 构造 launcher：`sleep N; exec <exe>`。exe 作为位置参数传入、不做字符串拼接，
/// 安装路径含空格或引号也不会被 shell 改写。
#[cfg(unix)]
pub(super) fn launcher_command(exe: &Path, delay_secs: u64) -> Command {
    let mut cmd = Command::new("sh");
    cmd.arg("-c")
        .arg("sleep \"$1\"; exec \"$2\"")
        .arg("sh")
        .arg(delay_secs.to_string())
        .arg(exe);
    cmd
}

#[cfg(not(unix))]
pub(super) fn launcher_command(exe: &Path, _delay_secs: u64) -> Command {
    Command::new(exe)
}

#[cfg(test)]
mod canonical_tests {
    use super::*;

    #[test]
    fn strips_previous_suffix() {
        assert_eq!(
            canonical_install_path(Path::new("/home/u/.local/bin/docker-panel.previous")),
            PathBuf::from("/home/u/.local/bin/docker-panel")
        );
    }

    #[test]
    fn keeps_regular_paths() {
        assert_eq!(
            canonical_install_path(Path::new("/home/u/.local/bin/docker-panel")),
            PathBuf::from("/home/u/.local/bin/docker-panel")
        );
        // 目录名里带 previous 不算后缀
        assert_eq!(
            canonical_install_path(Path::new("/opt/previous/docker-panel")),
            PathBuf::from("/opt/previous/docker-panel")
        );
    }
}
