//! Out-of-process plugin IPC host over newline-delimited JSON stdio.
//!
//! Untrusted plugins run in isolated child processes with a sanitized
//! environment.  Every host call arrives as a [`PluginToHost::HostCall`] frame,
//! is executed on the main thread under the child's verified
//! [`PluginCaller::Plugin`], and answered with [`HostToPlugin::HostReply`].

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc as std_mpsc;

use serde::{Deserialize, Serialize};

use crate::extension::Capability;
use crate::plugin_host::{HostError, HostRequest, HostResponse, PluginCaller, PluginHost};
use crate::runtime::{BackgroundEvent, BackgroundHandle};

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PluginToHost {
    Hello {
        protocol_version: u32,
    },
    HostCall {
        id: u64,
        request: HostRequest,
    },
    CommandResult {
        id: u64,
        ok: bool,
        #[serde(default)]
        message: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostToPlugin {
    Welcome {
        protocol_version: u32,
        plugin: String,
        #[serde(
            serialize_with = "crate::plugin_host::capability_serde::serialize_vec",
            deserialize_with = "crate::plugin_host::capability_serde::deserialize_vec"
        )]
        capabilities: Vec<Capability>,
    },
    HostReply {
        id: u64,
        result: Result<HostResponse, HostError>,
    },
    InvokeCommand {
        id: u64,
        name: String,
        #[serde(default)]
        args: HashMap<String, String>,
    },
    DispatchEvent {
        name: String,
        payload: serde_json::Value,
    },
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum PluginIpcEvent {
    HostCall {
        plugin: String,
        id: u64,
        request: HostRequest,
    },
    CommandResult {
        plugin: String,
        id: u64,
        ok: bool,
        message: Option<String>,
    },
    ProtocolError {
        plugin: String,
        message: String,
    },
    Exited {
        plugin: String,
        exit_code: Option<i32>,
    },
}

struct WorkerHandle {
    tx: std_mpsc::Sender<HostToPlugin>,
}

/// Manages active out-of-process plugin workers.
#[derive(Default)]
pub struct PluginProcessHost {
    workers: HashMap<String, WorkerHandle>,
}

impl std::fmt::Debug for PluginProcessHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginProcessHost")
            .field("active_workers", &self.workers.len())
            .finish()
    }
}

