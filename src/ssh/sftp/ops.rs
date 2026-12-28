//! SFTP worker 命令处理：浏览/传输/目录操作的执行与状态回传。

use std::sync::atomic::Ordering;

use russh_sftp::client::SftpSession;
use tokio::runtime::Runtime;

use crate::i18n::t;
use crate::models::Msg;

use super::manager::Command;
use super::queue::{self, JobKind};
use super::transfer;
use super::util::{join_remote, local_destination, parent_remote};
use super::worker::Worker;

impl Worker {
    pub(super) fn handle(&mut self, command: Command) {
        match command {
            Command::Open(host) => match self.ensure(&host) {
                Ok(new) => {
                    if let Err(error) = self.list(".", "", new.then(|| self.local_home.clone())) {
                        self.fail(error);
                    }
                }
                Err(error) => self.fail(error),
            },
            Command::List {
                host,
                path,
                show_hidden,
            } => {
                self.show_hidden = show_hidden;
                if let Err(error) = self.ensure(&host).and_then(|_| self.list(&path, "", None)) {
                    self.fail(error);
                }
            }
            Command::Enter {
                host,
                name,
                show_hidden,
            } => {
                self.show_hidden = show_hidden;
                if let Err(error) = self.ensure(&host) {
                    self.fail(error);
                    return;
                }
                let target = join_remote(&self.cwd, &name);
                if let Err(error) = self.list(&target, "", None) {
                    self.fail(error);
                }
            }
            Command::Up { host, show_hidden } => {
                self.show_hidden = show_hidden;
                if let Err(error) = self.ensure(&host) {
                    self.fail(error);
                    return;
                }
                let parent = parent_remote(&self.cwd);
                if let Err(error) = self.list(&parent, "", None) {
                    self.fail(error);
                }
            }
            Command::ToggleHidden { host, show_hidden } => {
                self.show_hidden = show_hidden;
                if let Err(error) = self.ensure(&host) {
                    self.fail(error);
                    return;
                }
                let path = self.cwd.clone();
                if let Err(error) = self.list(&path, "", None) {
                    self.fail(error);
                }
            }
            Command::Kick => self.process_queue(),
            Command::Mkdir {
                host,
                name,
                show_hidden,
            } => {
                self.show_hidden = show_hidden;
                if let Err(error) = self.ensure(&host) {
                    self.fail(error);
                    return;
                }
                let name = name.trim().to_string();
                if name.is_empty() || name.contains('/') {
                    self.fail(t("Enter a name first"));
                    return;
                }
                let path = join_remote(&self.cwd, &name);
                let result = self.with_session(|session, rt| {
                    rt.block_on(session.create_dir(path.as_str()))
                        .map(|_| ())
                        .map_err(|e| format!("{e}"))
                });
                self.finish_unit(result);
            }
            Command::Rename {
                host,
                name,
                new_name,
                show_hidden,
            } => {
                self.show_hidden = show_hidden;
                if let Err(error) = self.ensure(&host) {
                    self.fail(error);
                    return;
                }
                let new_name = new_name.trim().to_string();
                if new_name.is_empty() || new_name.contains('/') {
                    self.fail(t("Enter a name first"));
                    return;
                }
                let old = join_remote(&self.cwd, &name);
                let new = join_remote(&self.cwd, &new_name);
                let result = self.with_session(|session, rt| {
                    rt.block_on(session.rename(old.as_str(), new.as_str()))
                        .map(|_| ())
                        .map_err(|e| format!("{e}"))
                });
                self.finish_unit(result);
            }
            Command::Remove { host, name, is_dir } => {
                if let Err(error) = self.ensure(&host) {
                    self.fail(error);
                    return;
                }
                let path = join_remote(&self.cwd, &name);
                let result = self.with_session(|session, rt| {
                    if is_dir {
                        rt.block_on(session.remove_dir(path.as_str()))
                    } else {
                        rt.block_on(session.remove_file(path.as_str()))
                    }
                    .map_err(|e| format!("{e}"))
                });
                self.finish_unit(result);
            }
            Command::Chmod {
                host,
                name,
                mode,
                show_hidden,
            } => {
                self.show_hidden = show_hidden;
                if let Err(error) = self.ensure(&host) {
                    self.fail(error);
                    return;
                }
                let path = join_remote(&self.cwd, &name);
                let result = self.with_session(|session, rt| {
                    let mut metadata = rt
                        .block_on(session.metadata(path.as_str()))
                        .map_err(|e| format!("{e}"))?;
                    metadata.permissions =
                        Some((metadata.permissions.unwrap_or(0) & !0o7777) | (mode & 0o7777));
                    rt.block_on(session.set_metadata(path.as_str(), metadata))
                        .map_err(|e| format!("{e}"))
                });
                self.finish_unit(result);
            }
        }
    }

    pub(super) fn with_session<T>(
        &self,
        f: impl FnOnce(&SftpSession, &Runtime) -> Result<T, String>,
    ) -> Result<T, String> {
        let Some(conn) = self.conn.as_ref() else {
            return Err(t("SFTP is not connected"));
        };
        f(&conn.session, &self.rt)
    }

    pub(super) fn finish_unit(&mut self, result: Result<(), String>) {
        match result {
            Ok(()) => {
                let path = self.cwd.clone();
                if let Err(error) = self.list(&path, &t("Done"), None) {
                    self.fail(error);
                }
            }
            Err(error) => {
                let path = self.cwd.clone();
                if self.list(&path, &error, None).is_err() {
                    self.fail(error);
                }
            }
        }
    }

    pub(super) fn process_queue(&mut self) {
        while let Some(job) = queue::pop_next() {
            self.send_jobs();
            self.run_job(&job);
            self.send_jobs();
        }
        let path = self.cwd.clone();
        let _ = self.list(&path, "", None);
    }

    fn run_job(&mut self, job: &queue::Job) {
        if let Err(error) = self.ensure(&job.host) {
            queue::finish_error(job.id, error);
            return;
        }
        let label = if job.kind == JobKind::Upload {
            format!("{}: {}", t("Uploading..."), job.name)
        } else {
            format!("{}: {}", t("Downloading..."), job.name)
        };
        self.busy(&label);
        let remote = join_remote(&job.remote_dir, &job.name);
        let id = job.id;
        let cancel = job.cancel.clone();
        let tx = self.tx.clone();
        let mut progress = move |percent: i32| {
            queue::set_progress(id, percent);
            let _ = tx.send(Msg::SftpJobs(queue::snapshot()));
        };
        let Some(conn) = self.conn.as_ref() else {
            queue::finish_error(job.id, t("SFTP is not connected"));
            return;
        };
        let result = match job.kind {
            JobKind::Upload => self.rt.block_on(transfer::upload_entry(
                &conn.session,
                &job.local,
                &remote,
                &cancel,
                &mut progress,
            )),
            JobKind::Download => {
                let target = match local_destination(job.local.trim(), &job.name) {
                    Ok(target) => target,
                    Err(error) => {
                        queue::finish_error(job.id, error);
                        return;
                    }
                };
                self.rt.block_on(transfer::download_entry(
                    &conn.session,
                    &remote,
                    &target,
                    &cancel,
                    &mut progress,
                ))
            }
        };
        match result {
            Ok(_) => queue::finish_done(job.id),
            Err(error) => {
                if job.cancel.load(Ordering::Relaxed) {
                    queue::finish_cancelled(job.id);
                } else {
                    queue::finish_error(job.id, error);
                }
            }
        }
    }
}
