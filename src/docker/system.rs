//! 系统级 API：清理（prune）
//!
//! cleanup(stopped, dangling, unused_net, unused_vol, unused_images, keep_latest)
//! 六个 bool 可任意组合：
//!
//! - stopped: prune_containers
//! - dangling: prune_images(dangling=true)（只删 `<none>:<none>`）
//! - unused_net: prune_networks
//! - unused_vol: prune_volumes（默认只删匿名卷）
//! - unused_images: 安全版 prune —— 先 list_containers(all) 收集所有
//!   image_id（sha256 digest），过滤掉被引用的镜像，再逐个 rmi。
//!   **不用 Docker prune API**，因为它只看 Config.Image 名字，
//!   不看 ImageId digest，会误删 `redis:7-alpine / ImageId=sha256:xxx
//!   (redis:7.4-alpine)` 这种情况的镜像。
//! - keep_latest: 对每个镜像名，只保留 latest + 最高 semver tag，
//!   其余旧版本 tag 逐个 `docker rmi name:tag` 单删
//!
//! 错误处理：每项独立 try，失败不中断其他项（Docker API 独立）。
//! 如果六项全勾都没效果 → 返回 Err("Nothing to clean up")。

use std::collections::{HashMap, HashSet};

use bollard::query_parameters::{PruneImagesOptionsBuilder, PruneVolumesOptionsBuilder};

use crate::docker::containers::list_containers;
use crate::docker::images::{remove_image, remove_image_tag};
use crate::format::format_bytes;
use crate::i18n::trf;
use crate::models::tag_cleanup_indices;

use super::{connect, images::list_images_raw};

/// 守护进程版本（`/version` 的 `Version` 字段，如 `"26.1.4"`）
pub async fn version() -> Result<String, String> {
    let docker = connect()?;
    let v = docker.version().await.map_err(|e| e.to_string())?;
    v.version
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "version field missing".to_string())
}

/// 清理入口：六项可组合。全 false → 返回 Err。
pub async fn cleanup(
    stopped: bool,
    dangling: bool,
    unused_net: bool,
    unused_vol: bool,
    unused_images: bool,
    keep_latest: bool,
) -> Result<String, String> {
    let docker = connect()?;
    let mut lines: Vec<String> = Vec::new();

    // 1) stopped containers
    if stopped {
        let resp = docker
            .prune_containers(None)
            .await
            .map_err(|e| trf("Cleanup stopped containers failed: {0}", &[&e.to_string()]))?;
        let n = resp
            .containers_deleted
            .as_ref()
            .map_or(0, std::vec::Vec::len);
        let space = resp.space_reclaimed.unwrap_or(0);
        lines.push(trf(
            "Stopped containers: removed {0}, freed {1}",
            &[&n.to_string(), &format_bytes(space as u64)],
        ));
    }

    // 2) dangling only（<none>:<none>）
    if dangling {
        let mut filters = HashMap::new();
        filters.insert("dangling".to_string(), vec!["true".to_string()]);
        let options = PruneImagesOptionsBuilder::new().filters(&filters).build();
        let resp = docker
            .prune_images(Some(options))
            .await
            .map_err(|e| trf("Cleanup dangling images failed: {0}", &[&e.to_string()]))?;
        let n = resp.images_deleted.as_ref().map_or(0, std::vec::Vec::len);
        let space = resp.space_reclaimed.unwrap_or(0);
        lines.push(trf(
            "Dangling images: removed {0}, freed {1}",
            &[&n.to_string(), &format_bytes(space as u64)],
        ));
    }

    // 3) unused images —— 安全版（不走 Docker prune API，它有 bug：
    //    只看 Config.Image 名字，不看 ImageId digest，会误删镜像）
    if unused_images {
        // 收集**所有**容器（运行中 + 已停止）引用的 image_id
        let containers = list_containers(true)
            .await
            .map_err(|e| trf("Cleanup unused images failed: {0}", &[&e]))?;
        // image_id 在 Docker API 返回的是 "sha256:xxx"，和 ImageInfo.id 同源
        let used_ids: HashSet<String> = containers.iter().map(|c| c.image_id.clone()).collect();

        let all = list_images_raw()
            .await
            .map_err(|e| trf("Cleanup unused images failed: {0}", &[&e]))?;

        let mut removed = 0usize;
        let mut first_freed: Option<String> = None;

        for img in &all {
            // dangling 镜像（<none>:<none>）交给 dangling 选项单独清
            if img.dangling {
                continue;
            }
            // 被任何容器引用 → 跳过
            if used_ids.contains(&img.id) {
                continue;
            }
            // rmi：有 tag 用 name:tag 删，没 tag（纯 dangling）用 id
            let (name, tag) = if img.tags.is_empty() {
                (img.id.clone(), String::new())
            } else {
                (img.name.clone(), img.tags[0].clone())
            };
            match remove_image(&name, &tag).await {
                Ok(_) => {
                    removed += 1;
                    if first_freed.is_none() {
                        first_freed = Some(format_bytes(img.size as u64));
                    }
                }
                Err(e) => {
                    eprintln!("[cleanup] rmi {name}:{tag} failed: {e}");
                }
            }
        }

        if removed > 0 {
            lines.push(trf(
                "Unused images (safe): removed {0}, freed ~{1}",
                &[
                    &removed.to_string(),
                    &first_freed.unwrap_or_else(|| "?".into()),
                ],
            ));
        }
    }

    // 4) unused networks
    if unused_net {
        let resp = docker
            .prune_networks(None)
            .await
            .map_err(|e| trf("Cleanup unused networks failed: {0}", &[&e.to_string()]))?;
        let n = resp.networks_deleted.as_ref().map_or(0, std::vec::Vec::len);
        lines.push(trf("Unused networks: removed {0}", &[&n.to_string()]));
    }

    // 5) unused volumes（默认只 prune 匿名卷，避免误删命名数据卷）
    if unused_vol {
        let options = PruneVolumesOptionsBuilder::new().build();
        let resp = docker
            .prune_volumes(Some(options))
            .await
            .map_err(|e| trf("Cleanup unused volumes failed: {0}", &[&e.to_string()]))?;
        let n = resp.volumes_deleted.as_ref().map_or(0, std::vec::Vec::len);
        let space = resp.space_reclaimed.unwrap_or(0);
        lines.push(trf(
            "Unused volumes: removed {0}, freed {1}",
            &[&n.to_string(), &format_bytes(space as u64)],
        ));
    }

    // 6) keep latest per name：批量对所有镜像跑 tag_cleanup_indices，
    //    把每个 name 下"非 latest / 非最高 semver"的旧 tag 逐个 `docker rmi name:tag` 单删。
    //    prune_images(dangling=false) 会连带清这些，但如果用户**只勾 keep_latest**，
    //    也能独自完成"同名镜像瘦身为只留 latest + 最高版本"。
    if keep_latest {
        let (keep, removed, freed_str) = keep_only_latest_per_name().await?;
        if removed > 0 {
            lines.push(trf(
                "Keep latest per name: kept {0}, removed {1} old tag(s), freed {2}",
                &[&keep.to_string(), &removed.to_string(), &freed_str],
            ));
        } else {
            lines.push(trf(
                "Keep latest per name: nothing to prune ({0} name(s) already clean)",
                &[&keep.to_string()],
            ));
        }
    }

    if lines.is_empty() {
        return Err(crate::i18n::t("Nothing to clean up"));
    }
    Ok(lines.join("\n"))
}

