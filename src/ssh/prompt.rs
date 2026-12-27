//! SSH 交互提示的通用前端调度。
//!
//! 同一套应用内弹窗承载：
//! - askpass：密码 / 私钥口令 / 2FA 输入（`PromptAnswer::Secret`）
//! - 主机密钥确认：只看指纹，点确认/取消（`PromptAnswer::Confirmed/Cancelled`）
//!
//! 调用方在阻塞线程里 `ask()`，UI 回调通过 `answer_*` 回传并关闭弹窗。
//! 同一时刻只允许一个提示；后台任务不得在没有用户授权的情况下调用 `ask`。

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use crate::models::{Msg, SshPromptView};

const PROMPT_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug)]
pub enum PromptAnswer {
    Secret(String),
    Confirmed,
    Cancelled,
}

struct Pending {
    id: u64,
    answer: mpsc::SyncSender<PromptAnswer>,
}

static TX: OnceLock<mpsc::Sender<Msg>> = OnceLock::new();
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// 由 `main` 在 AppState 创建后调用一次。
pub fn init(tx: mpsc::Sender<Msg>) {
    let _ = TX.set(tx);
}

/// 显示提示并阻塞等待用户操作（超时 120s）。
pub fn ask(view: SshPromptView) -> Result<PromptAnswer, String> {
    let tx = TX
        .get()
        .ok_or_else(|| "prompt UI is not initialized".to_string())?;
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (answer_tx, answer_rx) = mpsc::sync_channel::<PromptAnswer>(1);
    {
        let Some(mut pending) = crate::lock::acquire(&PENDING, "prompt pending") else {
            return Err("prompt state unavailable".to_string());
        };
        if pending.is_some() {
            return Err("another prompt is already open".to_string());
        }
        *pending = Some(Pending {
            id,
            answer: answer_tx,
        });
    }
    let _ = tx.send(Msg::SshPrompt(Some(view)));
    match answer_rx.recv_timeout(PROMPT_TIMEOUT) {
        Ok(answer) => Ok(answer),
        Err(_) => {
            if let Some(mut pending) = crate::lock::acquire(&PENDING, "prompt pending") {
                if pending.as_ref().is_some_and(|pending| pending.id == id) {
                    *pending = None;
                }
            }
            if let Some(tx) = TX.get() {
                let _ = tx.send(Msg::SshPrompt(None));
            }
            Err("prompt cancelled or timed out".to_string())
        }
    }
}

/// UI 回调：提交密码 / 口令 / 验证码。
pub fn answer_secret(value: String) {
    answer(PromptAnswer::Secret(value));
}

/// UI 回调：确认（主机密钥信任 / 替换）。
pub fn answer_confirm() {
    answer(PromptAnswer::Confirmed);
}

/// UI 回调：取消。
pub fn answer_cancel() {
    answer(PromptAnswer::Cancelled);
}

fn answer(answer: PromptAnswer) {
    let pending = {
        let Some(mut pending) = crate::lock::acquire(&PENDING, "prompt pending") else {
            return;
        };
        pending.take()
    };
    if let Some(pending) = pending {
        let _ = pending.answer.send(answer);
        if let Some(tx) = TX.get() {
            let _ = tx.send(Msg::SshPrompt(None));
        }
    }
}
