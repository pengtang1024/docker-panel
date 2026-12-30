use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use super::{AskpassRequest, AskpassResponse, ENV_MODE, ENV_SOCKET, ENV_TOKEN, PROMPT_TIMEOUT};

/// `main` 最前面调用；识别辅助进程模式后处理 prompt 并以退出码结束。
pub fn helper_main() -> Option<i32> {
    std::env::var_os(ENV_MODE)?;
    Some(run_helper())
}

fn run_helper() -> i32 {
    let Ok(socket) = std::env::var(ENV_SOCKET) else {
        return 1;
    };
    let Ok(token) = std::env::var(ENV_TOKEN) else {
        return 1;
    };
    let prompt = std::env::args().nth(1).unwrap_or_default();
    let Ok(stream) = UnixStream::connect(socket) else {
        return 1;
    };
    let _ = stream.set_read_timeout(Some(PROMPT_TIMEOUT + Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let request = AskpassRequest { token, prompt };
    let Ok(text) = serde_json::to_string(&request) else {
        return 1;
    };
    let mut writer = &stream;
    if writeln!(writer, "{text}").is_err() || writer.flush().is_err() {
        return 1;
    }
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return 1;
    }
    let Ok(response) = serde_json::from_str::<AskpassResponse>(line.trim()) else {
        return 1;
    };
    if !response.ok {
        return 1;
    }
    // OpenSSH 读取 askpass 输出的第一行；secret 本身不允许含换行（协议层限制）。
    println!("{}", response.secret.unwrap_or_default());
    0
}
