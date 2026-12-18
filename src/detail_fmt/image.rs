//! 镜像抽屉内容（概览 + 配置 2 节），对齐 prototype detailHTML 的 image 分支

use crate::i18n::{t, trf};
use crate::models::{tag_cleanup_indices, ImageDetail};
use crate::slint_gen::DetailPair;
use crate::ui_state::AppState;

use super::{head, kbox, kv, or_dash, DrawerData, TagCleanup};

pub(crate) fn build(s: &AppState) -> Option<DrawerData> {
    let d = s.image_detail.as_ref()?;
    let tags = or_dash(&d.repo_tags);
    let title = repo_name(&tags);
    Some(DrawerData {
        title: title.clone(),
        sub: or_dash(&d.size),
        tabs_visible: false,
        detail: detail_rows(s, d, &tags),
        env: Vec::new(),
        tag_cleanup: build_tag_cleanup(s, &title),
    })
}

/// 多 tag 镜像 → 计算「只保留最新版本」动作所需数据；单 tag → None
fn build_tag_cleanup(s: &AppState, image_name: &str) -> Option<TagCleanup> {
    let img = s.images.iter().find(|i| i.name == image_name)?;
    // 镜像 detail 尚未回填（首屏列表先于 inspect）→ 跳过
    if img.tags.len() < 2 {
        return None;
    }
    let (keep_idx, rm_idx) = tag_cleanup_indices(&img.tags);
    if rm_idx.is_empty() {
        return None; // 没东西可删
    }
    let remove_tags: Vec<String> = rm_idx.iter().map(|i| img.tags[*i].clone()).collect();
    let keep_tags_str = keep_idx
        .iter()
        .map(|i| img.tags[*i].clone())
        .collect::<Vec<_>>()
        .join(", ");
    let hint = trf(
        "Keeps {0}, removes {1} old tag(s)",
        &[&keep_tags_str, &remove_tags.len().to_string()],
    );
    Some(TagCleanup {
        image_name: image_name.to_string(),
        remove_tags,
        hint,
    })
}

fn detail_rows(s: &AppState, d: &ImageDetail, tags: &str) -> Vec<DetailPair> {
    let layers = if d.layers > 0 {
        trf("{0} layers", &[&d.layers.to_string()])
    } else {
        super::dash()
    };
    // 层数优先用 inspect 结果；列表接口不返回层数时回落缓存
    let layers = if d.layers > 0 {
        layers
    } else {
        match s.image_layers.get(&d.id) {
            Some(n) => trf("{0} layers", &[&n.to_string()]),
            None => layers,
        }
    };

    vec![
        head(&t("Overview")),
        kv(&t("Repo"), tags.to_string(), true),
        kv(&t("Size"), or_dash(&d.size), false),
        kv(&t("Layers"), layers, false),
        kv(&t("Created"), or_dash(&d.created), false),
        kv("ID", or_dash(&d.short_id), true),
        head(&t("Config")),
        kbox(&t("Entrypoint"), or_dash(&d.entrypoint)),
        kbox(&t("Command"), or_dash(&d.cmd)),
        kbox(&t("Environment"), or_dash(&d.env)),
    ]
}

/// "nginx:latest, foo:1.0" → "nginx"（列表里的仓库名展示，对齐 prototype .repo）
fn repo_name(tags: &str) -> String {
    let first = tags.split(',').next().unwrap_or(tags).trim();
    let repo = match first.rsplit_once(':') {
        Some((name, tag)) if !tag.contains('/') => name,
        _ => first,
    };
    if repo.is_empty() {
        super::dash()
    } else {
        repo.to_string()
    }
}
