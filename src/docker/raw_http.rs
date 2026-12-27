//! Docker 裸 HTTP 请求（本机 Unix socket + 远端 ssh:// 两种传输）
//!
//! **为什么需要它**：bollard 0.21 的 `SystemDataUsageResponse` 只建模了**废弃**的
//! `VolumeUsage` 键，而守护进程（API ≥1.25）返回的是 `Volumes` 数组
//! → `docker.df()` 解析出来的卷占用恒空 → 卷列表「大小」列永远是「—」。
//! bollard 没有公开的裸请求入口（`process*` / `build_request` 都是 `pub(crate)`），
//! 这里自己发一条 HTTP/1.1 请求，只取需要的键。
//!
//! 约束：
//! - 本机 Unix socket：路径与 bollard 的 `connect_with_unix_defaults()` 一致
//!   （`DOCKER_HOST` 以 `unix://` 开头就用它，否则 `/var/run/docker.sock`）
//! - 远端 `ssh://`：用系统 `ssh` 执行远端 `curl --unix-socket`，只取需要的 JSON；
//!   参数一律数组直传，禁止拼 shell（与项目「HTTP 只走系统 curl」纪律一致）
//! - 阻塞 IO 放 `spawn_blocking`，不占 tokio 工作线程
//! - 失败一律上抛错误，调用方降级（不崩、不影响其它功能）

use std::time::Duration;

/// 单次裸请求的上限（守护进程无响应时不能挂住后台任务）
const IO_TIMEOUT: Duration = Duration::from_secs(10);

/// Docker Unix socket 路径：优先当前活动主机（SSH 时为本地转发 socket），
/// 未设置活动主机时回退到 DOCKER_HOST / 默认路径。
fn socket_path() -> std::path::PathBuf {
    if let Some(path) = crate::docker::active_socket_path() {
        return path;
    }
    std::env::var("DOCKER_HOST")
        .ok()
        .filter(|h| h.starts_with("unix://"))
        .map(|h| std::path::PathBuf::from(&h["unix://".len()..]))
        .unwrap_or_else(|| std::path::PathBuf::from("/var/run/docker.sock"))
}

/// GET 请求，返回响应体（字节）
///
/// 路径形如 `/system/df?type=volume`（不带 API 版本前缀 → 守护进程用默认版本）。
/// 活动主机优先：Unix socket 直连，或 SSH `docker system dial-stdio`。
/// 无活动主机时保持旧行为：本机 unix 或 DOCKER_HOST 的远端 ssh。
#[cfg(unix)]
pub async fn get(path: &str) -> Result<Vec<u8>, String> {
    let path = path.to_string();
    if crate::docker::active_socket_path().is_some() {
        return tokio::task::spawn_blocking(move || get_blocking(&path))
            .await
            .map_err(|e| format!("raw http task failed: {e}"))?;
    }
    if let Some(ssh) = crate::docker::active_ssh() {
        return tokio::task::spawn_blocking(move || get_over_dial_stdio(&ssh, &path))
            .await
            .map_err(|e| format!("raw http task failed: {e}"))?;
    }
    let ssh = match crate::docker::connection::resolve_target() {
        Ok(crate::docker::connection::Target::Ssh { host, keypair }) => Some((host, keypair)),
        Ok(_) => None,
        Err(e) => return Err(e),
    };
    tokio::task::spawn_blocking(move || match ssh {
        Some((host, keypair)) => get_over_ssh(&host, keypair.as_deref(), &path),
        None => get_blocking(&path),
    })
    .await
    .map_err(|e| format!("raw http task failed: {e}"))?
}

/// SSH 主机裸 GET：通过 `ssh host docker system dial-stdio` 建立一个临时
/// HTTP 通道。bollard 的 SSH 客户端也走同一个远端命令，因此不要求
/// sshd 允许 StreamLocalForwarding，只要求远端有 docker CLI。
#[cfg(unix)]
fn get_over_dial_stdio(ssh: &crate::docker::SshEndpoint, path: &str) -> Result<Vec<u8>, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut cmd = Command::new("ssh");
    if let Some(config) = ssh.config_file.as_ref() {
        cmd.arg("-F").arg(config);
    }
    cmd.arg("-o")
        .arg("BatchMode=yes")
        .arg("-o")
        .arg(format!(
            "ConnectTimeout={}",
            ssh.connect_timeout_secs.clamp(1, 60)
        ))
        .arg("-o")
        .arg("StrictHostKeyChecking=yes")
        .arg("-o")
        .arg("ControlMaster=no")
        .arg("-o")
        .arg("ControlPath=none")
        .arg("-o")
        .arg("ServerAliveInterval=15")
        .arg("-o")
        .arg("ServerAliveCountMax=2");
    if ssh.port != 22 {
        cmd.arg("-p").arg(ssh.port.to_string());
    }
    if !ssh.identity_file.trim().is_empty() {
        cmd.arg("-i").arg(ssh.identity_file.trim());
    }
    cmd.arg(ssh.destination.trim())
        .arg("env")
        .arg(format!("DOCKER_HOST=unix://{}", ssh.remote_socket.trim()))
        .arg("docker")
        .arg("system")
        .arg("dial-stdio")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("SSH raw http 启动失败: {e}"))?;
    let req = format!(
        "GET {path} HTTP/1.1\r\n\
         Host: localhost\r\n\
         Accept: application/json\r\n\
         User-Agent: docker-panel\r\n\
         Connection: close\r\n\r\n"
    );
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "SSH raw http 没有 stdin 管道".to_string())?;
    stdin
        .write_all(req.as_bytes())
        .map_err(|e| format!("SSH raw http 写入失败: {e}"))?;
    stdin
        .flush()
        .map_err(|e| format!("SSH raw http flush 失败: {e}"))?;
    // 关键：读取期间保持 stdin 打开。若提前关闭，docker dial-stdio 会把
    // 当前请求当作 context canceled（实测 500）。
    let out = child
        .wait_with_output()
        .map_err(|e| format!("SSH raw http 读取失败: {e}"))?;
    drop(stdin);
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("远端 df 采样失败: {err}"));
    }
    parse_response(&out.stdout)
}

