//! 自动更新的本机侧：环境探测、下载、校验、安装、打开下载页、重启。
//!
//! 所有函数都是阻塞的（网络 / 子进程 / 文件 IO），调用方必须放在
//! `tokio::task::spawn_blocking` 里，禁止在 tokio worker 或 UI 线程直接调用。

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::i18n;
use crate::update::{version, InstallEnv, InstallKind, UpdateInfo};

mod download;
#[path = "env.rs"]
mod env;
mod managed;
#[path = "relaunch.rs"]
mod relaunch;

pub use download::cache_dir;
pub use env::{deb_restart_pending, installed_deb_version};
pub use managed::{heal_user_entry, launcher_path, managed_install, runtime_root};
pub use relaunch::{open_url, relaunch_into_canonical, restart_detached};

use env::{dir_writable, dpkg_managed, ensure_dir_writable, path_in_target_dir};
#[cfg(test)]
use relaunch::launcher_command;

/// 探测本机安装环境（只读，不改文件）。
pub fn detect_env(exe: &Path) -> InstallEnv {
    InstallEnv {
        debug_build: cfg!(debug_assertions) || path_in_target_dir(exe),
        os: std::env::consts::OS,
        arch: version::target_arch(),
        dpkg_managed: dpkg_managed(exe),
        pkexec_available: crate::update::command_exists("pkexec"),
        exe_dir_writable: exe.parent().map(dir_writable).unwrap_or(false),
        runtime_dir_writable: ensure_dir_writable(&runtime_root()),
    }
}

/// 下载 + 校验 + 安装。成功后清理缓存目录；失败时当前安装保持不变。
///
/// `progress(百分比, 文案)` 由调用方决定如何投递（通常是 `Msg::UpdateProgress`）。
pub fn download_and_install(
    info: &UpdateInfo,
    exe: &Path,
    cache: &Path,
    progress: &mut dyn FnMut(i32, String),
) -> Result<(), String> {
    install_with(info, exe, cache, progress, &verify_signed_artifact)
}

/// 安装主体。`verify` 是「安装前必须通过的验签关口」，生产路径永远是
/// `verify_signed_artifact`（内置公钥 + 清单哈希）；单测注入替代实现以避免联网。
fn install_with(
    info: &UpdateInfo,
    exe: &Path,
    cache: &Path,
    progress: &mut dyn FnMut(i32, String),
    verify: &dyn Fn(&UpdateInfo, &Path, &str) -> Result<(), String>,
) -> Result<(), String> {
    if info.plan.kind == InstallKind::Unsupported {
        return Err(i18n::t(
            info.plan
                .reason
                .map(|r| r.msgid())
                .unwrap_or("Automatic install is not supported"),
        ));
    }
    let asset = info
        .plan
        .asset
        .as_ref()
        .ok_or_else(|| i18n::t("No installable asset for this release"))?;

    let checksums_asset = info
        .assets
        .iter()
        .find(|a| a.name == "checksums.txt")
        .ok_or_else(|| i18n::t("Release checksums.txt is missing"))?;
    let checksums = download::fetch_text(&checksums_asset.url)?;
    let expected = version::checksum_for(&checksums, &asset.name)
        .ok_or_else(|| i18n::t("Release checksums.txt does not contain this asset"))?;
    // 清单只做一致性断言：期望值仍只来自 checksums.txt，不一致即拒绝安装（fail closed）
    if let Some(m) = info.manifest.as_ref() {
        crate::update::manifest::assert_asset_sha(m, &asset.name, &expected)
            .map_err(|_| i18n::t("Update manifest does not match checksums.txt"))?;
    }

    fs::create_dir_all(cache)
        .map_err(|e| i18n::trf("Failed to create update cache: {0}", &[&e.to_string()]))?;
    let file_name = download::asset_file_name(&asset.name);
    let target = cache.join(file_name);

    // 已下载且哈希对得上的包直接复用：失败重试 / 重启后不必再拉几 MB。
    // 只认 sha256 一致，半截文件与旧包都会重新下载。
    let reused = target.is_file()
        && download::sha256_file(&target)
            .map(|sha| sha == expected)
            .unwrap_or(false);
    if reused {
        progress(100, i18n::t("Using the package already downloaded"));
    } else {
        progress(0, i18n::t("Downloading update..."));
        if let Err(e) = download::download_file(asset, &target, progress) {
            let _ = fs::remove_dir_all(cache);
            return Err(e);
        }
    }

    progress(100, i18n::t("Verifying update..."));
    let actual = match download::sha256_file(&target) {
        Ok(v) => v,
        Err(e) => {
            let _ = fs::remove_dir_all(cache);
            return Err(e);
        }
    };
    if actual != expected {
        let _ = fs::remove_dir_all(cache);
        return Err(i18n::t("Update checksum mismatch"));
    }

    progress(100, i18n::t("Installing update..."));
    let root = runtime_root();
    let result = match info.plan.kind {
        // 静默路径：验签 → 原子自替换。全程不需要任何特权，也就不需要授权。
        InstallKind::Binary => {
            if managed::managed_install(exe, &root) {
                // 启动器布局：落到版本目录 + 切 current（启动器启动时再独立复核）。
                // checksums.txt.sig 不在清单里，按「checksums.txt 资产 URL + .sig」取。
                install_managed(
                    info,
                    &target,
                    &asset.name,
                    &checksums,
                    checksums_asset,
                    &root,
                    verify,
                )
            } else {
                verify(info, &target, &asset.name).and_then(|_| install_binary(&target, exe))
            }
        }
        // 系统级安装目录不可写时才走到这里：一次升级一次 polkit 授权。
        InstallKind::Deb => verify(info, &target, &asset.name).and_then(|_| install_deb(&target)),
        InstallKind::Unsupported => Err(i18n::t("Automatic install is not supported")),
    };

    let _ = fs::remove_dir_all(cache);
    result
}

