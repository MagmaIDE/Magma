//! Pre-edit checkpoints, diff previews, session revert, and session persistence.

use std::path::Path;

use agent::llm::ToolCall;
use serde_json::{Value, json};

use crate::agent::tools::reload_buffer_if_open;
use crate::state::Editor;

/// Stable key for "Allow for session" matching.
pub fn approval_key(call: &ToolCall) -> String {
    let args: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
    match call.name.as_str() {
        "edit_file" | "write_file" => call.name.clone(),
        "run_command" | "shell_command" | "bash" | "terminal" | "exec" => {
            let cmd = args
                .get("command")
                .or_else(|| args.get("cmd"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let bin = cmd.split_whitespace().next().unwrap_or("");
            format!("shell:{bin}")
        }
        "run_editor_command" => {
            let cmd = args.get("command").and_then(Value::as_str).unwrap_or("");
            format!("editor:{cmd}")
        }
        other => other.to_string(),
    }
}

/// Build `(kind, file_path, diff_preview)` for a parked approval card.
pub fn build_approval_preview(ed: &Editor, call: &ToolCall) -> (String, String, String) {
    let args: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
    match call.name.as_str() {
        "edit_file" => {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let target = args.get("target").and_then(Value::as_str).unwrap_or("");
            let replacement = args
                .get("replacement")
                .and_then(Value::as_str)
                .unwrap_or("");
            let preview = compact_inline_diff(target, replacement, 18);
            ("edit".to_string(), path, preview)
        }
        "write_file" => {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let content = args.get("content").and_then(Value::as_str).unwrap_or("");
            let resolved =
                crate::project::resolve_path(ed.project_manager.project.root.as_deref(), &path);
            let existing = std::fs::read_to_string(&resolved).ok();
            let preview = match existing {
                Some(old) => compact_inline_diff(&old, content, 18),
                None => {
                    let lines: Vec<&str> = content.lines().take(12).collect();
                    let mut out = format!("new file ({} lines)\n", content.lines().count());
                    for l in lines {
                        out.push_str(&format!("+ {l}\n"));
                    }
                    if content.lines().count() > 12 {
                        out.push('…');
                    }
                    out.trim_end().to_string()
                }
            };
            ("write".to_string(), path, preview)
        }
        "run_command" | "shell_command" | "bash" | "terminal" | "exec" => {
            let cmd = args
                .get("command")
                .or_else(|| args.get("cmd"))
                .and_then(Value::as_str)
                .unwrap_or("?");
            let root = ed
                .project_manager
                .project
                .root
                .as_deref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| ".".to_string());
            ("command".to_string(), root, format!("$ {cmd}"))
        }
        _ => ("editor".to_string(), String::new(), String::new()),
    }
}

/// Compact line-based diff preview capped at `max_lines` so the approval card stays crisp.
pub fn compact_inline_diff(before: &str, after: &str, max_lines: usize) -> String {
    let mut lines = Vec::new();
    for l in before.lines() {
        lines.push(format!("- {l}"));
        if lines.len() >= max_lines / 2 {
            if before.lines().count() > max_lines / 2 {
                lines.push("…".to_string());
            }
            break;
        }
    }
    let mut added = 0;
    for l in after.lines() {
        lines.push(format!("+ {l}"));
        added += 1;
        if added >= max_lines / 2 {
            if after.lines().count() > max_lines / 2 {
                lines.push("…".to_string());
            }
            break;
        }
    }
    lines.join("\n")
}

/// Capture the pre-edit file state before `edit_file` or `write_file` executes.
pub fn snapshot_before_edit(ed: &mut Editor, session_id: u64, call: &ToolCall) {
    if !matches!(call.name.as_str(), "edit_file" | "write_file") {
        return;
    }
    let args: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
    let Some(path_str) = args.get("path").and_then(Value::as_str) else {
        return;
    };
    let resolved =
        crate::project::resolve_path(ed.project_manager.project.root.as_deref(), path_str);
    let before = std::fs::read_to_string(&resolved).ok();
    ed.agent.record_checkpoint(session_id, path_str, before);
    ed.agent.record_modified_file(session_id, path_str);
}

/// Revert every file modified in `session_id` back to its pre-edit checkpoint.
pub fn revert_session_changes(ed: &mut Editor, session_id: u64) -> Result<usize, String> {
    let checkpoints = ed
        .agent
        .sessions
        .get(&session_id)
        .map(|s| s.checkpoints.clone())
        .unwrap_or_default();
    if checkpoints.is_empty() {
        return Ok(0);
    }
    let root = ed.project_manager.project.root.clone();
    let mut reverted = 0usize;
    for cp in &checkpoints {
        let resolved = crate::project::resolve_path(root.as_deref(), &cp.path);
        match &cp.before {
            Some(old_content) => {
                std::fs::write(&resolved, old_content)
                    .map_err(|e| format!("revert {}: {e}", cp.path))?;
                reload_buffer_if_open(ed, &resolved, old_content);
                reload_buffer_if_open(ed, &cp.path, old_content);
                reverted += 1;
            }
            None => {
                if Path::new(&resolved).exists() {
                    let _ = std::fs::remove_file(&resolved);
                }
                reverted += 1;
            }
        }
    }
    ed.agent.clear_checkpoints(session_id);
    persist_sessions(ed);
    Ok(reverted)
}

/// Open a side-by-side diff tab comparing the session's pre-edit checkpoint to the current file.
pub fn open_agent_diff(ed: &mut Editor, session_id: u64, path: &str) -> Result<(), String> {
    let before = ed
        .agent
        .sessions
        .get(&session_id)
        .and_then(|s| s.checkpoints.iter().find(|c| c.path == path))
        .and_then(|c| c.before.clone())
        .unwrap_or_default();
    let resolved = crate::project::resolve_path(ed.project_manager.project.root.as_deref(), path);
    let current = std::fs::read_to_string(&resolved).unwrap_or_default();
    let patch = unified_patch(path, &before, &current);
    let data = vcs::diff::DiffData {
        head: before,
        work: current,
        patch,
    };
    crate::command::builtin::vc_diff::open_diff(ed, path, data);
    Ok(())
}

/// Revert a single file from the newest agent session checkpoint that recorded it.
pub fn revert_file_from_checkpoint(ed: &mut Editor, path: &str) -> Result<bool, String> {
    let found = ed
        .agent
        .sessions
        .values()
        .filter_map(|s| {
            s.checkpoints
                .iter()
                .find(|c| c.path == path)
                .map(|c| (s.id, c.clone()))
        })
        .max_by_key(|(id, _)| *id);
    let Some((sid, cp)) = found else {
        return Ok(false);
    };
    let root = ed.project_manager.project.root.clone();
    let resolved = crate::project::resolve_path(root.as_deref(), &cp.path);
    match &cp.before {
        Some(old_content) => {
            std::fs::write(&resolved, old_content)
                .map_err(|e| format!("revert {}: {e}", cp.path))?;
            reload_buffer_if_open(ed, &resolved, old_content);
            reload_buffer_if_open(ed, &cp.path, old_content);
        }
        None => {
            if Path::new(&resolved).exists() {
                let _ = std::fs::remove_file(&resolved);
            }
        }
    }
    if let Some(s) = ed.agent.sessions.get_mut(&sid) {
        s.checkpoints.retain(|c| c.path != path);
        s.modified_files.retain(|f| f != path);
    }
    persist_sessions(ed);
    Ok(true)
}

/// Minimal unified diff generator with valid `---`/`+++` headers for `git apply`.
fn unified_patch(path: &str, before: &str, after: &str) -> String {
    let old_lines: Vec<&str> = before.lines().collect();
    let new_lines: Vec<&str> = after.lines().collect();
    let mut start = 0;
    while start < old_lines.len() && start < new_lines.len() && old_lines[start] == new_lines[start]
    {
        start += 1;
    }
    let mut old_end = old_lines.len();
    let mut new_end = new_lines.len();
    while old_end > start && new_end > start && old_lines[old_end - 1] == new_lines[new_end - 1] {
        old_end -= 1;
        new_end -= 1;
    }
    if start == old_end && start == new_end {
        return String::new();
    }
    let old_count = old_end - start;
    let new_count = new_end - start;
    let rel = path.trim_start_matches("./");
    let mut out = format!(
        "diff --git a/{rel} b/{rel}\n--- a/{rel}\n+++ b/{rel}\n@@ -{},{} +{},{} @@\n",
        start + 1,
        old_count,
        start + 1,
        new_count
    );
    for l in &old_lines[start..old_end] {
        out.push_str(&format!("-{l}\n"));
    }
    for l in &new_lines[start..new_end] {
        out.push_str(&format!("+{l}\n"));
    }
    out
}

/// Persist all sessions when a project root is open.
pub fn persist_sessions(ed: &Editor) {
    if let Some(root) = ed.project_manager.project.root.as_deref() {
        logging::LogErr::log_warn(agent::persist::save_sessions(root, &ed.agent));
    }
}

/// Restore persisted sessions for the currently open project root.
pub fn load_persisted_sessions(ed: &mut Editor) -> usize {
    let Some(root) = ed.project_manager.project.root.clone() else {
        return 0;
    };
    load_persisted_sessions_from(&root, ed)
}

pub fn load_persisted_sessions_from(root: &Path, ed: &mut Editor) -> usize {
    agent::persist::load_sessions(root, &mut ed.agent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::AgentMode;

    #[test]
    fn approval_key_groups_shell_by_binary_and_edits_by_tool() {
        let sh = ToolCall {
            id: "1".into(),
            name: "run_command".into(),
            arguments: r#"{"command":"cargo test --lib"}"#.into(),
        };
        assert_eq!(approval_key(&sh), "shell:cargo");

        let edit = ToolCall {
            id: "2".into(),
            name: "edit_file".into(),
            arguments: r#"{"path":"a.rs","target":"x","replacement":"y"}"#.into(),
        };
        assert_eq!(approval_key(&edit), "edit_file");
    }

    #[test]
    fn checkpoint_and_revert_restores_modified_and_deletes_new_files() {
        let dir = std::env::temp_dir().join(format!(
            "magma-agent-cp-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let existing = dir.join("existing.rs");
        std::fs::write(&existing, "fn a() {}\n").unwrap();

        let mut ed = Editor::new(Box::new(crate::storage::disk::DiskFileSystem::new()));
        ed.project_manager.project.root = Some(dir.clone());
        let sid =
            ed.agent
                .create_session_with_mode("refactor", "openai", "gpt-4o", AgentMode::Agent);

        let edit_call = ToolCall {
            id: "c1".into(),
            name: "edit_file".into(),
            arguments: r#"{"path":"existing.rs","target":"fn a() {}","replacement":"fn b() {}"}"#
                .into(),
        };
        let (kind, path, diff) = build_approval_preview(&ed, &edit_call);
        assert_eq!(kind, "edit");
        assert_eq!(path, "existing.rs");
        assert!(diff.contains("- fn a() {}"));
        assert!(diff.contains("+ fn b() {}"));

        snapshot_before_edit(&mut ed, sid, &edit_call);
        std::fs::write(&existing, "fn b() {}\n").unwrap();

        let new_call = ToolCall {
            id: "c2".into(),
            name: "write_file".into(),
            arguments: r#"{"path":"created.rs","content":"fn c() {}\n"}"#.into(),
        };
        snapshot_before_edit(&mut ed, sid, &new_call);
        let created = dir.join("created.rs");
        std::fs::write(&created, "fn c() {}\n").unwrap();

        assert_eq!(ed.agent.sessions[&sid].checkpoints.len(), 2);
        let patch = unified_patch("existing.rs", "fn a() {}\n", "fn b() {}\n");
        assert!(patch.contains("--- a/existing.rs\n+++ b/existing.rs\n"));
        assert!(patch.contains("@@ -1,1 +1,1 @@"));
        let reverted = revert_session_changes(&mut ed, sid).unwrap();
        assert_eq!(reverted, 2);
        assert_eq!(std::fs::read_to_string(&existing).unwrap(), "fn a() {}\n");
        assert!(!created.exists());
        assert!(ed.agent.sessions[&sid].checkpoints.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
