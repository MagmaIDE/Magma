//! Project session file format — the per-project working state that survives
//! close and reopen: open files with cursor positions, the focused file,
//! breakpoints, and watch expressions.  Persisted to
//! `<root>/.magma/session.json`.
//!
//! This crate owns the shape and the on-disk encoding only.  Deciding what to
//! capture from a live editor, and applying a loaded session back onto one, is
//! the editor's job.

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionBuffer {
    pub path: String,
    pub cursor: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionBreakpoint {
    pub file: String,
    pub line: usize,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

pub const SESSION_SCHEMA_VERSION: u32 = 1;

fn default_schema_version() -> u32 {
    SESSION_SCHEMA_VERSION
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SessionState {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub buffers: Vec<SessionBuffer>,
    #[serde(default)]
    pub focused: Option<String>,
    #[serde(default)]
    pub breakpoints: Vec<SessionBreakpoint>,
    #[serde(default)]
    pub watches: Vec<String>,
    /// Buffers that had their own split pane (window fork), in window
    /// order.  Restored by re-forking after the buffers reopen.
    #[serde(default)]
    pub split_buffers: Vec<String>,
}

pub fn session_file(root: &Path) -> PathBuf {
    root.join(".magma").join("session.json")
}

/// Write the session to `<root>/.magma/session.json`, creating the directory
/// if needed.
pub fn write(root: &Path, state: &SessionState) -> Result<(), String> {
    let path = session_file(root);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("create .magma: {e}"))?;
    }
    let mut versioned = state.clone();
    if versioned.schema_version == 0 {
        versioned.schema_version = SESSION_SCHEMA_VERSION;
    }
    let text = serde_json::to_string_pretty(&versioned).map_err(|e| e.to_string())?;
    // Atomic (temp + fsync + rename): a crash mid-write must not cost the
    // user their open-file set — the one session file torn write destroys.
    fs::atomic_write(&path.to_string_lossy(), &(text + "\n"))
        .map_err(|e| format!("write {}: {e}", path.display()))
}

/// Read the session for `root`.  A missing file yields `None`; a corrupt or
/// unsupported-version file is logged and quarantined to `session.json.corrupt`.
pub fn read(root: &Path) -> Option<SessionState> {
    let path = session_file(root);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            logging::warn!("session: failed to read {}: {e}", path.display());
            return None;
        }
    };
    match serde_json::from_str::<SessionState>(&text) {
        Ok(state) if state.schema_version <= SESSION_SCHEMA_VERSION => Some(state),
        Ok(state) => {
            logging::warn!(
                "session: unsupported schema version {} in {} (max {})",
                state.schema_version,
                path.display(),
                SESSION_SCHEMA_VERSION
            );
            None
        }
        Err(e) => {
            let corrupt = path.with_extension("json.corrupt");
            logging::warn!(
                "session: corrupt {} ({e}); quarantining to {}",
                path.display(),
                corrupt.display()
            );
            let _ = std::fs::rename(&path, &corrupt);
            None
        }
    }
}
