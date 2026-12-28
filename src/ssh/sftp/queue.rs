//! SFTP 传输队列（共享内存队列；worker 串行消费）。

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use crate::hosts::HostConfig;
use crate::i18n::t;
use crate::models::SftpJobInfo;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum JobKind {
    Upload,
    Download,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JobState {
    Queued,
    Running,
    Done,
    Error,
    Cancelled,
}

#[derive(Clone)]
pub(super) struct Job {
    pub id: u64,
    pub host: HostConfig,
    pub kind: JobKind,
    /// 上传：本地路径；下载：未使用（保留为空）。
    pub local: String,
    /// 远端目录（上传目标 / 下载来源父目录）。
    pub remote_dir: String,
    /// 上传：本地 basename；下载：远端文件名。
    pub name: String,
    pub cancel: Arc<AtomicBool>,
    state: JobState,
    progress: i32,
    message: String,
}

struct Queue {
    jobs: Vec<Job>,
    next_id: u64,
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue {
    jobs: Vec::new(),
    next_id: 1,
});

fn with_queue<T>(f: impl FnOnce(&mut Queue) -> T) -> Option<T> {
    let mut queue = crate::lock::acquire(&QUEUE, "sftp queue")?;
    Some(f(&mut queue))
}

pub(super) fn enqueue_upload(host: HostConfig, local: String, remote_dir: String) -> u64 {
    let name = std::path::Path::new(&local)
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| local.clone());
    push(JobKind::Upload, host, local, remote_dir, name)
}

pub(super) fn enqueue_download(
    host: HostConfig,
    name: String,
    remote_dir: String,
    local_dir: String,
) -> u64 {
    push(JobKind::Download, host, local_dir, remote_dir, name)
}

fn push(kind: JobKind, host: HostConfig, local: String, remote_dir: String, name: String) -> u64 {
    let mut id = 0;
    let _ = with_queue(|queue| {
        id = queue.next_id;
        queue.next_id += 1;
        while queue.jobs.len() >= 60 {
            if let Some(index) = queue.jobs.iter().position(|job| {
                matches!(
                    job.state,
                    JobState::Done | JobState::Error | JobState::Cancelled
                )
            }) {
                queue.jobs.remove(index);
            } else {
                break;
            }
        }
        queue.jobs.push(Job {
            id,
            host,
            kind,
            local,
            remote_dir,
            name: name.clone(),
            cancel: Arc::new(AtomicBool::new(false)),
            state: JobState::Queued,
            progress: 0,
            message: String::new(),
        });
    });
    id
}

pub(super) fn pop_next() -> Option<Job> {
    with_queue(|queue| {
        let index = queue
            .jobs
            .iter()
            .position(|job| job.state == JobState::Queued)?;
        queue.jobs[index].state = JobState::Running;
        queue.jobs[index].progress = 0;
        Some(queue.jobs[index].clone())
    })
    .flatten()
}

pub(super) fn set_progress(id: u64, progress: i32) {
    let _ = with_queue(|queue| {
        if let Some(job) = queue.jobs.iter_mut().find(|job| job.id == id) {
            if job.state == JobState::Running {
                job.progress = progress.clamp(0, 100);
            }
        }
    });
}

pub(super) fn finish_done(id: u64) {
    finish(id, JobState::Done, String::new());
}

pub(super) fn finish_error(id: u64, message: impl Into<String>) {
    finish(id, JobState::Error, message.into());
}

pub(super) fn finish_cancelled(id: u64) {
    finish(id, JobState::Cancelled, String::new());
}

fn finish(id: u64, state: JobState, message: String) {
    let _ = with_queue(|queue| {
        if let Some(job) = queue.jobs.iter_mut().find(|job| job.id == id) {
            job.state = state;
            job.message = message;
            if state == JobState::Done {
                job.progress = 100;
            }
        }
    });
}

pub(super) fn cancel(id: u64) {
    let _ = with_queue(|queue| {
        if let Some(job) = queue.jobs.iter_mut().find(|job| job.id == id) {
            match job.state {
                JobState::Queued => {
                    job.state = JobState::Cancelled;
                    job.message.clear();
                }
                JobState::Running => job.cancel.store(true, std::sync::atomic::Ordering::Relaxed),
                _ => {}
            }
        }
    });
}

pub(super) fn cancel_running() {
    let _ = with_queue(|queue| {
        for job in queue.jobs.iter_mut() {
            if job.state == JobState::Running {
                job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
    });
}

pub(super) fn clear_finished() {
    let _ = with_queue(|queue| {
        queue
            .jobs
            .retain(|job| matches!(job.state, JobState::Queued | JobState::Running));
    });
}

pub(super) fn snapshot() -> Vec<SftpJobInfo> {
    with_queue(|queue| {
        queue
            .jobs
            .iter()
            .map(|job| {
                let state = match job.state {
                    JobState::Queued => t("Queued"),
                    JobState::Running => t("Running"),
                    JobState::Done => t("Done"),
                    JobState::Cancelled => t("Cancelled"),
                    JobState::Error => {
                        if job.message.is_empty() {
                            t("Failed")
                        } else {
                            format!("{}: {}", t("Failed"), job.message)
                        }
                    }
                };
                SftpJobInfo {
                    id: job.id,
                    label: if job.kind == JobKind::Upload {
                        format!("↑ {}", job.name)
                    } else {
                        format!("↓ {}", job.name)
                    },
                    state,
                    progress: job.progress,
                    cancellable: matches!(job.state, JobState::Queued | JobState::Running),
                }
            })
            .collect()
    })
    .unwrap_or_default()
}
