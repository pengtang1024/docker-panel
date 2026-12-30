//! 抽屉当前选中对象（资源类型 + 主键）。

/// 抽屉当前展示的资源类型（决定详情区渲染哪份数据）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelKind {
    #[default]
    Container,
    Image,
    Network,
    Volume,
    /// 分组合并日志：抽屉只展示日志（没有单个容器的详情页）
    Group,
}

/// 抽屉当前选中的资源（类型 + 主键必须同生同灭）
///
/// 容器 id / 镜像 key / 网络 id / 卷名 / 分组键；`key` 为空 = 尚未选中。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Selection {
    pub kind: SelKind,
    pub key: String,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.key.is_empty()
    }
}