/// 用内置公钥验签清单，再断言「刚下载的文件」就是清单声明的那个包。
///
/// 这一步不需要特权：验不过就不装 —— 被中间人换掉的下载包进不了安装步骤
/// （清单签名见 `docs/arch/update-manifest.md`）。
fn verify_signed_artifact(info: &UpdateInfo, file: &Path, name: &str) -> Result<(), String> {
    let (text, _signature) = crate::update::discover::fetch_signed_manifest()?;
    let manifest = crate::update::manifest::parse_manifest(&text)
        .map_err(|_| i18n::t("Update manifest is malformed"))?;
    if manifest.version != info.version {
        return Err(i18n::t("Update manifest does not match the release"));
    }
    let actual = download::sha256_file(file)?;
    crate::update::manifest::assert_asset_sha(&manifest, name, &actual)
        .map_err(|_| i18n::t("Update manifest does not match the package"))
}

/// 启动器布局的安装：取 `checksums.txt.sig` → 用内置公钥验签 → 清单验签 → 落版本目录。
fn install_managed(
    info: &UpdateInfo,
    target: &Path,
    asset_name: &str,
    checksums: &str,
    checksums_asset: &crate::update::UpdateAsset,
    root: &Path,
    verify: &dyn Fn(&UpdateInfo, &Path, &str) -> Result<(), String>,
) -> Result<(), String> {
    let sig_url = format!("{}.sig", checksums_asset.url);
    // 发布资产是裸 64 字节签名，必须按字节取；用文本读取会在首字节就 UTF-8 解码失败
    // （“invalid utf-8 sequence ... from index 0”，即之前更新卡在安装阶段的原因）。
    let signature = download::fetch_bytes(&sig_url, 1024)?;
    let signature_b64 = crate::signature::verify_checksums_signature_bytes(checksums, &signature)
        .map_err(|_| i18n::t("Release checksums.txt signature is invalid"))?;
    verify(info, target, asset_name)?;
    managed::install(&info.version, target, checksums, &signature_b64, root)?;
    // 迁移自用户级安装的旧桌面入口（Exec=~/.local/bin/docker-panel）在启动器布局下
    // 会指向已不存在的路径；装完立刻补一个稳定软链，重启后从桌面启动即可用。
    let _ = managed::heal_user_entry(root, &launcher_path());
    Ok(())
}

