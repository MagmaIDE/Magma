//! Workspace persistence — save and restore editor state to/from disk.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::state::Editor;

// ── Data model ───────────────────────────────────────────────────────────────

/// A single buffer entry persisted in a workspace snapshot.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PersistedBuffer {
    /// Buffer name (shown in the modeline).
    pub name: String,
    /// File path for file-backed buffers; `None` for scratch buffers.
    pub path: Option<String>,
    /// Full content — stored for scratch buffers; file buffers are re-read from disk.
    pub content: Option<String>,
}

pub const WORKSPACE_SCHEMA_VERSION: u32 = 1;

fn default_workspace_schema_version() -> u32 {
    WORKSPACE_SCHEMA_VERSION
}

/// Serializable snapshot of Editor state suitable for workspace persistence.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorkspaceState {
    #[serde(default = "default_workspace_schema_version")]
    pub schema_version: u32,
    /// Non-ephemeral buffers open at snapshot time.
    pub buffers: Vec<PersistedBuffer>,
    /// File path of the focused buffer (used to restore focus after reload).
    pub focused_buffer: Option<String>,
    /// Command-mode history entries (most-recent-last).
    pub command_history: Vec<String>,
    /// Last active search pattern.
    pub search_pattern: Option<String>,
    /// Global editor options (`editor.options`).
    pub options: HashMap<String, String>,
    /// Named registers (`editor.registers`).
    pub registers: HashMap<String, String>,
    /// Plugin key-value state (`editor.plugin_state`).
    pub plugin_state: HashMap<String, String>,
    /// Configured database data sources (no secrets — passwords live in
    /// the secrets file keyed by the source id).
    #[serde(default)]
    pub data_sources: Vec<PersistedDataSource>,
}

/// One configured database data source, persisted across sessions.
/// One configured database data source, persisted across sessions: a
/// stable provider id plus the schema-driven non-secret params.  Secrets
/// stay in the secrets file keyed by the source id.  Legacy snapshots
/// carrying `kind` + flat fields migrate on load and are never written
/// back.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedDataSource {
    pub id: u64,
    pub name: String,
    /// Stable provider id ("sqlite", "postgres", …).
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub params: Vec<(String, String)>,
    #[serde(default)]
    pub save_password: bool,
    // ── legacy snapshot fields: read during migration, never written ──
    #[serde(default, skip_serializing)]
    pub kind: Option<String>,
    #[serde(default, skip_serializing)]
    pub host: Option<String>,
    #[serde(default, skip_serializing)]
    pub port: Option<u16>,
    #[serde(default, skip_serializing)]
    pub database: Option<String>,
    #[serde(default, skip_serializing)]
    pub user: Option<String>,
    #[serde(default, skip_serializing)]
    pub ssl_mode: Option<String>,
    #[serde(default, skip_serializing)]
    pub trust_cert: Option<bool>,
    #[serde(default, skip_serializing)]
    pub url: Option<String>,
    #[serde(default, skip_serializing)]
    pub path: Option<String>,
}

impl PersistedDataSource {
    /// The configured source for this snapshot.  `None` when the provider
    /// is unknown to the runtime — the source is skipped, not a hard
    /// failure.
    pub fn to_source_entry(&self) -> Option<crate::db::SourceEntry> {
        let provider = match (&self.provider, &self.kind) {
            (Some(provider), _) => provider.clone(),
            (None, Some(kind)) => db::DriverKind::parse(kind)?.as_str().to_string(),
            (None, None) => return None,
        };
        // Providers the runtime does not know are skipped, not fatal.
        if crate::db::registry().get(&provider).is_none() {
            return None;
        }
        let params = if self.provider.is_some() {
            db::provider::ConnectionParams::from_pairs(self.params.clone())
        } else {
            legacy_params(&provider, self)
        };
        Some(crate::db::SourceEntry {
            config: db::provider::ConnectionConfig {
                source_id: self.id,
                provider: db::provider::ProviderId::new(provider),
                params,
            },
            name: self.name.clone(),
            save_password: self.save_password,
        })
    }

    /// Snapshot form of a configured source: provider id plus its
    /// schema-ordered params.
    pub fn from_source_entry(entry: &crate::db::SourceEntry) -> Self {
        PersistedDataSource {
            id: entry.id(),
            name: entry.name.clone(),
            provider: Some(entry.provider().to_string()),
            params: entry
                .config
                .params
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            save_password: entry.save_password,
            kind: None,
            host: None,
            port: None,
            database: None,
            user: None,
            ssl_mode: None,
            trust_cert: None,
            url: None,
            path: None,
        }
    }
}

