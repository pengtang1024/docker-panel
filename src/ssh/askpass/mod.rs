//! SSH 交互认证的 askpass helper + broker。
//!
//! - 应用主进程启动 broker：在 `$XDG_RUNTIME_DIR/docker-panel/askpass-<pid>.sock`
//!   监听（目录 0700、socket 0600），给每次连接注册随机 token；
//! - 需要认证的 `ssh` 子进程带 `SSH_ASKPASS=<本可执行文件>`、`SSH_ASKPASS_REQUIRE=force`
//!   与 token/socket 环境变量；
//! - ssh 触发 askpass 时，本可执行文件在 `main` 最前面识别 `DP_ASKPASS_MODE`，
//!   以辅助进程模式把 prompt 发给 broker，broker 用应用内弹窗向用户要密码/口令/OTP；
//! - 凭据默认只在内存（按主机 + prompt 分类，OTP 不缓存），不写磁盘、不进日志。
//!
//! 这个模块只处理 Unix 域套接字；项目本身已限定 Unix 环境。
//!
//! 按职责拆分：`helper` 是辅助进程侧协议，`broker` 是服务端与会话注册，
//! `prompt_view` 负责 prompt 分类与弹窗文案。

use std::time::Duration;

use serde::{Deserialize, Serialize};

mod broker;
mod helper;
mod prompt_view;

pub use broker::{
    clear_host_credentials, commit_session, discard_session, init, register_session, AskpassSession,
};
pub use helper::helper_main;

/// 辅助进程模式开关；只有 ssh 子进程的 env 里会出现。
pub const ENV_MODE: &str = "DP_ASKPASS_MODE";
pub const ENV_SOCKET: &str = "DP_ASKPASS_SOCKET";
pub const ENV_TOKEN: &str = "DP_ASKPASS_TOKEN";

const PROMPT_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Serialize, Deserialize)]
pub(super) struct AskpassRequest {
    pub(super) token: String,
    pub(super) prompt: String,
}

#[derive(Serialize, Deserialize)]
pub(super) struct AskpassResponse {
    pub(super) ok: bool,
    pub(super) secret: Option<String>,
    pub(super) error: Option<String>,
}
