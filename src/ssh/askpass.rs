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

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::models::{Msg, SshPromptView};

/// 辅助进程模式开关；只有 ssh 子进程的 env 里会出现。
pub const ENV_MODE: &str = "DP_ASKPASS_MODE";
pub const ENV_SOCKET: &str = "DP_ASKPASS_SOCKET";
pub const ENV_TOKEN: &str = "DP_ASKPASS_TOKEN";

const PROMPT_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Serialize, Deserialize)]
struct AskpassRequest {
    token: String,
    prompt: String,
}

#[derive(Serialize, Deserialize)]
struct AskpassResponse {
    ok: bool,
    secret: Option<String>,
    error: Option<String>,
}

struct Session {
    host_id: String,
    host_label: String,
    allow_ui: bool,
    /// 本次连接内用户输入过、但尚未确认认证成功的凭据。
    /// 连接成功后才提交到 host 缓存；失败/取消直接丢弃，输错密码可以再次提示。
    answers: HashMap<String, String>,
}

struct PendingPrompt {
    id: u64,
    answer: mpsc::SyncSender<Option<String>>,
}

struct Broker {
    socket: PathBuf,
    helper: PathBuf,
    tx: mpsc::Sender<Msg>,
    sessions: Mutex<HashMap<String, Session>>,
    cache: Mutex<HashMap<String, HashMap<String, String>>>,
    pending: Mutex<Option<PendingPrompt>>,
    next_id: AtomicU64,
}

static BROKER: OnceLock<Arc<Broker>> = OnceLock::new();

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

/// 启动 broker（由 `main` 在 i18n / AppState 就绪后调用一次）。
pub fn init(tx: mpsc::Sender<Msg>) -> Result<(), String> {
    if BROKER.get().is_some() {
        return Ok(());
    }
    let helper = std::env::current_exe().map_err(|e| format!("resolve askpass helper: {e}"))?;
    let base = match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir).join("docker-panel"),
        _ => std::env::temp_dir().join(format!("docker-panel-{}", std::process::id())),
    };
    std::fs::create_dir_all(&base).map_err(|e| format!("create askpass runtime dir: {e}"))?;
    let _ = std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700));
    let socket = base.join(format!("askpass-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket).map_err(|e| format!("bind askpass socket: {e}"))?;
    let _ = std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600));

    let broker = Arc::new(Broker {
        socket,
        helper,
        tx,
        sessions: Mutex::new(HashMap::new()),
        cache: Mutex::new(HashMap::new()),
        pending: Mutex::new(None),
        next_id: AtomicU64::new(1),
    });
    if BROKER.set(broker.clone()).is_err() {
        return Ok(());
    }
    std::thread::Builder::new()
        .name("askpass-broker".into())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let broker = broker.clone();
                let _ = std::thread::Builder::new()
                    .name("askpass-request".into())
                    .spawn(move || serve(stream, &broker));
            }
        })
        .map_err(|e| format!("spawn askpass broker: {e}"))?;
    Ok(())
}

/// 为一次连接注册 askpass token，返回需要注入 `ssh` 的环境变量。
///
/// `allow_ui = false` 时只允许使用本会话已缓存的凭据（后台探测不弹窗）。
pub fn register_session(host_id: &str, host_label: &str, allow_ui: bool) -> Option<AskpassSession> {
    let broker = BROKER.get()?.clone();
    let token = random_token();
    {
        let mut sessions = crate::lock::acquire(&broker.sessions, "askpass sessions")?;
        sessions.insert(
            token.clone(),
            Session {
                host_id: host_id.to_string(),
                host_label: host_label.to_string(),
                allow_ui,
                answers: HashMap::new(),
            },
        );
    }
    let helper = broker.helper.to_string_lossy().into_owned();
    let socket = broker.socket.to_string_lossy().into_owned();
    let envs = vec![
        ("SSH_ASKPASS".to_string(), helper),
        ("SSH_ASKPASS_REQUIRE".to_string(), "force".to_string()),
        (ENV_MODE.to_string(), "1".to_string()),
        (ENV_SOCKET.to_string(), socket),
        (ENV_TOKEN.to_string(), token.clone()),
    ];
    Some(AskpassSession { token, envs })
}

/// 一次连接尝试对应的 askpass 会话。
pub struct AskpassSession {
    pub token: String,
    pub envs: Vec<(String, String)>,
}

