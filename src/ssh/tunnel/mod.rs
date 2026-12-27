//! SSH 端口转发 / 隧道（四期）：规则持久化 + ssh -N 进程管理。

mod manager;
mod process;
mod rules;
mod worker;

pub use manager::{delete, init, open, save, start, stop, SaveForm};
