//! 主机配置与连接注册表。
//!
//! 设计要点：
//! - **本地主机**只是 kind = `local` 的一个普通条目；
//! - **SSH 主机**走 bollard 的 ssh 传输（内部 `docker system dial-stdio`），
//!   不依赖本地端口转发（远端 sshd 常禁用 StreamLocalForwarding）；
//! - 配置不保存任何密码/口令，只保存目标、端口、可选私钥路径和远程 socket；
//! - 持久化到 `~/.config/docker-panel/hosts.json`，原子写、字段级校验。
//!
//! 按职责拆分：`config` 只描述配置与校验，`registry` 是内存状态，
//! `connect` 负责建连与探测，`store` 负责读写 `hosts.json`。

mod config;
mod connect;
mod registry;
mod ssh_config;
mod ssh_probe;
mod store;

#[cfg(test)]
mod tests;

pub use config::{new_host_id, HostConfig, HostKind, SshConfig};
pub use connect::{connect_runtime, probe};
pub use registry::{HostRegistry, HostStatus};
// 弹窗目前只用到 discover_aliases；ssh_config_path 是约定的默认路径入口，
// 接入前先允许未使用，避免 dead_code 噪声。
#[allow(unused_imports)]
pub use ssh_config::{config_path as ssh_config_path, discover_aliases};
// 主机接入 UI 后由弹窗调用：probe_ssh 做预检，resolve_ssh 解析 ssh -G 生效值。
#[allow(unused_imports)]
pub use ssh_probe::{
    probe as probe_ssh, resolve as resolve_ssh, ProbeFailure, ProbeStage, RemoteInfo, ResolvedSsh,
};
