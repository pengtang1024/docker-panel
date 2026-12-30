//! 更新相关的纯逻辑：版本比较 / 资产选择 / 校验和解析 / 更新说明截断。
//!
//! 本模块**不做任何 IO**（不联网、不读文件、不执行命令），所有分支都可以单测。
//! 环境探测与下载安装见 `install.rs`。

mod compare;
mod notes;
mod plan;
#[cfg(test)]
mod tests;

pub use compare::{is_newer, normalize_tag, parse_version};
pub use notes::{checksum_for, truncate_notes};
#[cfg(test)]
pub use plan::select_asset;
pub use plan::{plan_install, target_arch};
