//! SSH 全能力的运行器层。
//!
//! 当前先落地「连接档案 → ssh config 片段」生成与生效值解析的基础；
//! askpass / 主机密钥 / 终端 / SFTP / 隧道按阶段接入。

pub mod askpass;
pub mod config;
mod host_keys;
mod jump;
pub mod known_hosts;
pub mod prompt;
pub mod sftp;
pub mod terminal;
pub mod tunnel;