/// UI 回调：提交当前提示的输入，或取消（`None`）。
pub fn answer_current(secret: Option<String>) {
    let Some(broker) = BROKER.get() else {
        return;
    };
    let pending = {
        let Some(mut pending) = crate::lock::acquire(&broker.pending, "askpass pending") else {
            return;
        };
        pending.take()
    };
    if let Some(pending) = pending {
        let _ = pending.answer.send(secret);
        let _ = broker.tx.send(Msg::SshPrompt(None));
    }
}

/// 删除某主机的会话凭据（删除/重置主机时调用；token 保留到进程退出）。
pub fn clear_host_credentials(host_id: &str) {
    let Some(broker) = BROKER.get() else {
        return;
    };
    if let Some(mut cache) = crate::lock::acquire(&broker.cache, "askpass cache") {
        cache.remove(host_id);
    }
    if let Some(mut sessions) = crate::lock::acquire(&broker.sessions, "askpass sessions") {
        for session in sessions.values_mut() {
            if session.host_id == host_id {
                session.answers.clear();
            }
        }
    }
}

/// 连接与 Docker 探测成功后调用：把本次输入的口令提升为会话级缓存。
pub fn commit_session(token: &str) {
    if let Some(broker) = BROKER.get() {
        broker.commit_session(token);
    }
}

/// 连接失败或用户取消后调用：丢弃本次尚未确认的输入。
pub fn discard_session(token: &str) {
    if let Some(broker) = BROKER.get() {
        broker.discard_session(token);
    }
}

fn serve(stream: UnixStream, broker: &Arc<Broker>) {
    let response = (|| -> Result<String, String> {
        let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
        let mut line = String::new();
        reader.read_line(&mut line).map_err(|e| e.to_string())?;
        let request: AskpassRequest =
            serde_json::from_str(line.trim()).map_err(|e| format!("bad askpass request: {e}"))?;
        broker.resolve(&request.token, &request.prompt)
    })();
    let payload = match response {
        Ok(secret) => AskpassResponse {
            ok: true,
            secret: Some(secret),
            error: None,
        },
        Err(error) => AskpassResponse {
            ok: false,
            secret: None,
            error: Some(error),
        },
    };
    let Ok(text) = serde_json::to_string(&payload) else {
        return;
    };
    let mut writer = stream;
    let _ = writeln!(writer, "{text}");
    let _ = writer.flush();
}

impl Broker {
    fn resolve(&self, token: &str, prompt: &str) -> Result<String, String> {
        let (host_id, host_label, allow_ui) = {
            let sessions =
                crate::lock::acquire(&self.sessions, "askpass sessions").ok_or("state busy")?;
            let Some(session) = sessions.get(token) else {
                return Err("unknown askpass token".to_string());
            };
            (
                session.host_id.clone(),
                session.host_label.clone(),
                session.allow_ui,
            )
        };
        let (prompt_key, cacheable) = prompt_class(prompt);
        if let Some(cache) = crate::lock::acquire(&self.cache, "askpass cache") {
            if let Some(secret) = cache
                .get(&host_id)
                .and_then(|entries| entries.get(&prompt_key))
            {
                return Ok(secret.clone());
            }
        }
        if !allow_ui {
            return Err("authentication required".to_string());
        }

        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (answer_tx, answer_rx) = mpsc::sync_channel::<Option<String>>(1);
        {
            let Some(mut pending) = crate::lock::acquire(&self.pending, "askpass pending") else {
                return Err("state busy".to_string());
            };
            if pending.is_some() {
                return Err("another authentication prompt is already open".to_string());
            }
            *pending = Some(PendingPrompt {
                id,
                answer: answer_tx,
            });
        }
        let view = prompt_view(&host_label, prompt);
        let _ = self.tx.send(Msg::SshPrompt(Some(view)));
        let answer = answer_rx.recv_timeout(PROMPT_TIMEOUT);
        match answer {
            Ok(Some(secret)) => {
                if cacheable {
                    if let Some(mut sessions) =
                        crate::lock::acquire(&self.sessions, "askpass sessions")
                    {
                        if let Some(session) = sessions.get_mut(token) {
                            session.answers.insert(prompt_key, secret.clone());
                        }
                    }
                }
                Ok(secret)
            }
            _ => {
                if let Some(mut pending) = crate::lock::acquire(&self.pending, "askpass pending") {
                    if pending.as_ref().is_some_and(|pending| pending.id == id) {
                        *pending = None;
                    }
                }
                let _ = self.tx.send(Msg::SshPrompt(None));
                Err("authentication cancelled or timed out".to_string())
            }
        }
    }