/// Flat legacy fields → provider params.  Absent optional fields let the
/// provider schema's defaults apply; `port` 0 was "unset" in old
/// snapshots.
fn legacy_params(provider: &str, legacy: &PersistedDataSource) -> db::provider::ConnectionParams {
    let mut values: Vec<(&str, String)> = Vec::with_capacity(8);
    let host = legacy.host.clone().filter(|s| !s.is_empty());
    let file = legacy.path.clone().filter(|s| !s.is_empty());
    // Pre-multi-driver snapshots kept the SQLite file in `path`.
    if provider == "sqlite" {
        values.push(("path", file.or(host).unwrap_or_default()));
    } else if let Some(host) = host {
        values.push(("host", host));
    }
    if let Some(port) = legacy.port
        && port > 0
    {
        values.push(("port", port.to_string()));
    }
    if let Some(database) = &legacy.database
        && !database.is_empty()
    {
        values.push(("database", database.clone()));
    }
    if let Some(user) = &legacy.user
        && !user.is_empty()
    {
        values.push(("user", user.clone()));
    }
    if let Some(ssl) = &legacy.ssl_mode
        && !ssl.is_empty()
    {
        values.push(("ssl-mode", ssl.clone()));
    }
    if legacy.trust_cert == Some(true) {
        values.push(("trust-cert", "true".to_string()));
    }
    if let Some(url) = &legacy.url
        && !url.is_empty()
    {
        values.push(("url", url.clone()));
    }
    db::provider::params_from_values(provider, &values).unwrap_or_default()
}

// ── WorkspaceManager ─────────────────────────────────────────────────────────

/// Manages workspace persistence: snapshot, save, restore, and named sessions.
///
/// All public methods are stateless; they operate on the `Editor` passed in.
pub struct WorkspaceManager;

impl WorkspaceManager {
    /// Default workspace directory (`<magma-state-dir>/workspace/`).
    pub fn workspace_dir() -> PathBuf {
        crate::state::persist::state_dir().join("workspace")
    }

    /// Build a `WorkspaceState` snapshot from the current editor.
    pub fn snapshot(editor: &Editor) -> WorkspaceState {
        let mut buffers = Vec::new();
        for (_key, arc) in &editor.buffers {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            if buf.ephemeral {
                continue;
            }
            let content = buf
                .path
                .as_ref()
                .map_or_else(|| Some(buf.slice(0, buf.len())), |_| None);
            buffers.push(PersistedBuffer {
                name: buf.name.clone(),
                path: buf.path.clone(),
                content,
            });
        }
        let focused_buffer = editor
            .focused_view()
            .and_then(|v| v.buffer.lock().ok())
            .and_then(|b| b.path.clone());
        WorkspaceState {
            schema_version: WORKSPACE_SCHEMA_VERSION,
            buffers,
            focused_buffer,
            command_history: editor.command_history.clone(),
            search_pattern: editor.search.pattern.clone(),
            options: editor.options.clone(),
            registers: editor.registers.clone(),
            plugin_state: editor.plugin_state.clone(),
            data_sources: editor
                .db
                .sources
                .iter()
                .map(PersistedDataSource::from_source_entry)
                .collect(),
        }
    }

    /// Apply a `WorkspaceState` to the editor — creates buffers and restores
    /// scalar state.  Returns the count of buffers successfully recreated.
    pub fn apply(editor: &mut Editor, state: &WorkspaceState) -> Result<usize, String> {
        let mut count = 0usize;
        for pb in &state.buffers {
            if let Some(ref file_path) = pb.path {
                if let Ok(content) = std::fs::read_to_string(file_path) {
                    let key = editor.create_buffer_from_str(&pb.name, &content);
                    if let Some(arc) = editor.buffers.get(key) {
                        arc.lock().unwrap_or_else(|e| e.into_inner()).path =
                            Some(file_path.clone());
                    }
                    count += 1;
                }
            } else if let Some(ref content) = pb.content {
                editor.create_buffer_from_str(&pb.name, content);
                count += 1;
            }
        }
        editor.command_history = state.command_history.clone();
        if state.search_pattern.is_some() {
            editor.search.pattern = state.search_pattern.clone();
        }
        for (k, v) in &state.options {
            editor.options.insert(k.clone(), v.clone());
        }
        for (k, v) in &state.registers {
            editor.registers.insert(k.clone(), v.clone());
        }
        for (k, v) in &state.plugin_state {
            editor.plugin_state.insert(k.clone(), v.clone());
        }
        editor.db.sources = state
            .data_sources
            .iter()
            .filter_map(PersistedDataSource::to_source_entry)
            .collect();
        editor.db.next_id_after_restore();
        Ok(count)
    }

