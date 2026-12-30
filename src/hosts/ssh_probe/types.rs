//! 探测数据类型与内部常量（错误 msgid、docker info 输出格式）。

/// `detail` 最多保留的字符数。
pub(super) const DETAIL_MAX: usize = 160;
/// 远端 docker info 的输出格式：版本|运行中|总数。
pub(super) const INFO_FORMAT: &str = "{{.ServerVersion}}|{{.ContainersRunning}}|{{.Containers}}";

pub(super) const INVALID_TARGET: &str = "Invalid SSH target";
pub(super) const INVALID_SOCKET: &str = "Invalid Docker socket";
pub(super) const INVALID_IDENTITY: &str = "Invalid private key path";
pub(super) const HOST_UNREACHABLE: &str = "Host unreachable";

/// `ssh -G <alias>` 解析出的生效连接参数。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResolvedSsh {
    pub alias: String,
    pub hostname: String,
    pub user: String,
    pub port: u16,
    pub identity_file: String,
    pub proxy_jump: String,
    /// `ssh -G` 生效的用户 known_hosts 文件（`none`/`/dev/null` 已忽略）。
    pub user_known_hosts: Vec<String>,
    /// 系统级 known_hosts 文件（只读校验用）。
    pub global_known_hosts: Vec<String>,
}

impl ResolvedSsh {
    /// `user@hostname:port`（端口 22 也显示，便于用户确认连的是哪台）。
    #[allow(dead_code)]
    pub fn target(&self) -> String {
        format!("{}@{}:{}", self.user, self.hostname, self.port)
    }

    /// ProxyJump 展示值：空 / "none" → 空串。
    #[allow(dead_code)]
    pub fn proxy(&self) -> String {
        let jump = self.proxy_jump.trim();
        if jump.is_empty() || jump.eq_ignore_ascii_case("none") {
            String::new()
        } else {
            jump.to_string()
        }
    }
}

/// 远端 docker info 的结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteInfo {
    pub version: String,
    pub running: i32,
    pub total: i32,
}

/// 失败阶段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeStage {
    Ssh,
    Auth,
    HostKey,
    DockerCli,
    Socket,
    Permission,
    App,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProbeFailure {
    pub stage: ProbeStage,
    /// 英文 msgid（UI 用 i18n::t 翻译）。
    pub summary: &'static str,
    /// 原始 stderr 最后一行（截断 ≤160 字符，可能为空）。
    pub detail: String,
}
