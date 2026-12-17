//! `.devcontainer/devcontainer.json` parser (supports `//` and `/* */` JSONC comments).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevcontainerConfig {
    pub name: Option<String>,
    pub image: Option<String>,
    #[serde(rename = "workspaceFolder")]
    pub workspace_folder: Option<String>,
    #[serde(rename = "remoteUser")]
    pub remote_user: Option<String>,
    #[serde(rename = "forwardPorts", default)]
    pub forward_ports: Vec<u16>,
    #[serde(rename = "postCreateCommand")]
    pub post_create_command: Option<String>,
}

/// Strip `//` line comments and `/* ... */` block comments outside strings.
fn strip_jsonc_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let bytes = src.as_bytes();
    let mut i = 0;
    let mut in_str = false;
    let mut escaped = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            out.push(b as char);
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
        } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
        } else {
            out.push(b as char);
            i += 1;
        }
    }
    out
}

pub fn parse_devcontainer_json(src: &str) -> Result<DevcontainerConfig, String> {
    let clean = strip_jsonc_comments(src);
    serde_json::from_str(&clean).map_err(|e| format!("invalid devcontainer.json: {e}"))
}
