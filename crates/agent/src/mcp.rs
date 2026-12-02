//! Model Context Protocol (MCP) stdio client and `.magma/mcp.json` loader.
//!
//! Speaks JSON-RPC 2.0 over newline-delimited stdio to external MCP servers,
//! exposing their tools to Magma's agent loop.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Configuration for one MCP server from `.magma/mcp.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpServerConfig {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
}

/// A tool advertised by a connected MCP server.
#[derive(Debug, Clone, PartialEq)]
pub struct McpToolDef {
    pub server: String,
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

impl McpToolDef {
    /// Namespaced tool name exposed to the LLM (`mcp__<server>__<tool>`).
    pub fn qualified_name(&self) -> String {
        format!("mcp__{}__{}", self.server, self.name)
    }

    /// Convert to OpenAI-compatible function tool schema.
    pub fn to_openai_schema(&self) -> Value {
        json!({
            "type": "function",
            "function": {
                "name": self.qualified_name(),
                "description": format!("[MCP:{}] {}", self.server, self.description),
                "parameters": self.input_schema,
            }
        })
    }
}

/// Load MCP server definitions from `<root>/.magma/mcp.json`.
pub fn load_mcp_configs(root: &Path) -> Vec<McpServerConfig> {
    let path = root.join(".magma/mcp.json");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_mcp_config_json(&raw)
}

/// Parse standard `{ "mcpServers": { "<name>": { "command": ..., "args": [...], "env": {...} } } }`.
pub fn parse_mcp_config_json(raw: &str) -> Vec<McpServerConfig> {
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(servers) = v.get("mcpServers").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, spec) in servers {
        let Some(command) = spec.get("command").and_then(Value::as_str) else {
            continue;
        };
        let args = spec
            .get("args")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default();
        let env = spec
            .get("env")
            .and_then(Value::as_object)
            .map(|obj| {
                obj.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        out.push(McpServerConfig {
            name: name.clone(),
            command: command.to_string(),
            args,
            env,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Live stdio JSON-RPC 2.0 connection to one MCP server process.
pub struct McpClient {
    pub name: String,
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl McpClient {
    pub fn spawn(cfg: &McpServerConfig) -> Result<Self, String> {
        let mut cmd = Command::new(&cfg.command);
        cmd.args(&cfg.args)
            .envs(&cfg.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("mcp '{}' spawn failed: {e}", cfg.name))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| format!("mcp '{}' missing stdin", cfg.name))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| format!("mcp '{}' missing stdout", cfg.name))?;
        let mut client = Self {
            name: cfg.name.clone(),
            child,
            stdin,
            stdout: BufReader::new(stdout),
            next_id: 1,
        };
        client.initialize()?;
        Ok(client)
    }

    fn send_json(&mut self, value: &Value) -> Result<(), String> {
        let line = serde_json::to_string(value).map_err(|e| e.to_string())?;
        writeln!(self.stdin, "{line}").map_err(|e| format!("mcp write failed: {e}"))?;
        self.stdin
            .flush()
            .map_err(|e| format!("mcp flush failed: {e}"))
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        self.send_json(&req)?;
        let mut line = String::new();
        loop {
            line.clear();
            let n = self
                .stdout
                .read_line(&mut line)
                .map_err(|e| format!("mcp read failed: {e}"))?;
            if n == 0 {
                return Err(format!("mcp '{}' closed stdout", self.name));
            }
            let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
                continue;
            };
            if v.get("id").and_then(Value::as_u64) == Some(id) {
                if let Some(err) = v.get("error") {
                    let msg = err
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown MCP error");
                    return Err(format!("mcp '{}' error: {msg}", self.name));
                }
                return Ok(v.get("result").cloned().unwrap_or(Value::Null));
            }
        }
    }

    fn initialize(&mut self) -> Result<(), String> {
        let _ = self.request(
            "initialize",
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "Magma", "version": env!("CARGO_PKG_VERSION") }
            }),
        )?;
        self.send_json(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        }))
    }

    pub fn list_tools(&mut self) -> Result<Vec<McpToolDef>, String> {
        let res = self.request("tools/list", json!({}))?;
        let Some(items) = res.get("tools").and_then(Value::as_array) else {
            return Ok(Vec::new());
        };
        Ok(items
            .iter()
            .filter_map(|t| {
                let name = t.get("name").and_then(Value::as_str)?.to_string();
                let description = t
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let input_schema = t
                    .get("inputSchema")
                    .cloned()
                    .unwrap_or_else(|| json!({ "type": "object", "properties": {} }));
                Some(McpToolDef {
                    server: self.name.clone(),
                    name,
                    description,
                    input_schema,
                })
            })
            .collect())
    }

    pub fn call_tool(&mut self, tool_name: &str, arguments: Value) -> Result<String, String> {
        let res = self.request(
            "tools/call",
            json!({ "name": tool_name, "arguments": arguments }),
        )?;
        if let Some(content) = res.get("content").and_then(Value::as_array) {
            let texts: Vec<&str> = content
                .iter()
                .filter_map(|c| c.get("text").and_then(Value::as_str))
                .collect();
            if !texts.is_empty() {
                return Ok(texts.join("\n"));
            }
        }
        Ok(res.to_string())
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_mcp_config_and_builds_tool_schema() {
        let raw = r#"{
            "mcpServers": {
                "github": {
                    "command": "npx",
                    "args": ["-y", "@modelcontextprotocol/server-github"],
                    "env": { "GITHUB_TOKEN": "tok" }
                }
            }
        }"#;
        let cfgs = parse_mcp_config_json(raw);
        assert_eq!(cfgs.len(), 1);
        assert_eq!(cfgs[0].name, "github");
        assert_eq!(cfgs[0].command, "npx");
        assert_eq!(cfgs[0].args.len(), 2);

        let tool = McpToolDef {
            server: "github".into(),
            name: "list_issues".into(),
            description: "List repo issues".into(),
            input_schema: json!({"type": "object", "properties": {}}),
        };
        assert_eq!(tool.qualified_name(), "mcp__github__list_issues");
        let schema = tool.to_openai_schema();
        assert_eq!(schema["function"]["name"], "mcp__github__list_issues");
    }
}
