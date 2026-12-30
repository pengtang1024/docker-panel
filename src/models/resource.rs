//! 容器 / 镜像 / 网络 / 卷的数据模型（列表行与详情面板共用）。

/// 容器信息（表格一行的数据）
#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct ContainerInfo {
    /// 完整容器 ID
    pub id: String,
    /// 容器名称（去掉开头的 /）
    pub name: String,
    /// 使用的镜像名称（含 tag）
    pub image: String,
    /// 使用的镜像 ID（sha256:...，用于统计镜像关联容器数）
    pub image_id: String,
    /// 运行状态：running / exited / paused ...
    pub state: String,
    /// Docker 原始状态描述（如 "Up 2 hours"）
    pub status: String,
    /// 创建时间（unix 秒）
    pub created: i64,
    /// 端口映射文本
    pub ports: String,
    /// CPU 使用率（%）
    pub cpu_percent: f64,
    /// 内存使用量（字节）
    pub mem_usage: u64,
    /// 内存上限（字节）
    pub mem_limit: u64,
    /// 容器可写层占用（字节）：来自低频 `/system/df?type=container`，
    /// 列表接口不带 `size=1`（要遍历文件系统，且删除中的容器会 404）
    pub size_rw: u64,
    /// 台账「磁盘」列的显示与排序值（字节）= 镜像大小 + 可写层 + 挂载具名卷。
    ///
    /// 只算可写层会得到 8K / 4K 这种「看起来像坏了」的数字（无状态容器基本
    /// 不写可写层）；镜像被多个容器共享时这里各算一遍，与 `docker ps -s` 的
    /// `virtual` 列同口径——行是「这个容器占了多少」，不是全局去重账。
    pub disk_used: u64,
    /// 网络接收（字节）
    pub net_rx: u64,
    /// 网络发送（字节）
    pub net_tx: u64,
    /// compose 项目名（label `com.docker.compose.project`，非 compose 启动为 None）
    pub compose_project: Option<String>,
    /// compose 服务名（label `com.docker.compose.service`）
    pub compose_service: Option<String>,
    /// 容器连接的网络名列表（从 ContainerSummary.NetworkSettings.Networks 提取）
    pub networks: Vec<String>,
    /// 挂载的具名卷（`Mounts[].Name`）——磁盘占用要把卷的占用算进来
    pub volumes: Vec<String>,
}

impl ContainerInfo {
    /// 是否正在运行
    pub fn is_running(&self) -> bool {
        self.state == "running"
    }

    /// 短 ID（前 12 位）
    pub fn short_id(&self) -> &str {
        let len = self.id.len().min(12);
        &self.id[..len]
    }

    /// 是否「需关注」：非正常退出 / 挂死 / 暂停 / 反复重启
    ///
    /// 判定依据只用 `list_containers` 就有的字段（state + status 文本），
    /// 不额外发 inspect 请求——43 个容器逐个 inspect 的代价无法接受。
    /// Docker 的 status 形如 "Exited (137) 5 minutes ago"，退出码非 0 即异常。
    pub fn needs_attention(&self) -> bool {
        match self.state.as_str() {
            "dead" | "paused" | "restarting" | "removing" => true,
            "exited" => {
                let code = self
                    .status
                    .strip_prefix("Exited (")
                    .and_then(|s| s.split(')').next())
                    .and_then(|s| s.trim().parse::<i32>().ok());
                matches!(code, Some(c) if c != 0)
            }
            _ => false,
        }
    }
}

/// 镜像信息（卡片一行的数据）
#[derive(Debug, Clone)]
pub struct ImageInfo {
    /// 镜像 ID
    pub id: String,
    /// 镜像仓库名（无 tag 时为 `<none>`）
    pub name: String,
    /// 全部 tag（卡片多 tag 芯片：取每个 repo_tag 的最后一个 ':' 之后部分）
    pub tags: Vec<String>,
    /// 镜像大小（字节）
    pub size: i64,
    /// 创建时间（unix 秒）
    pub created: i64,
    /// 关联容器数量
    pub containers: i64,
    /// 是否为悬空镜像（dangling）
    pub dangling: bool,
}

impl ImageInfo {
    /// 短 ID（前 12 位）
    pub fn short_id(&self) -> &str {
        let len = self.id.len().min(12);
        &self.id[..len]
    }
}

/// inspect_container 结果的精简版本——只取 UI 详情面板需要的字段
#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct ContainerDetail {
    pub id: String,
    pub name: String,
    pub image: String,
    pub image_id: String,
    pub created: String,
    pub state: String,
    pub status: String,
    pub pid: i64,
    pub exit_code: i64,
    /// 重启次数（inspect.restart_count）
    pub restarts: i64,
    pub started_at: String,
    pub finished_at: String,
    pub ports: Vec<String>,
    pub mounts: Vec<String>,
    pub env: Vec<String>,
    pub labels: Vec<(String, String)>,
    pub command: String,
    pub working_dir: String,
    pub entrypoint: String,
    pub restart_policy: String,
    pub log_path: String,
    pub network_mode: String,
    pub networks: Vec<String>,
}

/// 网络列表简化视图（网络卡片 / 详情用）
#[derive(Debug, Clone)]
pub struct NetworkInfo {
    pub id: String,
    pub short_id: String,
    pub name: String,
    pub driver: String,
    pub scope: String,
    /// 第一个 IPAM 子网（无则为空）
    pub subnet: String,
    /// 第一个 IPAM 网关（无则为空）
    pub gateway: String,
    /// 是否 Docker 内置网络（bridge / host / none）
    pub builtin: bool,
}

/// 卷列表简化视图（卷卡片 / 详情用）
#[derive(Debug, Clone)]
pub struct VolumeInfo {
    pub name: String,
    pub driver: String,
    pub mountpoint: String,
    /// 创建时间（Docker 原始 RFC3339 文本，未启用 time/chrono feature 时为字符串）
    pub created: String,
    /// 是否匿名卷（64 位小写十六进制名启发式判定）
    pub anonymous: bool,
}

/// inspect_image 结果的精简版本——只取 UI 镜像详情面板需要的字段
#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct ImageDetail {
    pub id: String,
    pub short_id: String,
    pub repo_tags: String, // join(", ") 后的 "name:tag, name2:tag2"
    pub repo_digests: String,
    pub created: String,
    pub author: String,
    pub size: String, // 格式化后的大小
    /// 层数（RootFS.Layers.len()）
    pub layers: usize,
    pub os: String,
    pub architecture: String,
    pub entrypoint: String,
    pub cmd: String,
    pub working_dir: String,
    pub labels: String,        // join("\n") 多行 key=value
    pub env: String,           // join("\n") 多行 KEY=VALUE
    pub exposed_ports: String, // join(", ")
    pub volumes: String,       // join(", ")
}
