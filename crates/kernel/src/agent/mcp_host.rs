//! Kernel-side MCP (Model Context Protocol) host — loads `.magma/mcp.json`
//! configs, manages connected `McpClient` stdio servers, exposes discovered
//! `mcp__<server>__<tool>` schemas, and routes tool invocations.

use std::collections::HashMap;
use std::path::Path;

use agent::mcp::{McpClient, McpServerConfig, McpToolDef, load_mcp_configs};
use serde_json::Value;

#[derive(Default)]
pub struct McpHost {
    pub configs: Vec<McpServerConfig>,
    clients: HashMap<String, McpClient>,
    pub tools: Vec<McpToolDef>,
}

impl McpHost {
    /// Load `.magma/mcp.json` server definitions for `root` without spawning
    /// processes yet.  Returns the number of configured servers.
    pub fn load_from_root(&mut self, root: &Path) -> usize {
        self.disconnect_all();
        self.configs = load_mcp_configs(root);
        self.configs.len()
    }

    /// Spawn every configured MCP server and collect its advertised tools.
    /// Returns any per-server connection errors.
    pub fn connect_all(&mut self) -> Vec<String> {
        let mut errors = Vec::new();
        self.tools.clear();
        for cfg in &self.configs {
            if self.clients.contains_key(&cfg.name) {
                continue;
            }
            match McpClient::spawn(cfg) {
                Ok(mut client) => match client.list_tools() {
                    Ok(defs) => {
                        self.tools.extend(defs);
                        self.clients.insert(cfg.name.clone(), client);
                    }
                    Err(e) => errors.push(format!("{}: {e}", cfg.name)),
                },
                Err(e) => errors.push(e),
            }
        }
        errors
    }

    /// Connect any configured servers not yet connected.  No-op when no
    /// servers are configured or all are already connected.
    pub fn ensure_connected(&mut self) -> Vec<String> {
        if self.configs.is_empty() || self.clients.len() >= self.configs.len() {
            return Vec::new();
        }
        self.connect_all()
    }

    /// Ensure configured MCP servers are connected and return their schemas.
    pub fn connected_tool_schemas(&mut self) -> Vec<Value> {
        let _ = self.ensure_connected();
        self.tool_schemas()
    }

    /// Tear down all connected MCP servers and clear discovered tools.
    pub fn disconnect_all(&mut self) {
        self.clients.clear();
        self.tools.clear();
    }

    /// OpenAI-compatible function tool schemas for all discovered MCP tools.
    pub fn tool_schemas(&self) -> Vec<Value> {
        self.tools
            .iter()
            .map(McpToolDef::to_openai_schema)
            .collect()
    }

    /// Parse `mcp__<server>__<tool>` into `(server, tool)`.
    pub fn parse_qualified_name(name: &str) -> Option<(&str, &str)> {
        let rest = name.strip_prefix("mcp__")?;
        let (server, tool) = rest.split_once("__")?;
        if server.is_empty() || tool.is_empty() {
            return None;
        }
        Some((server, tool))
    }

    /// Invoke a namespaced `mcp__<server>__<tool>` tool call.
    pub fn call_tool(&mut self, qualified_name: &str, args: Value) -> Result<String, String> {
        let (server, tool) = Self::parse_qualified_name(qualified_name)
            .ok_or_else(|| format!("invalid MCP tool name '{qualified_name}'"))?;
        let client = self
            .clients
            .get_mut(server)
            .ok_or_else(|| format!("MCP server '{server}' is not connected"))?;
        client.call_tool(tool, args)
    }

    pub fn connected_servers(&self) -> Vec<String> {
        let mut names: Vec<String> = self.clients.keys().cloned().collect();
        names.sort();
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn loads_configs_parses_names_and_errors_when_disconnected() {
        let root = std::env::temp_dir().join(format!("magma-mcp-host-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".magma")).unwrap();
        std::fs::write(
            root.join(".magma/mcp.json"),
            r#"{"mcpServers":{"docs":{"command":"npx","args":["-y","docs-mcp"]}}}"#,
        )
        .unwrap();

        let mut host = McpHost::default();
        assert_eq!(host.load_from_root(&root), 1);
        assert_eq!(host.configs[0].name, "docs");
        assert_eq!(
            McpHost::parse_qualified_name("mcp__docs__search_api"),
            Some(("docs", "search_api"))
        );
        assert_eq!(McpHost::parse_qualified_name("invalid"), None);

        let err = host
            .call_tool("mcp__docs__search_api", json!({"q": "rope"}))
            .unwrap_err();
        assert!(err.contains("not connected"));

        let _ = std::fs::remove_dir_all(&root);
    }
}
