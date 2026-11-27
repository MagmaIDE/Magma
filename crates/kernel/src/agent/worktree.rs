//! Git worktree isolation for parallel agent sessions.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::agent::checkpoints::persist_sessions;
use crate::state::Editor;

/// Create a dedicated git worktree under `<repo>/.magma/worktrees/session-<id>`
/// and bind `session_id` to it.
pub fn create_session_worktree(
    ed: &mut Editor,
    session_id: u64,
    branch_hint: &str,
) -> Result<String, String> {
    let root = ed
        .project_manager
        .project
        .root
        .clone()
        .ok_or_else(|| "worktree: no project root open".to_string())?;
    let wt_dir = root
        .join(".magma")
        .join("worktrees")
        .join(format!("session-{session_id}"));
    if let Some(parent) = wt_dir.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create worktrees dir: {e}"))?;
    }

    let branch = if branch_hint.trim().is_empty() {
        format!("magma-agent-{session_id}")
    } else {
        branch_hint.trim().to_string()
    };

    let out = Command::new("git")
        .args(["worktree", "add", "-b", &branch])
        .arg(&wt_dir)
        .current_dir(&root)
        .output()
        .map_err(|e| format!("git worktree add failed: {e}"))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("git worktree add failed: {}", stderr.trim()));
    }

    let wt_str = wt_dir.display().to_string();
    ed.agent.set_worktree(session_id, Some(wt_str.clone()));
    persist_sessions(ed);
    Ok(wt_str)
}

/// Remove the git worktree attached to `session_id`.
pub fn remove_session_worktree(ed: &mut Editor, session_id: u64) -> Result<(), String> {
    let root = ed
        .project_manager
        .project
        .root
        .clone()
        .ok_or_else(|| "worktree: no project root open".to_string())?;
    let wt = ed
        .agent
        .sessions
        .get(&session_id)
        .and_then(|s| s.worktree_path.clone())
        .ok_or_else(|| format!("session {session_id} has no worktree"))?;

    let out = Command::new("git")
        .args(["worktree", "remove", "--force", &wt])
        .current_dir(&root)
        .output()
        .map_err(|e| format!("git worktree remove failed: {e}"))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("git worktree remove failed: {}", stderr.trim()));
    }

    ed.agent.set_worktree(session_id, None);
    persist_sessions(ed);
    Ok(())
}

/// Resolve the effective working directory for a session (worktree if attached,
/// otherwise the project root).
pub fn session_root(ed: &Editor, session_id: u64) -> PathBuf {
    if let Some(wt) = ed
        .agent
        .sessions
        .get(&session_id)
        .and_then(|s| s.worktree_path.as_deref())
        && Path::new(wt).exists()
    {
        return PathBuf::from(wt);
    }
    ed.project_manager
        .project
        .root
        .clone()
        .unwrap_or_else(|| PathBuf::from("."))
}