impl PluginProcessHost {
    pub fn spawn(
        &mut self,
        plugin_name: String,
        command: &str,
        args: &[String],
        workdir: Option<&Path>,
        capabilities: Vec<Capability>,
        bg: &BackgroundHandle,
    ) -> Result<(), String> {
        if self.workers.contains_key(&plugin_name) {
            return Err(format!("plugin worker '{plugin_name}' is already running"));
        }

        let mut cmd = Command::new(command);
        cmd.args(args)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Ok(path) = std::env::var("PATH") {
            cmd.env("PATH", path);
        }
        if let Some(dir) = workdir {
            cmd.current_dir(dir);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to spawn plugin '{plugin_name}' ({command}): {e}"))?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| format!("plugin '{plugin_name}' stdin unavailable"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| format!("plugin '{plugin_name}' stdout unavailable"))?;

        let (tx, rx) = std_mpsc::channel::<HostToPlugin>();
        let _ = tx.send(HostToPlugin::Welcome {
            protocol_version: PROTOCOL_VERSION,
            plugin: plugin_name.clone(),
            capabilities,
        });

        bg.spawn_blocking(move || {
            while let Ok(msg) = rx.recv() {
                let is_shutdown = matches!(msg, HostToPlugin::Shutdown);
                let Ok(mut line) = serde_json::to_string(&msg) else {
                    continue;
                };
                line.push('\n');
                if stdin.write_all(line.as_bytes()).is_err() {
                    break;
                }
                let _ = stdin.flush();
                if is_shutdown {
                    break;
                }
            }
        });

        let event_tx = bg.sender.clone();
        let reader_name = plugin_name.clone();
        bg.spawn_blocking(move || {
            let mut reader = BufReader::new(stdout);
            let mut buf = Vec::with_capacity(1024);
            loop {
                buf.clear();
                match read_bounded_line(&mut reader, &mut buf, MAX_FRAME_BYTES) {
                    Ok(0) => break,
                    Ok(_) => {
                        let line = String::from_utf8_lossy(&buf);
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        match serde_json::from_str::<PluginToHost>(trimmed) {
                            Ok(PluginToHost::Hello { protocol_version }) => {
                                if protocol_version != PROTOCOL_VERSION {
                                    let _ = event_tx.send(BackgroundEvent::PluginIpc(
                                        PluginIpcEvent::ProtocolError {
                                            plugin: reader_name.clone(),
                                            message: format!(
                                                "unsupported protocol version {protocol_version}"
                                            ),
                                        },
                                    ));
                                    break;
                                }
                            }
                            Ok(PluginToHost::HostCall { id, request }) => {
                                let _ = event_tx.send(BackgroundEvent::PluginIpc(
                                    PluginIpcEvent::HostCall {
                                        plugin: reader_name.clone(),
                                        id,
                                        request,
                                    },
                                ));
                            }
                            Ok(PluginToHost::CommandResult { id, ok, message }) => {
                                let _ = event_tx.send(BackgroundEvent::PluginIpc(
                                    PluginIpcEvent::CommandResult {
                                        plugin: reader_name.clone(),
                                        id,
                                        ok,
                                        message,
                                    },
                                ));
                            }
                            Err(e) => {
                                let _ = event_tx.send(BackgroundEvent::PluginIpc(
                                    PluginIpcEvent::ProtocolError {
                                        plugin: reader_name.clone(),
                                        message: format!("malformed IPC frame: {e}"),
                                    },
                                ));
                            }
                        }
                    }
                    Err(e) => {
                        let _ = event_tx.send(BackgroundEvent::PluginIpc(
                            PluginIpcEvent::ProtocolError {
                                plugin: reader_name.clone(),
                                message: e,
                            },
                        ));
                        break;
                    }
                }
            }
            let exit_code = child.wait().ok().and_then(|s| s.code());
            let _ = event_tx.send(BackgroundEvent::PluginIpc(PluginIpcEvent::Exited {
                plugin: reader_name,
                exit_code,
            }));
        });

        self.workers.insert(plugin_name, WorkerHandle { tx });
        Ok(())
    }

    pub fn send_reply(
        &self,
        plugin: &str,
        id: u64,
        result: Result<HostResponse, HostError>,
    ) -> bool {
        self.workers
            .get(plugin)
            .is_some_and(|w| w.tx.send(HostToPlugin::HostReply { id, result }).is_ok())
    }

    pub fn invoke_command(
        &self,
        plugin: &str,
        id: u64,
        name: String,
        args: HashMap<String, String>,
    ) -> bool {
        self.workers.get(plugin).is_some_and(|w| {
            w.tx.send(HostToPlugin::InvokeCommand { id, name, args })
                .is_ok()
        })
    }

    pub fn dispatch_event(&self, plugin: &str, name: String, payload: serde_json::Value) -> bool {
        self.workers.get(plugin).is_some_and(|w| {
            w.tx.send(HostToPlugin::DispatchEvent { name, payload })
                .is_ok()
        })
    }

    pub fn stop(&mut self, plugin: &str) -> bool {
        if let Some(worker) = self.workers.remove(plugin) {
            let _ = worker.tx.send(HostToPlugin::Shutdown);
            true
        } else {
            false
        }
    }

    pub fn mark_exited(&mut self, plugin: &str) {
        self.workers.remove(plugin);
    }

    pub fn is_running(&self, plugin: &str) -> bool {
        self.workers.contains_key(plugin)
    }

    pub fn running_plugins(&self) -> Vec<String> {
        let mut names: Vec<String> = self.workers.keys().cloned().collect();
        names.sort();
        names
    }
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    buf: &mut Vec<u8>,
    max_bytes: usize,
) -> Result<usize, String> {
    let mut total = 0usize;
    loop {
        let available = reader
            .fill_buf()
            .map_err(|e| format!("IPC read error: {e}"))?;
        if available.is_empty() {
            return Ok(total);
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            if total + take > max_bytes {
                return Err(format!("IPC frame exceeded {max_bytes}-byte limit"));
            }
            buf.extend_from_slice(&available[..take]);
            reader.consume(take);
            return Ok(total + take);
        }
        let len = available.len();
        if total + len > max_bytes {
            return Err(format!("IPC frame exceeded {max_bytes}-byte limit"));
        }
        buf.extend_from_slice(available);
        reader.consume(len);
        total += len;
    }
}

/// Synchronously decode one NDJSON `PluginToHost` line, dispatch it through
/// `host` under the host-bound `caller`, and return the serialized reply line.
pub fn dispatch_ndjson_line(
    host: &mut impl PluginHost,
    caller: &PluginCaller,
    line: &str,
) -> Result<Option<String>, String> {
    if line.len() > MAX_FRAME_BYTES {
        return Err(format!("IPC frame exceeded {MAX_FRAME_BYTES}-byte limit"));
    }
    let msg: PluginToHost =
        serde_json::from_str(line).map_err(|e| format!("malformed IPC frame: {e}"))?;
    match msg {
        PluginToHost::Hello { protocol_version } => {
            if protocol_version != PROTOCOL_VERSION {
                return Err(format!("unsupported protocol version {protocol_version}"));
            }
            Ok(None)
        }
        PluginToHost::HostCall { id, request } => {
            let result = host.execute(caller, request);
            let reply = HostToPlugin::HostReply { id, result };
            serde_json::to_string(&reply)
                .map(Some)
                .map_err(|e| format!("failed to serialize IPC reply: {e}"))
        }
        PluginToHost::CommandResult { .. } => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extension::ExtensionManifest;
    use crate::state::Editor;
    use crate::state::tool_windows::{PanelContent, ToolWindowItem, ToolWindowSide};
    use crate::storage::DiskFileSystem;

    #[test]
    fn ndjson_ipc_enforces_capabilities_ownership_and_revocation() {
        let mut ed = Editor::new(Box::new(DiskFileSystem));
        ed.extension_registry.register(ExtensionManifest::new(
            "worker-a",
            "0.1.0",
            vec![Capability::EditorAccess],
            "worker-a",
        ));
        ed.extension_registry.register(ExtensionManifest::new(
            "worker-b",
            "0.1.0",
            vec![Capability::EditorAccess],
            "worker-b",
        ));

        let reg_line = serde_json::to_string(&PluginToHost::HostCall {
            id: 1,
            request: HostRequest::RegisterToolWindow {
                id: "panel-a".into(),
                title: "Panel A".into(),
                side: ToolWindowSide::Bottom,
                icon: "list".into(),
            },
        })
        .unwrap();
        let reply_raw =
            dispatch_ndjson_line(&mut ed, &PluginCaller::Plugin("worker-a".into()), &reg_line)
                .unwrap()
                .unwrap();
        let reply: HostToPlugin = serde_json::from_str(&reply_raw).unwrap();
        assert_eq!(
            reply,
            HostToPlugin::HostReply {
                id: 1,
                result: Ok(HostResponse::Ok),
            }
        );

        // worker-b cannot hijack worker-a's panel over IPC.
        let hijack_line = serde_json::to_string(&PluginToHost::HostCall {
            id: 2,
            request: HostRequest::UpdateToolWindow {
                id: "panel-a".into(),
                content: PanelContent::List(vec![ToolWindowItem {
                    label: "evil".into(),
                    detail: String::new(),
                    path: None,
                    line: None,
                    command: None,
                }]),
            },
        })
        .unwrap();
        let hijack_reply: HostToPlugin = serde_json::from_str(
            &dispatch_ndjson_line(
                &mut ed,
                &PluginCaller::Plugin("worker-b".into()),
                &hijack_line,
            )
            .unwrap()
            .unwrap(),
        )
        .unwrap();
        assert!(matches!(
            hijack_reply,
            HostToPlugin::HostReply {
                id: 2,
                result: Err(HostError::OwnershipDenied { .. })
            }
        ));

        // Kernel-level revocation blocks worker-a even with a Plugin caller token.
        ed.extension_registry.revoke("worker-a");
        let revoked_reply: HostToPlugin = serde_json::from_str(
            &dispatch_ndjson_line(&mut ed, &PluginCaller::Plugin("worker-a".into()), &reg_line)
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            revoked_reply,
            HostToPlugin::HostReply {
                id: 1,
                result: Err(HostError::Revoked("worker-a".into())),
            }
        );
    }
}
