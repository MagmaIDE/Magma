//! Persistent storage for agent chat sessions under `<project>/.magma/agent-sessions.json`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::types::{
    AgentManager, AgentMode, AgentSession, AgentStatus, FileCheckpoint, MAX_TURNS, TodoItem,
    TokenUsage, TranscriptEntry, TurnCheckpoint,
};

const MAX_PERSISTED_SESSIONS: usize = 50;

#[derive(Debug, Serialize, Deserialize)]
struct PersistedStore {
    version: u32,
    sessions: Vec<PersistedSession>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedSession {
    id: u64,
    prompt: String,
    status: AgentStatus,
    #[serde(default)]
    mode: AgentMode,
    result: Option<String>,
    error: Option<String>,
    transcript: Vec<TranscriptEntry>,
    messages: Vec<serde_json::Value>,
    #[serde(default)]
    created_epoch_secs: u64,
    #[serde(default)]
    custom_title: Option<String>,
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    modified_files: Vec<String>,
    #[serde(default)]
    checkpoints: Vec<FileCheckpoint>,
    #[serde(default)]
    provider: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    usage: TokenUsage,
    #[serde(default)]
    todos: Vec<TodoItem>,
    #[serde(default)]
    turn_checkpoints: Vec<TurnCheckpoint>,
    #[serde(default)]
    worktree_path: Option<String>,
}

fn sessions_path(project_root: &Path) -> PathBuf {
    project_root.join(".magma").join("agent-sessions.json")
}

/// Save all sessions in `mgr` to `<project_root>/.magma/agent-sessions.json`.
pub fn save_sessions(project_root: &Path, mgr: &AgentManager) -> Result<(), String> {
    let path = sessions_path(project_root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create .magma dir: {e}"))?;
    }
    let mut list = mgr.list();
    if list.len() > MAX_PERSISTED_SESSIONS {
        list = list.split_off(list.len() - MAX_PERSISTED_SESSIONS);
    }
    let sessions: Vec<PersistedSession> = list
        .into_iter()
        .map(|s| {
            let status = match s.status {
                AgentStatus::Running | AgentStatus::WaitingApproval => AgentStatus::Failed,
                ref other => other.clone(),
            };
            PersistedSession {
                id: s.id,
                prompt: s.prompt.clone(),
                status,
                mode: s.mode,
                result: s.result.clone(),
                error: s.error.clone(),
                transcript: s.transcript.clone(),
                messages: s.messages.clone(),
                created_epoch_secs: s.created_epoch_secs,
                custom_title: s.custom_title.clone(),
                files: s.files.clone(),
                modified_files: s.modified_files.clone(),
                checkpoints: s.checkpoints.clone(),
                provider: s.provider.clone(),
                model: s.model.clone(),
                usage: s.usage.clone(),
                todos: s.todos.clone(),
                turn_checkpoints: s.turn_checkpoints.clone(),
                worktree_path: s.worktree_path.clone(),
            }
        })
        .collect();
    let store = PersistedStore {
        version: 1,
        sessions,
    };
    let json =
        serde_json::to_string_pretty(&store).map_err(|e| format!("serialize sessions: {e}"))?;
    std::fs::write(&path, json).map_err(|e| format!("write {}: {e}", path.display()))
}

/// Load persisted sessions from `<project_root>/.magma/agent-sessions.json` into `mgr`.
pub fn load_sessions(project_root: &Path, mgr: &mut AgentManager) -> usize {
    let path = sessions_path(project_root);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return 0;
    };
    let Ok(store) = serde_json::from_str::<PersistedStore>(&raw) else {
        return 0;
    };
    let mut restored = Vec::with_capacity(store.sessions.len());
    for ps in store.sessions {
        restored.push(AgentSession {
            id: ps.id,
            prompt: ps.prompt,
            status: ps.status,
            mode: ps.mode,
            result: ps.result,
            error: ps.error,
            transcript: ps.transcript,
            streaming_thought: String::new(),
            streaming_thinking: String::new(),
            messages: ps.messages,
            turns_left: MAX_TURNS,
            max_turns: MAX_TURNS,
            usage: ps.usage,
            todos: ps.todos,
            turn_checkpoints: ps.turn_checkpoints,
            queued_prompts: Vec::new(),
            worktree_path: ps.worktree_path,
            created: Instant::now(),
            created_epoch_secs: ps.created_epoch_secs,
            custom_title: ps.custom_title,
            pending: None,
            queued_calls: Vec::new(),
            files: ps.files,
            modified_files: ps.modified_files,
            checkpoints: ps.checkpoints,
            approved_tools: HashSet::new(),
            provider: ps.provider,
            model: ps.model,
        });
    }
    let count = restored.len();
    mgr.restore_sessions(restored);
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_persists_and_restores_sessions() {
        let dir = std::env::temp_dir().join(format!(
            "magma-agent-persist-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let mut mgr = AgentManager::new();
        let id =
            mgr.create_session_with_mode("explain main.rs", "openai", "gpt-4o", AgentMode::Plan);
        mgr.note_thought(id, "Let me check.");
        mgr.record_file(id, "src/main.rs");
        mgr.record_modified_file(id, "src/main.rs");
        mgr.complete_session(id, "Done.");

        save_sessions(&dir, &mgr).unwrap();

        let mut loaded = AgentManager::new();
        let count = load_sessions(&dir, &mut loaded);
        assert_eq!(count, 1);
        let s = loaded.sessions.get(&id).unwrap();
        assert_eq!(s.prompt, "explain main.rs");
        assert_eq!(s.mode, AgentMode::Plan);
        assert_eq!(s.result.as_deref(), Some("Done."));
        assert_eq!(s.modified_files, vec!["src/main.rs"]);
        // Next created session must get a higher id.
        let id2 = loaded.create_session("next");
        assert!(id2 > id);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
