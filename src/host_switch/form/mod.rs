//! 主机弹窗表单：保存（新增 / 编辑）与「测试连接」。
//!
//! 表单在 Rust 侧是纯数据 `HostForm`，不直接依赖 Slint 生成类型；
//! SSH 目标先经 `parse_ssh_target` 归一（粘贴整条 ssh 命令也能用），
//! 校验失败只回写弹窗状态，不落盘、不影响已有主机。
//!
//! 按职责拆分：`normalize` 负责表单归一与默认值，`save` 负责保存，
//! `test` 负责连接测试与步骤链。

mod normalize;
mod save;
mod test;

pub use save::save_host;
pub use test::test_form;
