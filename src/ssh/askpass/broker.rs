use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use crate::ssh::prompt::PromptAnswer;

use super::prompt_view::{prompt_class, prompt_view};
use super::{AskpassRequest, AskpassResponse, ENV_MODE, ENV_SOCKET, ENV_TOKEN};

struct Session {
    host_id: String,
    host_label: String,
    allow_ui: bool,
    /// 本次连接内用户输入过、但尚未确认认证成功的凭据。
    /// 连接成功后才提交到 host 缓存；失败/取消直接丢弃，输错密码可以再次提示。
    answers: HashMap<String, String>,
}

struct Broker {
    socket: PathBuf,
    helper: PathBuf,
    sessions: Mutex<HashMap<String, Session>>,
    cache: Mutex<HashMap<String, HashMap<String, String>>>,
}

static BROKER: OnceLock<Arc<Broker>> = OnceLock::new();

/// 启动 broker（由 `main` 在 i18n / AppState 就绪后调用一次）。
pub fn init() -> Result<(), String> {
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
        sessions: Mutex::new(HashMap::new()),
        cache: Mutex::new(HashMap::new()),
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

        match crate::ssh::prompt::ask(prompt_view(&host_label, prompt))? {
            PromptAnswer::Secret(secret) => {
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
            _ => Err("authentication cancelled or timed out".to_string()),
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
    fn session_answers_are_committed_only_on_success() {
        let broker = Broker {
            socket: PathBuf::from("/tmp/askpass-test.sock"),
            helper: PathBuf::from("/tmp/askpass-test-helper"),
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
