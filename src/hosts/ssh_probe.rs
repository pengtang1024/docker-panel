//! SSH 预检：解析 `ssh -G` 的生效值，并做一次「SSH + 远端 docker info」探测。
//!
//! 纯逻辑模块，不接 UI、不存状态：
//! - [`resolve`] 执行 `ssh -G <alias>`，交给 [`parse_ssh_g`] 解析；
//! - [`probe`] 用 [`probe_args`] 构造 argv，带超时执行后交给 [`classify`] 归因。
//!
//! 外部命令一律用参数数组直传（禁止拼 shell）；[`ProbeFailure::summary`] 是英文
//! msgid，由 UI 侧用 `i18n::t` 翻译。

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// `detail` 最多保留的字符数。
const DETAIL_MAX: usize = 160;
/// 远端 docker info 的输出格式：版本|运行中|总数。
const INFO_FORMAT: &str = "{{.ServerVersion}}|{{.ContainersRunning}}|{{.Containers}}";

const INVALID_TARGET: &str = "Invalid SSH target";
const INVALID_SOCKET: &str = "Invalid Docker socket";
const INVALID_IDENTITY: &str = "Invalid private key path";
const HOST_UNREACHABLE: &str = "Host unreachable";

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

/// 同步执行 `ssh -G <alias>`；调用方负责 spawn_blocking。
// 预检 API 由主机接入 UI 调用，本模块先落地、暂未接线。
#[allow(dead_code)]
pub fn resolve(alias: &str) -> Result<ResolvedSsh, String> {
    resolve_with_config(alias, None)
}

/// 同 [`resolve`]，但可指定 per-host ssh config（`-F`），用于展示生效值。
pub fn resolve_with_config(
    alias: &str,
    config_file: Option<&std::path::Path>,
) -> Result<ResolvedSsh, String> {
    resolve_with_config_port(alias, config_file, None)
}

