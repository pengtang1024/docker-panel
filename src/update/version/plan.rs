use crate::update::{InstallEnv, InstallKind, InstallPlan, UnsupportedReason, UpdateAsset};

/// 当前平台在 release 资产名里使用的架构后缀（GitHub 构建为 amd64 / arm64）。
pub fn target_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        _ => "",
    }
}

/// 从 release 资产里挑出 deb / 裸二进制 / checksums。
pub fn select_asset(assets: &[UpdateAsset], kind: InstallKind, arch: &str) -> Option<UpdateAsset> {
    match kind {
        InstallKind::Deb => assets
            .iter()
            .find(|a| {
                a.name.starts_with("docker-panel_")
                    && !arch.is_empty()
                    && a.name.ends_with(&format!("_{arch}.deb"))
            })
            .cloned(),
        InstallKind::Binary => assets.iter().find(|a| a.name == "docker-panel").cloned(),
        InstallKind::Unsupported => None,
    }
}

/// 根据本机环境决定安装方式。纯函数，便于覆盖全部分支。
pub fn plan_install(assets: &[UpdateAsset], env: &InstallEnv) -> InstallPlan {
    let unsupported = |reason| InstallPlan {
        kind: InstallKind::Unsupported,
        asset: None,
        reason: Some(reason),
    };

    if env.debug_build {
        return unsupported(UnsupportedReason::DevBuild);
    }
    if env.os != "linux" {
        return unsupported(UnsupportedReason::Platform);
    }

    // 静默更新优先：可执行文件所在目录可写时一律走「自替换二进制」——
    // 不需要 root、不需要授权，这是唯一能做到「装好之后升级不再打扰」的路径。
    if env.exe_dir_writable || env.runtime_dir_writable {
        return match select_asset(assets, InstallKind::Binary, env.arch) {
            Some(asset) if has_checksums(assets) => InstallPlan {
                kind: InstallKind::Binary,
                asset: Some(asset),
                reason: None,
            },
            Some(_) => unsupported(UnsupportedReason::NoChecksums),
            None => unsupported(UnsupportedReason::NoBinary),
        };
    }

    // 目录不可写（典型是系统级 /usr/bin 安装）：只能走 deb，一次升级一次授权。
    if env.dpkg_managed {
        if !env.pkexec_available {
            return unsupported(UnsupportedReason::NoPkexec);
        }
        return match select_asset(assets, InstallKind::Deb, env.arch) {
            Some(asset) if has_checksums(assets) => InstallPlan {
                kind: InstallKind::Deb,
                asset: Some(asset),
                reason: None,
            },
            Some(_) => unsupported(UnsupportedReason::NoChecksums),
            None => unsupported(UnsupportedReason::NoDeb),
        };
    }

    unsupported(UnsupportedReason::NotWritable)
}

fn has_checksums(assets: &[UpdateAsset]) -> bool {
    assets.iter().any(|a| a.name == "checksums.txt")
}