/// 对所有多 tag 镜像，按 name 分组后只保留 latest + 最高 semver，其余 tag 逐个 rmi。
/// 返回 (保留的镜像名数量, 删除的 tag 总数, 释放字节数格式化串)。
async fn keep_only_latest_per_name() -> Result<(usize, usize, String), String> {
    let all = list_images_raw().await?;

    // 按镜像名分组。ImageInfo.tags 已经是拆好的纯 tag 列表
    let mut by_name: Vec<(String, Vec<String>)> = Vec::new();
    for img in &all {
        if img.tags.is_empty() {
            continue;
        }
        let name = img.name.clone();
        let mut tags = img.tags.clone();
        tags.sort();
        tags.dedup();
        if tags.is_empty() {
            continue;
        }
        if let Some(g) = by_name.iter_mut().find(|(n, _)| n == &name) {
            for t in tags {
                if !g.1.contains(&t) {
                    g.1.push(t);
                }
            }
        } else {
            by_name.push((name, tags));
        }
    }

    let mut kept_names = 0usize;
    let mut removed_tags = 0usize;
    let mut first_freed: Option<String> = None;

    for (name, tags) in by_name {
        if tags.len() <= 1 {
            // 单 tag 镜像无需清理
            kept_names += 1;
            continue;
        }
        let (keep_idx, rm_idx) = tag_cleanup_indices(&tags);
        if rm_idx.is_empty() {
            kept_names += 1;
            continue;
        }
        // 逐个 rmi：force=false（单 tag 删除不会影响同一镜像名的其他 tag）
        for idx in rm_idx {
            let tag = &tags[idx];
            match remove_image_tag(&name, tag).await {
                Ok(freed) => {
                    if first_freed.is_none() {
                        first_freed = Some(freed);
                    }
                }
                Err(e) => {
                    // 单个失败不中断，继续删其他
                    eprintln!("[keep_latest] rmi {name}:{tag} failed: {e}");
                }
            }
            removed_tags += 1;
        }
        kept_names += 1; // 这个 name 还在（只是旧 tag 被删）
        let _ = keep_idx; // keep_idx 纯计算用，不参与 I/O
    }

    Ok((
        kept_names,
        removed_tags,
        first_freed.unwrap_or_else(|| "0B".into()),
    ))
}