    fn commit_session(&self, token: &str) {
        let Some((host_id, answers)) = crate::lock::acquire(&self.sessions, "askpass sessions")
            .and_then(|mut sessions| {
                sessions.get_mut(token).map(|session| {
                    (
                        session.host_id.clone(),
                        std::mem::take(&mut session.answers),
                    )
                })
            })
        else {
            return;
        };
        if answers.is_empty() {
            return;
        }
        if let Some(mut cache) = crate::lock::acquire(&self.cache, "askpass cache") {
            cache.entry(host_id).or_default().extend(answers);
        }
    }

    fn discard_session(&self, token: &str) {
        if let Some(mut sessions) = crate::lock::acquire(&self.sessions, "askpass sessions") {
            if let Some(session) = sessions.get_mut(token) {
                session.answers.clear();
            }
        }
    }
}

fn prompt_view(host_label: &str, prompt: &str) -> SshPromptView {
    let lower = prompt.to_ascii_lowercase();
    let input_label = if lower.contains("passphrase") {
        crate::i18n::t("Key passphrase")
    } else if is_otp_prompt(&lower) {
        crate::i18n::t("Verification code")
    } else {
        crate::i18n::t("Password")
    };
    let message = if host_label.trim().is_empty() {
        prompt.to_string()
    } else {
        format!("{} · {}", host_label.trim(), prompt)
    };
    SshPromptView {
        title: crate::i18n::t("Authentication required"),
        message,
        detail: String::new(),
        input_label,
        confirm_label: crate::i18n::t("Connect"),
        cancel_label: crate::i18n::t("Cancel"),
        show_input: true,
        mask_input: true,
    }
}

fn is_otp_prompt(lower: &str) -> bool {
    [
        "verification code",
        "one-time",
        "one time",
        "otp",
        "challenge",
        "passcode",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// prompt 缓存分类：密码/口令可按主机缓存（仅会话内），OTP/验证码不缓存。
fn prompt_class(prompt: &str) -> (String, bool) {
    let lower = prompt.trim().to_ascii_lowercase();
    if is_otp_prompt(&lower) {
        return (format!("otp:{lower}"), false);
    }
    let cacheable = true;
    (lower, cacheable)
}

fn random_token() -> String {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    if let Ok(mut file) = std::fs::File::open("/dev/urandom") {
        let _ = file.read_exact(&mut bytes);
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_otp_prompts_as_non_cacheable() {
        let (key, cacheable) = prompt_class("Verification code:");
        assert!(key.starts_with("otp:"));
        assert!(!cacheable);
        let (_, cacheable) = prompt_class("deploy@host's password:");
        assert!(cacheable);
    }

    #[test]
    fn prompt_view_uses_host_and_prompt() {
        let view = prompt_view("Prod", "deploy@host's password:");
        assert!(view.show_input);
        assert!(view.mask_input);
        assert!(view.message.contains("Prod"));
        assert!(view.message.contains("password"));
    }

    #[test]
    fn session_answers_are_committed_only_on_success() {
        let (tx, _rx) = mpsc::channel();
        let broker = Broker {
            socket: PathBuf::from("/tmp/askpass-test.sock"),
            helper: PathBuf::from("/tmp/askpass-test-helper"),
            tx,
            sessions: Mutex::new(HashMap::from([(
                "tok".to_string(),
                Session {
                    host_id: "host".to_string(),
                    host_label: "host".to_string(),
                    allow_ui: true,
                    answers: HashMap::from([("password".to_string(), "p@ss".to_string())]),
                },
            )])),
            cache: Mutex::new(HashMap::new()),
            pending: Mutex::new(None),
            next_id: AtomicU64::new(1),
        };
        broker.discard_session("tok");
        assert!(broker.sessions.lock().unwrap()["tok"].answers.is_empty());
        broker
            .sessions
            .lock()
            .unwrap()
            .get_mut("tok")
            .unwrap()
            .answers
            .insert("password".to_string(), "p@ss".to_string());
        broker.commit_session("tok");
        let cache = broker.cache.lock().unwrap();
        assert_eq!(
            cache.get("host").and_then(|m| m.get("password")),
            Some(&"p@ss".to_string())
        );
    }
}
