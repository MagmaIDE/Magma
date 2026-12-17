//! Remote workspace support: SSH, Devcontainers, and WSL transports.

pub mod devcontainer;

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

pub use devcontainer::{DevcontainerConfig, parse_devcontainer_json};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RemoteKind {
    Ssh {
        host: String,
        user: Option<String>,
        port: Option<u16>,
        identity_file: Option<String>,
    },
    Devcontainer {
        container_id: String,
        image: Option<String>,
        user: Option<String>,
    },
    Wsl {
        distro: String,
    },
}

impl RemoteKind {
    pub fn kind_name(&self) -> &'static str {
        match self {
            RemoteKind::Ssh { .. } => "ssh",
            RemoteKind::Devcontainer { .. } => "devcontainer",
            RemoteKind::Wsl { .. } => "wsl",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteTarget {
    pub id: String,
    pub label: String,
    pub kind: RemoteKind,
    pub remote_root: String,
    pub connected: bool,
}

impl RemoteTarget {
    /// Parse a remote workspace URI:
    /// - `ssh://[user@]host[:port]/remote/path`
    /// - `devcontainer://<container-id>/workspace/path`
    /// - `wsl://<distro>/home/user/project`
    pub fn parse_uri(uri: &str) -> Result<Self, String> {
        let trimmed = uri.trim();
        if let Some(rest) = trimmed.strip_prefix("ssh://") {
            let (authority, path) = split_authority_path(rest)?;
            let (user, host_port) = match authority.split_once('@') {
                Some((u, hp)) if !u.is_empty() => (Some(u.to_string()), hp),
                _ => (None, authority),
            };
            let (host, port) = match host_port.rsplit_once(':') {
                Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => {
                    let parsed = p
                        .parse::<u16>()
                        .map_err(|_| format!("invalid ssh port: {p}"))?;
                    (h.to_string(), Some(parsed))
                }
                _ => (host_port.to_string(), None),
            };
            if host.is_empty() {
                return Err("ssh URI requires a host".to_string());
            }
            let label = match &user {
                Some(u) => format!("{u}@{host}"),
                None => host.clone(),
            };
            return Ok(RemoteTarget {
                id: format!("ssh:{label}:{path}"),
                label,
                kind: RemoteKind::Ssh {
                    host,
                    user,
                    port,
                    identity_file: None,
                },
                remote_root: path,
                connected: true,
            });
        }
        if let Some(rest) = trimmed.strip_prefix("devcontainer://") {
            let (container_id, path) = split_authority_path(rest)?;
            if container_id.is_empty() {
                return Err("devcontainer URI requires a container id".to_string());
            }
            return Ok(RemoteTarget {
                id: format!("devcontainer:{container_id}:{path}"),
                label: format!("devcontainer:{container_id}"),
                kind: RemoteKind::Devcontainer {
                    container_id: container_id.to_string(),
                    image: None,
                    user: None,
                },
                remote_root: path,
                connected: true,
            });
        }
        if let Some(rest) = trimmed.strip_prefix("wsl://") {
            let (distro, path) = split_authority_path(rest)?;
            if distro.is_empty() {
                return Err("wsl URI requires a distro name".to_string());
            }
            return Ok(RemoteTarget {
                id: format!("wsl:{distro}:{path}"),
                label: format!("WSL:{distro}"),
                kind: RemoteKind::Wsl {
                    distro: distro.to_string(),
                },
                remote_root: path,
                connected: true,
            });
        }
        Err(format!(
            "unsupported remote URI '{trimmed}' (expected ssh://, devcontainer://, or wsl://)"
        ))
    }

    /// Build the local transport binary and argument vector to execute `remote_cmd`
    /// inside this target's `remote_root`.
    pub fn build_exec_args(&self, remote_cmd: &[&str]) -> (String, Vec<String>) {
        let quoted_cmd = remote_cmd
            .iter()
            .map(|a| shell_quote(a))
            .collect::<Vec<_>>()
            .join(" ");
        let cd_and_run = format!("cd {} && {quoted_cmd}", shell_quote(&self.remote_root));
        match &self.kind {
            RemoteKind::Ssh {
                host,
                user,
                port,
                identity_file,
            } => {
                let mut args = vec!["-o".into(), "BatchMode=yes".into()];
                if let Some(p) = port {
                    args.push("-p".into());
                    args.push(p.to_string());
                }
                if let Some(id) = identity_file {
                    args.push("-i".into());
                    args.push(id.clone());
                }
                let dest = match user {
                    Some(u) => format!("{u}@{host}"),
                    None => host.clone(),
                };
                args.push(dest);
                args.push(cd_and_run);
                ("ssh".into(), args)
            }
            RemoteKind::Devcontainer {
                container_id, user, ..
            } => {
                let mut args = vec!["exec".into(), "-w".into(), self.remote_root.clone()];
                if let Some(u) = user {
                    args.push("-u".into());
                    args.push(u.clone());
                }
                args.push(container_id.clone());
                args.push("sh".into());
                args.push("-lc".into());
                args.push(quoted_cmd);
                ("docker".into(), args)
            }
            RemoteKind::Wsl { distro } => (
                "wsl".into(),
                vec![
                    "-d".into(),
                    distro.clone(),
                    "--cd".into(),
                    self.remote_root.clone(),
                    "--".into(),
                    "sh".into(),
                    "-lc".into(),
                    quoted_cmd,
                ],
            ),
        }
    }

    /// Read a file relative to `remote_root` (or absolute on the remote host).
    pub fn read_file(&self, remote_path: &str) -> Result<String, String> {
        let (bin, args) = self.build_exec_args(&["cat", "--", remote_path]);
        let output = Command::new(&bin)
            .args(&args)
            .output()
            .map_err(|e| format!("failed to run {bin}: {e}"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// Write `content` to `remote_path` on the remote host.
    pub fn write_file(&self, remote_path: &str, content: &str) -> Result<(), String> {
        use std::io::Write;
        use std::process::Stdio;
        let cmd = format!("cat > {}", shell_quote(remote_path));
        let (bin, args) = self.build_exec_args(&["sh", "-c", &cmd]);
        let mut child = Command::new(&bin)
            .args(&args)
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("failed to spawn {bin}: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(content.as_bytes())
                .map_err(|e| format!("write failed: {e}"))?;
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("wait failed: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(())
    }
}

/// Manages registered and active remote workspaces.
#[derive(Debug, Default)]
pub struct RemoteManager {
    pub targets: HashMap<String, RemoteTarget>,
    pub active_id: Option<String>,
}

impl RemoteManager {
    pub fn connect_uri(&mut self, uri: &str) -> Result<RemoteTarget, String> {
        let target = RemoteTarget::parse_uri(uri)?;
        let id = target.id.clone();
        self.targets.insert(id.clone(), target.clone());
        self.active_id = Some(id);
        Ok(target)
    }

    pub fn disconnect(&mut self, id: Option<&str>) -> bool {
        let target_id = id
            .map(str::to_string)
            .or_else(|| self.active_id.clone());
        let Some(key) = target_id else {
            return false;
        };
        if let Some(t) = self.targets.get_mut(&key) {
            t.connected = false;
        }
        if self.active_id.as_deref() == Some(key.as_str()) {
            self.active_id = None;
        }
        true
    }

    pub fn active(&self) -> Option<&RemoteTarget> {
        let id = self.active_id.as_deref()?;
        self.targets.get(id).filter(|t| t.connected)
    }

    pub fn list(&self) -> Vec<&RemoteTarget> {
        let mut items: Vec<&RemoteTarget> = self.targets.values().collect();
        items.sort_by(|a, b| a.id.cmp(&b.id));
        items
    }

    /// Inspect `<project_root>/.devcontainer/devcontainer.json` and register a
    /// devcontainer target if present.
    pub fn detect_devcontainer(&mut self, project_root: &Path) -> Result<Option<RemoteTarget>, String> {
        let cfg_path = project_root.join(".devcontainer").join("devcontainer.json");
        if !cfg_path.is_file() {
            return Ok(None);
        }
        let raw = std::fs::read_to_string(&cfg_path)
            .map_err(|e| format!("failed to read {}: {e}", cfg_path.display()))?;
        let cfg = parse_devcontainer_json(&raw)?;
        let label = cfg
            .name
            .clone()
            .or_else(|| cfg.image.clone())
            .unwrap_or_else(|| "devcontainer".into());
        let workspace_folder = cfg
            .workspace_folder
            .unwrap_or_else(|| "/workspaces/app".into());
        let target = RemoteTarget {
            id: format!("devcontainer:{label}:{workspace_folder}"),
            label,
            kind: RemoteKind::Devcontainer {
                container_id: "pending".into(),
                image: cfg.image,
                user: cfg.remote_user,
            },
            remote_root: workspace_folder,
            connected: false,
        };
        self.targets.insert(target.id.clone(), target.clone());
        Ok(Some(target))
    }
}

fn split_authority_path(rest: &str) -> Result<(&str, String), String> {
    match rest.find('/') {
        Some(idx) => Ok((&rest[..idx], rest[idx..].to_string())),
        None => Ok((rest, "/".to_string())),
    }
}

pub fn shell_quote(arg: &str) -> String {
    if arg.is_empty() {
        return "''".to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('\'');
    for ch in arg.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ssh_devcontainer_and_wsl_uris() {
        let ssh = RemoteTarget::parse_uri("ssh://alice@devbox.local:2222/srv/magma").unwrap();
        assert_eq!(ssh.kind.kind_name(), "ssh");
        assert_eq!(ssh.remote_root, "/srv/magma");
        let (bin, args) = ssh.build_exec_args(&["git", "status"]);
        assert_eq!(bin, "ssh");
        assert!(args.contains(&"-p".to_string()));
        assert!(args.contains(&"2222".to_string()));
        assert!(args.contains(&"alice@devbox.local".to_string()));

        let dc = RemoteTarget::parse_uri("devcontainer://abc123/workspaces/app").unwrap();
        let (dbin, dargs) = dc.build_exec_args(&["cargo", "test"]);
        assert_eq!(dbin, "docker");
        assert!(dargs.contains(&"abc123".to_string()));

        let wsl = RemoteTarget::parse_uri("wsl://Ubuntu-24.04/home/dev/proj").unwrap();
        let (wbin, wargs) = wsl.build_exec_args(&["ls"]);
        assert_eq!(wbin, "wsl");
        assert!(wargs.contains(&"Ubuntu-24.04".to_string()));
    }

    #[test]
    fn parses_jsonc_devcontainer_and_manager_lifecycle() {
        let raw = r#"{
            // comment
            "name": "Rust Dev",
            "image": "mcr.microsoft.com/devcontainers/rust:1",
            "workspaceFolder": "/workspaces/magma",
            /* block comment */
            "forwardPorts": [8080, 3000],
            "remoteUser": "vscode"
        }"#;
        let cfg = parse_devcontainer_json(raw).unwrap();
        assert_eq!(cfg.name.as_deref(), Some("Rust Dev"));
        assert_eq!(cfg.forward_ports, vec![8080, 3000]);

        let mut mgr = RemoteManager::default();
        let t = mgr.connect_uri("ssh://dev@box/repo").unwrap();
        assert_eq!(mgr.active().map(|a| a.id.as_str()), Some(t.id.as_str()));
        assert!(mgr.disconnect(None));
        assert!(mgr.active().is_none());
    }
}
