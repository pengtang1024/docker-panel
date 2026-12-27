//! SFTP worker 命令处理：浏览/传输/目录操作的执行与状态回传。

use std::path::Path;

use russh_sftp::client::SftpSession;
use tokio::runtime::Runtime;

use crate::i18n::t;

use super::manager::{self, Command};
use super::transfer;
use super::util::{join_remote, local_destination, parent_remote, send_progress};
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
            Command::Upload {
                host,
                local,
                show_hidden,
            } => {
                self.show_hidden = show_hidden;
                if let Err(error) = self.ensure(&host) {
                    self.fail(error);
                    return;
                }
                let local = local.trim().to_string();
                if local.is_empty() {
                    self.fail(t("Enter a local path first"));
                    return;
                }
                let source = Path::new(&local);
                if source.is_dir() {
                    self.fail(t("Only files can be transferred"));
                    return;
                }
                let Some(name) = source.file_name().map(|n| n.to_string_lossy().to_string()) else {
                    self.fail(t("Enter a local path first"));
                    return;
                };
                let remote = join_remote(&self.cwd, &name);
                self.busy(&format!("{}: {name}", t("Uploading...")));
                manager::take_cancel();
                let tx = self.tx.clone();
                let path = self.cwd.clone();
                let status = format!("{}: {name}", t("Uploading..."));
                let result = self
                    .conn
                    .as_ref()
                    .map(|conn| {
                        self.rt.block_on(transfer::upload(
                            &conn.session,
                            &local,
                            &remote,
                            |percent| {
                                send_progress(&tx, &path, &status, percent);
                            },
                        ))
                    })
                    .unwrap_or_else(|| Err(t("SFTP is not connected")));
                self.finish(result);
            }
            Command::Download {
                host,
                name,
                local_dir,
                show_hidden,
            } => {
                self.show_hidden = show_hidden;
                if let Err(error) = self.ensure(&host) {
                    self.fail(error);
                    return;
                }
                let target = match local_destination(local_dir.trim(), &name) {
                    Ok(target) => target,
                    Err(error) => {
                        self.fail(error);
                        return;
                    }
                };
                let remote = join_remote(&self.cwd, &name);
                self.busy(&format!("{}: {name}", t("Downloading...")));
                manager::take_cancel();
                let tx = self.tx.clone();
                let path = self.cwd.clone();
                let status = format!("{}: {name}", t("Downloading..."));
                let result = self
                    .conn
                    .as_ref()
                    .map(|conn| {
                        self.rt.block_on(transfer::download(
                            &conn.session,
                            &remote,
                            &target,
                            |percent| {
                                send_progress(&tx, &path, &status, percent);
                            },
                        ))
                    })
                    .unwrap_or_else(|| Err(t("SFTP is not connected")));
                self.finish(result);
            }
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

    pub(super) fn finish(&mut self, result: Result<u64, String>) {
        match result {
            Ok(_) => self.finish_unit(Ok(())),
            Err(error) => {
                let path = self.cwd.clone();
                if self.list(&path, &error, None).is_err() {
                    self.fail(error);
                }
            }
        }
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
}