/// 同 [`resolve_with_config`]，可额外指定命令行端口（用于 ProxyJump 跳板机解析）。
pub fn resolve_with_config_port(
    alias: &str,
    config_file: Option<&std::path::Path>,
    port: Option<u16>,
) -> Result<ResolvedSsh, String> {
    validate_alias(alias)?;
    let mut command = Command::new("ssh");
    if let Some(config_file) = config_file {
        command.arg("-F").arg(config_file);
    }
    if let Some(port) = port {
        command.arg("-p").arg(port.to_string());
    }
    let output = command
        .arg("-G")
        .arg(alias)
        .stdin(Stdio::null())
        .output()
        .map_err(|err| format!("Failed to run ssh: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = last_line(&stderr);
        return Err(if detail.is_empty() {
            "ssh -G failed".to_string()
        } else {
            format!("ssh -G failed: {detail}")
        });
    }
    Ok(parse_ssh_g(&String::from_utf8_lossy(&output.stdout), alias))
}

/// 纯解析，便于单测。
pub fn parse_ssh_g(output: &str, alias: &str) -> ResolvedSsh {
    let mut resolved = ResolvedSsh {
        alias: alias.to_string(),
        hostname: alias.to_string(),
        port: 22,
        ..ResolvedSsh::default()
    };
    for line in output.lines() {
        let line = line.trim_start();
        let Some((key, value)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let value = value.trim();
        match key.to_ascii_lowercase().as_str() {
            "hostname" if !value.is_empty() => resolved.hostname = value.to_string(),
            "user" if !value.is_empty() => resolved.user = value.to_string(),
            // 解析失败（或缺失）回落 22。
            "port" => resolved.port = value.parse().unwrap_or(22),
            // 可能出现多次：取第一次非空值。
            "identityfile" if resolved.identity_file.is_empty() => {
                resolved.identity_file = value.to_string()
            }
            "proxyjump" => resolved.proxy_jump = value.to_string(),
            "userknownhostsfile" => {
                for path in value.split_whitespace() {
                    if !path.eq_ignore_ascii_case("none") && path != "/dev/null" {
                        resolved.user_known_hosts.push(path.to_string());
                    }
                }
            }
            "globalknownhostsfile" => {
                for path in value.split_whitespace() {
                    if !path.eq_ignore_ascii_case("none") && path != "/dev/null" {
                        resolved.global_known_hosts.push(path.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    resolved
}

/// 同步执行 SSH 预检 + 远端 docker info；调用方负责 spawn_blocking。
#[allow(dead_code)]
pub fn probe(alias: &str, socket: &str) -> Result<RemoteInfo, ProbeFailure> {
    probe_with_identity(alias, socket, "")
}

/// 同 [`probe`]，但显式带一个私钥（`-i ... -o IdentitiesOnly=yes`）；
/// 用于自动发现里按 `<IP>_*` 匹配到的私钥。
pub fn probe_with_identity(
    alias: &str,
    socket: &str,
    identity_file: &str,
) -> Result<RemoteInfo, ProbeFailure> {
    /// 单次探测的墙钟上限（SSH 握手 + 远端 docker info）。
    const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
    /// 子进程存活轮询间隔。
    const POLL_INTERVAL: Duration = Duration::from_millis(100);

    let args = probe_args_with_identity(alias, socket, identity_file)?;
    let mut child = Command::new("ssh")
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| ssh_failure(format!("Failed to run ssh: {err}")))?;
    let deadline = Instant::now() + PROBE_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(POLL_INTERVAL),
            Ok(None) => {
                // 超时：杀掉并回收，绝不无限阻塞。
                let _ = child.kill();
                let _ = child.wait();
                return Err(ssh_failure(format!(
                    "ssh probe timed out after {}s",
                    PROBE_TIMEOUT.as_secs()
                )));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ssh_failure(format!("Failed to wait for ssh: {err}")));
            }
        }
    }
    let output = child
        .wait_with_output()
        .map_err(|err| ssh_failure(format!("Failed to read ssh output: {err}")))?;
    // 被信号终止时没有退出码；按 ssh 的通用失败码 255 归入 Ssh 阶段。
    let code = output.status.code().unwrap_or(255);
    classify(
        code,
        &String::from_utf8_lossy(&output.stdout),
        &String::from_utf8_lossy(&output.stderr),
    )
}

/// 参数校验 + 构造 ssh argv（不执行），便于单测。
#[cfg(test)]
pub fn probe_args(alias: &str, socket: &str) -> Result<Vec<String>, ProbeFailure> {
    probe_args_with_identity(alias, socket, "")
}

/// 同 [`probe_args`]，可选附加私钥参数。
fn probe_args_with_identity(
    alias: &str,
    socket: &str,
    identity_file: &str,
) -> Result<Vec<String>, ProbeFailure> {
    validate_alias(alias).map_err(|_| invalid_target(alias))?;
    validate_socket(socket).map_err(|reason| ProbeFailure {
        stage: ProbeStage::Ssh,
        summary: INVALID_SOCKET,
        detail: truncate(&format!("{reason}: {socket}")),
    })?;
    let identity_file = identity_file.trim();
    if !identity_file.is_empty()
        && (identity_file.starts_with('-') || identity_file.chars().any(char::is_control))
    {
        return Err(ProbeFailure {
            stage: ProbeStage::Ssh,
            summary: INVALID_IDENTITY,
            detail: truncate(identity_file),
        });
    }
    // 全部固定选项：无交互（BatchMode / 0 次口令提示）、严格 known_hosts、
    // 5s 连接超时、不用连接复用（避免后台探测共享主连接）。
    let mut args = Vec::with_capacity(22);
    for option in [
        "BatchMode=yes",
        "StrictHostKeyChecking=yes",
        "ConnectTimeout=5",
        "ControlMaster=no",
        "ControlPath=none",
        "NumberOfPasswordPrompts=0",
    ] {
        args.push("-o".to_string());
        args.push(option.to_string());
    }
    if !identity_file.is_empty() {
        args.push("-i".to_string());
        args.push(identity_file.to_string());
        args.push("-o".to_string());
        args.push("IdentitiesOnly=yes".to_string());
    }
    args.push(alias.to_string());
    // 远端命令同样按 argv 直传：socket 只在 DOCKER_HOST 的值里，且已过白名单。
    args.push("env".to_string());
    args.push(format!("DOCKER_HOST=unix://{socket}"));
    args.push("docker".to_string());
    args.push("info".to_string());
    args.push("--format".to_string());
    // ssh 把远端命令参数用空格拼成一行交给远端 shell，格式串里的 `|` 若不加引号
    // 会被当成管道：docker 只看到第一段、后两段当作命令执行 → 每条探测都 127。
    args.push(format!("'{INFO_FORMAT}'"));
    Ok(args)
}

/// 退出码 / stdout / stderr → 结果或归因，纯函数。
pub fn classify(code: i32, stdout: &str, stderr: &str) -> Result<RemoteInfo, ProbeFailure> {
    let detail = truncate(last_line(stderr));
    if code == 0 {
        return parse_info(stdout).ok_or(ProbeFailure {
            stage: ProbeStage::App,
            summary: "Unexpected docker info output",
            detail,
        });
    }
    // 顺序敏感：更具体的归因（host key / docker 权限）先于通用模式。
    let err = stderr.to_ascii_lowercase();
    let (stage, summary) = if err.contains("host key verification failed")
        || err.contains("remote host identification has changed")
    {
        (ProbeStage::HostKey, "Host key not trusted")
    } else if err.contains("docker") && err.contains("permission denied") {
        (
            ProbeStage::Permission,
            "Permission denied on the Docker socket",
        )
    } else if err.contains("permission denied")
        || err.contains("no supported authentication methods")
        || err.contains("agent refused")
    {
        (ProbeStage::Auth, "Authentication failed")
    } else if [
        "could not resolve hostname",
        "connection refused",
        "connection timed out",
        "no route to host",
        "network is unreachable",
        "connection reset",
    ]
    .iter()
    .any(|needle| err.contains(needle))
    {
        (ProbeStage::Ssh, HOST_UNREACHABLE)
    } else if err.contains("docker: not found")
        || err.contains("docker: command not found")
        || err.contains("executable file not found")
    {
        (ProbeStage::DockerCli, "Remote docker CLI not found")
    } else if err.contains("cannot connect to the docker daemon")
        || err.contains("is the docker daemon running")
        || err.contains("no such file or directory")
    {
        (ProbeStage::Socket, "Docker socket unavailable")
    } else if code == 255 {
        (ProbeStage::Ssh, HOST_UNREACHABLE)
    } else {
        (ProbeStage::App, "Application connection failed")
    };
    Err(ProbeFailure {
        stage,
        summary,
        detail,
    })
}

/// alias 只作为 ssh 的位置参数：非空、不以 `-` 开头、不含空白或控制字符。
fn validate_alias(alias: &str) -> Result<(), String> {
    if alias.is_empty() || alias.starts_with('-') {
        return Err(INVALID_TARGET.to_string());
    }
    if alias.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(INVALID_TARGET.to_string());
    }
    Ok(())
}

/// socket 会被远端 shell 解释：只允许绝对路径 + `[A-Za-z0-9/._-]`。
fn validate_socket(socket: &str) -> Result<(), String> {
    if !socket.starts_with('/') {
        return Err("socket must be an absolute path".to_string());
    }
    if !socket
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
    {
        return Err("socket contains characters outside [A-Za-z0-9/._-]".to_string());
    }
    Ok(())
}

fn invalid_target(alias: &str) -> ProbeFailure {
    ProbeFailure {
        stage: ProbeStage::Ssh,
        summary: INVALID_TARGET,
        detail: truncate(alias),
    }
}

/// 进程级失败（起不来 / 超时 / 读不到输出）统一归入 Ssh 阶段。
#[allow(dead_code)]
fn ssh_failure(detail: String) -> ProbeFailure {
    ProbeFailure {
        stage: ProbeStage::Ssh,
        summary: HOST_UNREACHABLE,
        detail: truncate(&detail),
    }
}

/// 解析 `version|running|total`：必须恰好三段，计数可解析，版本非空。
fn parse_info(stdout: &str) -> Option<RemoteInfo> {
    let line = stdout
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    let mut parts = line.split('|');
    let version = parts.next()?.trim();
    let running = parts.next()?.trim().parse().ok()?;
    let total = parts.next()?.trim().parse().ok()?;
    if version.is_empty() || parts.next().is_some() {
        return None;
    }
    Some(RemoteInfo {
        version: version.to_string(),
        running,
        total,
    })
}

/// 最后一条非空行（去掉首尾空白）。
fn last_line(text: &str) -> &str {
    text.lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
}

/// 按字符截断，保证不切断 UTF-8。
fn truncate(text: &str) -> String {
    text.chars().take(DETAIL_MAX).collect()
}

#[cfg(test)]
#[path = "ssh_probe_tests.rs"]
mod tests;
