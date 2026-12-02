//! Live ACP (Agent Client Protocol) stdio host for spawning and driving
//! external coding agents (Claude Code, Codex, Gemini CLI, etc.) in Magma.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::acp::{
    AcpClient, JsonRpcRequest, JsonRpcResponse, SessionNewResult, SessionUpdateNotification,
};

/// Configuration for an external ACP agent binary.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AcpAgentConfig {
    pub id: String,
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
}

/// Built-in ACP agent presets plus any entries in `<root>/.magma/acp.json`.
pub fn load_acp_agents(root: Option<&Path>) -> Vec<AcpAgentConfig> {
    let mut agents = vec![
        AcpAgentConfig {
            id: "acp:claude".into(),
            name: "Claude Code (ACP)".into(),
            command: "claude-code-acp".into(),
            args: Vec::new(),
        },
        AcpAgentConfig {
            id: "acp:codex".into(),
            name: "Codex (ACP)".into(),
            command: "codex-acp".into(),
            args: Vec::new(),
        },
        AcpAgentConfig {
            id: "acp:gemini".into(),
            name: "Gemini CLI (ACP)".into(),
            command: "gemini".into(),
            args: vec!["--experimental-acp".into()],
        },
    ];

    if let Some(root) = root
        && let Ok(raw) = std::fs::read_to_string(root.join(".magma/acp.json"))
        && let Ok(custom) = serde_json::from_str::<Vec<AcpAgentConfig>>(&raw)
    {
        agents.extend(custom);
    }
    agents
}

/// Live stdio process host for one external ACP agent.
pub struct AcpHostProcess {
    pub config: AcpAgentConfig,
    pub client: AcpClient,
    pub session_id: Option<String>,
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl AcpHostProcess {
    pub fn spawn(
        config: AcpAgentConfig,
        root_uri: &str,
        model: Option<&str>,
    ) -> Result<Self, String> {
        let mut child = Command::new(&config.command)
            .args(&config.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("acp '{}' spawn failed: {e}", config.name))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| format!("acp '{}' missing stdin", config.name))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| format!("acp '{}' missing stdout", config.name))?;

        let mut host = Self {
            config,
            client: AcpClient::new(),
            session_id: None,
            child,
            stdin,
            stdout: BufReader::new(stdout),
        };
        let init_req = host.client.build_initialize_request();
        let init_res = host.roundtrip_request(&init_req)?;
        host.client.handle_initialize_response(&init_res)?;

        let new_req = host.client.build_session_new_request(root_uri, model);
        let new_res = host.roundtrip_request(&new_req)?;
        if let Some(err) = new_res.error {
            return Err(format!("acp session/new failed: {}", err.message));
        }
        let parsed: SessionNewResult = serde_json::from_value(
            new_res
                .result
                .ok_or_else(|| "acp session/new missing result".to_string())?,
        )
        .map_err(|e| format!("acp session/new parse failed: {e}"))?;
        host.session_id = Some(parsed.session_id);
        Ok(host)
    }

    fn write_json<T: Serialize>(&mut self, msg: &T) -> Result<(), String> {
        let line = serde_json::to_string(msg).map_err(|e| e.to_string())?;
        writeln!(self.stdin, "{line}").map_err(|e| format!("acp write failed: {e}"))?;
        self.stdin
            .flush()
            .map_err(|e| format!("acp flush failed: {e}"))
    }

    fn roundtrip_request(&mut self, req: &JsonRpcRequest) -> Result<JsonRpcResponse, String> {
        self.write_json(req)?;
        let mut line = String::new();
        loop {
            line.clear();
            let n = self
                .stdout
                .read_line(&mut line)
                .map_err(|e| format!("acp read failed: {e}"))?;
            if n == 0 {
                return Err("acp agent exited unexpectedly".to_string());
            }
            if let Ok(res) = serde_json::from_str::<JsonRpcResponse>(line.trim())
                && res.id == req.id
            {
                return Ok(res);
            }
        }
    }

    /// Send a prompt, stream `session/update` notifications, and service host tool requests
    /// until the prompt response arrives.
    pub fn prompt<FUpdate, FRead, FWrite, FExec>(
        &mut self,
        prompt: &str,
        mut on_update: FUpdate,
        read_file: FRead,
        write_file: FWrite,
        run_command: FExec,
    ) -> Result<String, String>
    where
        FUpdate: FnMut(SessionUpdateNotification),
        FRead: Fn(&str) -> Result<String, String>,
        FWrite: Fn(&str, &str) -> Result<(), String>,
        FExec: Fn(&str) -> Result<(i32, String, String), String>,
    {
        let sid = self
            .session_id
            .clone()
            .ok_or_else(|| "acp host has no active session".to_string())?;
        let req = self.client.build_session_prompt_request(&sid, prompt);
        let req_id = req.id.clone();
        self.write_json(&req)?;

        let mut final_text = String::new();
        let mut line = String::new();
        loop {
            line.clear();
            let n = self
                .stdout
                .read_line(&mut line)
                .map_err(|e| format!("acp read failed: {e}"))?;
            if n == 0 {
                return Err("acp agent closed connection mid-prompt".to_string());
            }
            let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
                continue;
            };
            // Final response to our prompt request
            if v.get("id") == Some(&req_id) && v.get("method").is_none() {
                if let Some(err) = v.get("error") {
                    let msg = err
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("acp prompt failed");
                    return Err(msg.to_string());
                }
                if let Some(text) = v.pointer("/result/content").and_then(Value::as_str)
                    && !text.is_empty()
                {
                    final_text = text.to_string();
                }
                return Ok(final_text);
            }
            // Agent-initiated host request (fs/readFile, fs/writeFile, terminal/runCommand)
            if v.get("id").is_some()
                && v.get("method").is_some()
                && let Ok(host_req) = serde_json::from_value::<JsonRpcRequest>(v.clone())
            {
                let reply = AcpClient::handle_host_request(
                    &host_req,
                    &read_file,
                    &write_file,
                    &run_command,
                );
                self.write_json(&reply)?;
                continue;
            }
            // Streaming notification (`session/update`)
            if v.get("method").and_then(Value::as_str) == Some("session/update")
                && let Some(params) = v.get("params")
                && let Ok(note) =
                    serde_json::from_value::<SessionUpdateNotification>(params.clone())
            {
                if note.update_type == "message" {
                    final_text.push_str(&note.content);
                }
                on_update(note);
            }
        }
    }

    pub fn cancel(&mut self) {
        if let Some(sid) = self.session_id.clone() {
            let note = self.client.build_session_cancel_notification(&sid);
            let _ = self.write_json(&note);
        }
    }
}

impl Drop for AcpHostProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_builtin_and_custom_acp_agents() {
        let dir = std::env::temp_dir().join(format!("magma_acp_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".magma")).unwrap();
        std::fs::write(
            dir.join(".magma/acp.json"),
            r#"[{"id":"acp:custom","name":"Custom ACP","command":"my-acp","args":["--stdio"]}]"#,
        )
        .unwrap();

        let agents = load_acp_agents(Some(&dir));
        assert!(agents.iter().any(|a| a.id == "acp:claude"));
        assert!(
            agents
                .iter()
                .any(|a| a.id == "acp:custom" && a.args == vec!["--stdio"])
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
