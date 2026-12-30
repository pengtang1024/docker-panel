//! 资源列表排序状态（镜像 / 网络 / 卷）与容器台账排序字段。

/// 资源列表（镜像 / 网络 / 卷）的排序状态（**每个视图独立**）
///
/// 字段下标的含义随视图而定：
/// - 镜像：0=名称 1=大小 2=创建时间
/// - 网络：0=名称 1=driver 2=子网
/// - 卷：  0=名称 1=大小 2=挂载点
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResourceSort {
    /// 排序列下标
    pub field: u8,
    /// 是否降序
    pub desc: bool,
}

impl ResourceSort {
    /// 打包编码：低 3 位 = 列下标（掩码 `0b111`）
    pub const SORT_FIELD_MASK: i64 = 0b111;
    /// 打包编码：第 3 位 = 降序标记
    pub const SORT_DESC_BIT: i64 = 0b1000;
    /// 合法列下标上界（三个视图都是 0..=2）
    pub const SORT_FIELD_MAX: u8 = 2;

    /// 点表头：换列用新列（同方向规则与容器台账一致：默认降序），
    /// 同列重复点击则翻转方向。
    pub fn pick(&mut self, field: u8) {
        self.desc = self.field != field || !self.desc;
        self.field = field;
    }

    /// 打包成 UI 传值（低 3 位=列下标，第 3 位=降序标记）
    ///
    /// 解码在 Slint 侧 `ui/list-area.slint` 的 `SortCodec`：
    /// `Math.mod(v, 8)` 等价于 `SORT_FIELD_MASK`，`v >= 8` 等价于 `SORT_DESC_BIT`。
    /// 改编码必须两边同步。
    pub fn to_ui(self) -> i32 {
        self.field as i32
            + if self.desc {
                Self::SORT_DESC_BIT as i32
            } else {
                0
            }
    }

    /// 打包进配置文件（同 to_ui 的编码，见 `config::AppConfig::save`）
    pub fn to_config(self) -> i64 {
        self.to_ui() as i64
    }

    /// 配置值 → 排序状态（列下标越界 / 负数一律回落默认：0 列升序）
    pub fn from_config(v: i64) -> Self {
        if v < 0 {
            return Self::default();
        }
        let field = (v & Self::SORT_FIELD_MASK) as u8;
        if field > Self::SORT_FIELD_MAX {
            return Self::default();
        }
        Self {
            field,
            desc: v & Self::SORT_DESC_BIT != 0,
        }
    }
}

/// 容器列表排序字段——点击表头切换
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortField {
    #[default]
    /// 按 compose_project → compose_service 分组排序（默认）
    Group,
    /// 按名称
    Name,
    /// 按运行状态（running 在前）
    Status,
    /// 按 CPU 使用率
    Cpu,
    /// 按内存使用
    Mem,
    /// 按磁盘读写总量
    Disk,
}

impl SortField {
    /// Slint UI 索引：0=Name 1=Cpu 2=Mem 3=Disk 4=Status（Group 归到 Name）
    pub fn to_ui_index(self) -> i64 {
        match self {
            SortField::Name | SortField::Group => 0,
            SortField::Cpu => 1,
            SortField::Mem => 2,
            SortField::Disk => 3,
            SortField::Status => 4,
        }
    }

    /// 配置文件索引：比 UI 多一个 -1=Group（首次启动的默认分组视图）
    pub fn to_config_index(self) -> i64 {
        match self {
            SortField::Group => -1,
            other => other.to_ui_index(),
        }
    }

    /// 配置索引 → 排序字段（-1=Group，越界回落 Group）
    pub fn from_config_index(i: i64) -> SortField {
        match i {
            -1 => SortField::Group,
            other => SortField::from_ui_index(other),
        }
    }

    /// UI 索引 → 排序字段（越界回落 Name）
    pub fn from_ui_index(i: i64) -> SortField {
        match i {
            1 => SortField::Cpu,
            2 => SortField::Mem,
            3 => SortField::Disk,
            4 => SortField::Status,
            _ => SortField::Name,
        }
    }
}
