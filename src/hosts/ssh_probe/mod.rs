//! SSH 预检：解析 `ssh -G` 的生效值，并做一次「SSH + 远端 docker info」探测。
//!
//! 纯逻辑模块，不接 UI、不存状态：
//! - [`resolve`] 执行 `ssh -G <alias>`，交给 [`parse_ssh_g`] 解析；
//! - [`probe`] 用 [`probe_args`] 构造 argv，带超时执行后交给 [`classify`] 归因。
//!
//! 外部命令一律用参数数组直传（禁止拼 shell）；[`ProbeFailure::summary`] 是英文
//! msgid，由 UI 侧用 `i18n::t` 翻译。

mod classify;
mod helpers;
mod probe;
mod resolve;
mod types;

#[allow(unused_imports)]
pub use classify::classify;
#[cfg(test)]
pub use probe::probe_args;
#[cfg(test)]
use probe::probe_args_with_identity;
pub use probe::{probe, probe_with_identity};
#[allow(unused_imports)]
pub use resolve::parse_ssh_g;
pub use resolve::{resolve, resolve_with_config, resolve_with_config_port};
pub use types::{ProbeFailure, ProbeStage, RemoteInfo, ResolvedSsh};

#[cfg(test)]
#[path = "../ssh_probe_tests.rs"]
mod tests;