/// 启动时尽力自愈受管布局下的用户级入口；失败只记一次自愈失败，不影响启动。
pub fn heal_managed_entry() {
    let exe = std::env::current_exe().unwrap_or_default();
    let root = runtime_root();
    if managed_install(&exe, &root) {
        let _ = heal_user_entry(&root, &launcher_path());
    }
}

/// 安装 deb：`pkexec dpkg -i`（验签由调用方在此之前完成）。
///
/// 写 `/usr` 必然要 root，也就会弹一次授权；**静默更新只对用户级目录成立**
/// （见 `install_binary`），这条路径只在安装目录不可写时才会被选中。
fn install_deb(deb: &Path) -> Result<(), String> {
    let out = Command::new("pkexec")
        .arg("dpkg")
        .arg("-i")
        .arg(deb)
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                i18n::t("pkexec not found, please install the deb manually")
            } else {
                i18n::trf("Failed to run pkexec: {0}", &[&e.to_string()])
            }
        })?;
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let detail = crate::update::tail_text(&stderr, 300);
    if detail.is_empty() {
        Err(i18n::trf(
            "Package installation failed (exit code {0})",
            &[&out.status.code().unwrap_or(-1).to_string()],
        ))
    } else {
        Err(i18n::trf("Package installation failed: {0}", &[&detail]))
    }
}

#[cfg(unix)]
fn install_binary(downloaded: &Path, exe: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;

    let dir = exe
        .parent()
        .ok_or_else(|| i18n::t("Failed to locate install directory"))?;
    let tmp = dir.join(format!(".docker-panel-update-{}", std::process::id()));
    fs::copy(downloaded, &tmp)
        .map_err(|e| i18n::trf("Failed to write new binary: {0}", &[&e.to_string()]))?;

    let mut perm = fs::metadata(&tmp)
        .map_err(|e| i18n::trf("Failed to read new binary: {0}", &[&e.to_string()]))?
        .permissions();
    perm.set_mode(0o755);
    fs::set_permissions(&tmp, perm)
        .map_err(|e| i18n::trf("Failed to set binary permissions: {0}", &[&e.to_string()]))?;

    // 只保留最新版本：旧二进制留一份 `<exe>.previous`（新版本起不来时可手工还原），
    // 更早的那份直接覆盖 —— 不在磁盘上堆版本历史。
    //
    // 关键：**不能先把 `exe` rename 走再放新的**——那会在两次 rename 之间留下一个
    // 「安装路径不存在」的窗口，此刻崩溃/断电，桌面入口就永久指向一个不存在的文件。
    // 这里先给旧 inode 建一个 `.previous` 链接（硬链接优先，失败退回复制），再用
    // `rename` 原子覆盖 `exe`：整个过程中正式路径始终可执行。
    let previous = exe.with_file_name(previous_name(exe));
    let _ = fs::remove_file(&previous);
    if fs::hard_link(exe, &previous).is_err() {
        let _ = fs::copy(exe, &previous);
    }
    if let Err(e) = fs::rename(&tmp, exe) {
        let _ = fs::remove_file(&tmp);
        return Err(i18n::trf(
            "Failed to replace binary: {0}",
            &[&e.to_string()],
        ));
    }
    Ok(())
}

/// `<exe>.previous`：追加后缀而不是替换扩展名，避免带点的文件名被改掉。
fn previous_name(exe: &Path) -> std::ffi::OsString {
    let mut name = exe
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".previous");
    name
}

#[cfg(not(unix))]
fn install_binary(_downloaded: &Path, _exe: &Path) -> Result<(), String> {
    Err(i18n::t(
        "Automatic install is not supported on this platform",
    ))
}

#[cfg(test)]
mod tests;