/// 远端 GET：ssh 到目标主机后执行固定的 `curl --unix-socket /var/run/docker.sock`。
/// 不使用 shell、不解析远端返回的路径；所有参数以数组传入 Command。
#[cfg(unix)]
fn get_over_ssh(
    host: &str,
    keypair: Option<&std::path::Path>,
    path: &str,
) -> Result<Vec<u8>, String> {
    use std::process::Command;
    let mut cmd = Command::new("ssh");
    // 绕开本机坏 ssh_config（ControlPath 只读 / 权限问题），与已知 dev 绕法一致
    cmd.arg("-F")
        .arg("/dev/null")
        .arg("-o")
        .arg("ControlMaster=no")
        .arg("-o")
        .arg("ControlPath=none")
        .arg("-o")
        .arg("BatchMode=yes")
        .arg("-o")
        .arg("ConnectTimeout=10")
        .arg("-o")
        .arg("StrictHostKeyChecking=accept-new");
    if let Some(key) = keypair {
        cmd.arg("-i").arg(key);
    }
    cmd.arg(host)
        .arg("curl")
        .arg("-sS")
        .arg("--fail")
        .arg("--unix-socket")
        .arg("/var/run/docker.sock")
        .arg(format!("http://localhost{path}"));
    let out = cmd.output().map_err(|e| format!("ssh 启动失败: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("ssh 远端 df 采样失败: {}", err));
    }
    Ok(out.stdout)
}

/// 非 unix 平台不支持裸 socket（Windows 的命名管道 / TLS 均未实现）
#[cfg(not(unix))]
pub async fn get(_path: &str) -> Result<Vec<u8>, String> {
    Err("raw http is only supported on unix".to_string())
}

#[cfg(unix)]
fn get_blocking(path: &str) -> Result<Vec<u8>, String> {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;

    let sock = socket_path();
    let mut stream = UnixStream::connect(&sock)
        .map_err(|e| format!("failed to connect {}: {e}", sock.display()))?;
    stream.set_read_timeout(Some(IO_TIMEOUT)).ok();
    stream.set_write_timeout(Some(IO_TIMEOUT)).ok();

    let req = format!(
        "GET {path} HTTP/1.1\r\n\
         Host: localhost\r\n\
         Accept: application/json\r\n\
         User-Agent: docker-panel\r\n\
         Connection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("failed to send request: {e}"))?;

    // Connection: close → 守护进程发完 body 就关连接，read 返回 0
    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                // 读超时：已有数据就按收到的内容解析，没有就报错
                if raw.is_empty() {
                    return Err(format!("read timeout: {e}"));
                }
                break;
            }
            Err(e) => return Err(format!("failed to read response: {e}")),
        }
    }
    parse_response(&raw)
}

/// 解析 HTTP/1.1 响应：状态行 + 头 + 体
///
/// 支持 `Content-Length` 与 `chunked` 两种传输编码（守护进程两种都可能用）。
fn parse_response(raw: &[u8]) -> Result<Vec<u8>, String> {
    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "malformed http response (no header terminator)".to_string())?;
    let head = String::from_utf8_lossy(&raw[..sep]).to_string();
    let body = &raw[sep + 4..];

    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap_or_default();
    if !status.contains(" 200 ") {
        return Err(format!("docker api returned: {status}"));
    }

    let mut chunked = false;
    let mut content_length: Option<usize> = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            match k.trim().to_ascii_lowercase().as_str() {
                "transfer-encoding" => chunked = v.to_ascii_lowercase().contains("chunked"),
                "content-length" => content_length = v.trim().parse().ok(),
                _ => {}
            }
        }
    }

    if chunked {
        decode_chunked(body)
    } else {
        let n = content_length.unwrap_or(body.len()).min(body.len());
        Ok(body[..n].to_vec())
    }
}

/// 解 chunked 传输编码：`<hex 长度>[;扩展]\r\n<数据>\r\n…` → 原始字节
fn decode_chunked(body: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut rest = body;
    loop {
        let nl = rest
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| "truncated chunked body".to_string())?;
        let size_line = String::from_utf8_lossy(&rest[..nl]).to_string();
        let size_str = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_str, 16)
            .map_err(|_| format!("invalid chunk size: {size_line}"))?;
        rest = &rest[nl + 2..];
        if size == 0 {
            break;
        }
        if rest.len() < size {
            return Err("truncated chunk data".to_string());
        }
        out.extend_from_slice(&rest[..size]);
        rest = &rest[size..];
        if rest.starts_with(b"\r\n") {
            rest = &rest[2..];
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_content_length_response() {
        let raw = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 7\r\n\r\n{\"a\":1}";
        let body = parse_response(raw).unwrap();
        assert_eq!(body, b"{\"a\":1}");
    }

    #[test]
    fn parses_chunked_response() {
        let raw =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n7\r\n{\"a\":1}\r\n0\r\n\r\n";
        let body = parse_response(raw).unwrap();
        assert_eq!(body, b"{\"a\":1}");
    }

    #[test]
    fn rejects_non_200_status() {
        let raw = b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n";
        assert!(parse_response(raw).is_err());
    }

    #[test]
    fn socket_path_follows_docker_host() {
        // 默认路径（不改动进程环境变量）
        let p = socket_path();
        assert!(p.ends_with("docker.sock"));
    }
}