    // ── Save ─────────────────────────────────────────────────────────────────

    /// Save the current workspace to `dir/workspace.json` atomically.
    pub fn save_to(editor: &Editor, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let mut state = Self::snapshot(editor);
        state.schema_version = WORKSPACE_SCHEMA_VERSION;
        let json = serde_json::to_string_pretty(&state).map_err(|e| e.to_string())?;
        let target = dir.join("workspace.json");
        fs::atomic_write(&target.to_string_lossy(), &json).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Save the current workspace to the default workspace directory.
    pub fn save(editor: &Editor) -> Result<(), String> {
        Self::save_to(editor, &Self::workspace_dir())
    }

    // ── Restore ──────────────────────────────────────────────────────────────

    /// Restore workspace state from `dir/workspace.json`.
    ///
    /// Returns the number of buffers recreated.
    pub fn restore_from(editor: &mut Editor, dir: &Path) -> Result<usize, String> {
        let path = dir.join("workspace.json");
        let json = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let state: WorkspaceState = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        if state.schema_version > WORKSPACE_SCHEMA_VERSION {
            return Err(format!(
                "unsupported workspace schema version {} (max supported {})",
                state.schema_version, WORKSPACE_SCHEMA_VERSION
            ));
        }
        Self::apply(editor, &state)
    }

    /// Restore workspace state from the default workspace directory.
    pub fn restore(editor: &mut Editor) -> Result<usize, String> {
        Self::restore_from(editor, &Self::workspace_dir())
    }

    // ── Named sessions ───────────────────────────────────────────────────────

    fn session_filename(name: &str) -> String {
        let safe: String = name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        format!("{safe}.json")
    }

    /// Save the current editor state as named session `name` inside `sessions_dir` atomically.
    pub fn session_save_to(editor: &Editor, name: &str, sessions_dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(sessions_dir).map_err(|e| e.to_string())?;
        let mut state = Self::snapshot(editor);
        state.schema_version = WORKSPACE_SCHEMA_VERSION;
        let json = serde_json::to_string_pretty(&state).map_err(|e| e.to_string())?;
        let target = sessions_dir.join(Self::session_filename(name));
        fs::atomic_write(&target.to_string_lossy(), &json).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Save the current editor state as named session `name` (default path).
    pub fn session_save(editor: &Editor, name: &str) -> Result<(), String> {
        let dir = Self::workspace_dir().join("sessions");
        Self::session_save_to(editor, name, &dir)
    }

    /// Load named session `name` from `sessions_dir` and apply it to the editor.
    ///
    /// Returns the number of buffers recreated.
    pub fn session_load_from(
        editor: &mut Editor,
        name: &str,
        sessions_dir: &Path,
    ) -> Result<usize, String> {
        let path = sessions_dir.join(Self::session_filename(name));
        let json = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let state: WorkspaceState = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        Self::apply(editor, &state)
    }

    /// Load named session `name` and apply it to the editor (default path).
    pub fn session_load(editor: &mut Editor, name: &str) -> Result<usize, String> {
        let dir = Self::workspace_dir().join("sessions");
        Self::session_load_from(editor, name, &dir)
    }

    /// List named sessions available in `sessions_dir`.
    pub fn session_list_from(sessions_dir: &Path) -> Vec<String> {
        match std::fs::read_dir(sessions_dir) {
            Ok(entries) => entries
                .filter_map(|e| {
                    let e = e.ok()?;
                    let fname = e.file_name().to_string_lossy().to_string();
                    fname.strip_suffix(".json").map(|s| s.to_string())
                })
                .collect(),
            Err(e) => {
                logging::error!("listing workspaces: {e}");
                Vec::new()
            }
        }
    }

    /// List named sessions available in the default sessions directory.
    pub fn session_list() -> Vec<String> {
        let dir = Self::workspace_dir().join("sessions");
        Self::session_list_from(&dir)
    }
}
