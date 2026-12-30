//! 清理弹窗候选数量估算（按当前列表）。

use super::AppState;

impl AppState {
    /// 清理弹窗各类候选数量（按当前列表估算，供弹窗 .cnt 展示）
    ///
    /// 返回 6 元组：
    ///   (stopped, dangling, unused_images, unused_net, unused_vol, keep_latest_names)
    /// - `unused_images`: 所有未被容器引用的镜像（对应 `docker image prune -a`）
    /// - `keep_latest_names`: 每个镜像名是否有 ≥2 个 tag（只有这种才需要瘦
    ///   身），所以这里返回"需要瘦身的镜像名数量"，供用户一眼看出效果
    pub fn cleanup_counts(&self) -> (usize, usize, usize, usize, usize, usize) {
        let stopped = self.containers.iter().filter(|c| !c.is_running()).count();
        let dangling = self.images.iter().filter(|i| i.dangling).count();

        // unused_images: 没被任何容器引用的镜像（镜像级，每个 ImageInfo 算 1）
        // 容器关联用 image_id（sha256:xxx digest），与 ImageInfo.id 同源
        let used_image_ids: std::collections::HashSet<&str> = self
            .containers
            .iter()
            .map(|c| c.image_id.as_str())
            .collect();
        let unused_images = self
            .images
            .iter()
            .filter(|img| !used_image_ids.contains(img.id.as_str()))
            .count();

        // 网络：bollard 不返回连接数，由容器列表反推（与卡片计数同源）
        let counts = crate::detail_fmt::network_counts(self);
        let unused_net = self
            .networks
            .iter()
            .filter(|n| !n.builtin && *counts.get(n.name.as_str()).unwrap_or(&0) == 0)
            .count();

        // 卷：无引用信息，用"匿名卷"近似可清理候选
        let anonymous_vol = self.volumes.iter().filter(|v| v.anonymous).count();

        // keep_latest: 需要瘦身的镜像名数（同一个 name 下 ≥2 个 tag）
        let mut name_tags: std::collections::HashMap<&str, usize> =
            std::collections::HashMap::new();
        for img in &self.images {
            *name_tags.entry(img.name.as_str()).or_insert(0) += img.tags.len();
        }
        let keep_latest = name_tags.values().filter(|&&n| n >= 2).count();

        (
            stopped,
            dangling,
            unused_images,
            unused_net,
            anonymous_vol,
            keep_latest,
        )
    }
}
