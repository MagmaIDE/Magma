//! Session-level operations: context compaction (`/compact`), per-turn rewind,
//! session fork, inline edit, and in-buffer hunk navigation/accept/reject.

use std::path::Path;

use serde_json::{Value, json};

use crate::agent::checkpoints::persist_sessions;
use crate::agent::tools::reload_buffer_if_open;
use crate::state::Editor;

/// Compact older messages in `session_id` into a single summary message,
/// keeping the system prompt and the most recent `keep_recent` messages.
pub fn compact_session(ed: &mut Editor, session_id: u64) -> Result<String, String> {
    const KEEP_RECENT: usize = 6;
    let Some(sess) = ed.agent.sessions.get_mut(&session_id) else {
        return Err(format!("agent: session {session_id} not found"));
    };
    if sess.messages.len() <= KEEP_RECENT + 2 {
        return Ok("conversation is already compact".to_string());
    }
    let system_msg = sess.messages[0].clone();
    let split_at = sess.messages.len().saturating_sub(KEEP_RECENT);
    let dropped = &sess.messages[1..split_at];

    let mut summary_lines = Vec::new();
    for m in dropped {
        let role = m.get("role").and_then(Value::as_str).unwrap_or("?");
        let text = m.get("content").and_then(Value::as_str).unwrap_or("");
        let snippet: String = text.chars().take(160).collect();
        if !snippet.trim().is_empty() {
            summary_lines.push(format!("- [{role}] {}", snippet.replace('\n', " ")));
        }
    }
    let files_note = if sess.modified_files.is_empty() {
        String::new()
    } else {
        format!(
            "\nModified files so far: {}",
            sess.modified_files.join(", ")
        )
    };
    let summary_body = format!(
        "Compacted conversation summary ({} earlier messages):{}\n{}",
        dropped.len(),
        files_note,
        summary_lines.join("\n")
    );

    let mut new_msgs = Vec::with_capacity(KEEP_RECENT + 2);
    new_msgs.push(system_msg);
    new_msgs.push(json!({ "role": "user", "content": summary_body }));
    new_msgs.extend_from_slice(&sess.messages[split_at..]);

    let before_count = sess.messages.len();
    sess.messages = new_msgs;
    // Rough heuristic reduction on displayed input_tokens until next API reply.
    sess.usage.input_tokens /= 3;
    let after_count = sess.messages.len();
    persist_sessions(ed);
    Ok(format!(
        "compacted session {session_id}: {before_count} → {after_count} messages"
    ))
}

/// Rewind `session_id` (messages, transcript, and modified files) back to `turn_idx`.
pub fn rewind_to_turn(
    ed: &mut Editor,
    session_id: u64,
    turn_idx: Option<usize>,
) -> Result<String, String> {
    let (cp, all_current_checkpoints) = {
        let Some(sess) = ed.agent.sessions.get(&session_id) else {
            return Err(format!("agent: session {session_id} not found"));
        };
        if sess.turn_checkpoints.is_empty() {
            return Err("no turn checkpoints available to rewind".to_string());
        }
        let target = turn_idx.unwrap_or_else(|| sess.turn_checkpoints.len().saturating_sub(1));
        let Some(cp) = sess.turn_checkpoints.get(target).cloned() else {
            return Err(format!("turn checkpoint {target} not found"));
        };
        (cp, sess.checkpoints.clone())
    };

    let root = ed.project_manager.project.root.clone();
    let mut restored_files = 0usize;
    for file_cp in &all_current_checkpoints {
        let existed_at_turn = cp.checkpoints.iter().any(|c| c.path == file_cp.path);
        if !existed_at_turn {
            let resolved = crate::project::resolve_path(root.as_deref(), &file_cp.path);
            match &file_cp.before {
                Some(old) => {
                    std::fs::write(&resolved, old)
                        .map_err(|e| format!("rewind {}: {e}", file_cp.path))?;
                    reload_buffer_if_open(ed, &resolved, old);
                    reload_buffer_if_open(ed, &file_cp.path, old);
                    restored_files += 1;
                }
                None => {
                    if Path::new(&resolved).exists() {
                        let _ = std::fs::remove_file(&resolved);
                        restored_files += 1;
                    }
                }
            }
        }
    }

    if let Some(sess) = ed.agent.sessions.get_mut(&session_id) {
        sess.messages.truncate(cp.message_count);
        sess.transcript.truncate(cp.transcript_len);
        sess.checkpoints = cp.checkpoints.clone();
        sess.modified_files = cp.checkpoints.iter().map(|c| c.path.clone()).collect();
        sess.turn_checkpoints.truncate(cp.turn + 1);
        sess.status = agent::AgentStatus::Completed;
        sess.pending = None;
        sess.queued_calls.clear();
    }
    persist_sessions(ed);
    Ok(format!(
        "rewound session {session_id} to turn {} ({restored_files} file(s) restored)",
        cp.turn
    ))
}

/// Fork `session_id` at `turn_idx` (or current state if `None`) into a new session.
pub fn fork_session_at_turn(
    ed: &mut Editor,
    session_id: u64,
    turn_idx: Option<usize>,
) -> Result<u64, String> {
    let source = ed
        .agent
        .sessions
        .get(&session_id)
        .cloned()
        .ok_or_else(|| format!("agent: session {session_id} not found"))?;

    let new_id = ed.agent.create_session_with_mode(
        source.prompt.clone(),
        &source.provider,
        &source.model,
        source.mode,
    );

    let (msg_len, tr_len) = turn_idx
        .and_then(|t| source.turn_checkpoints.get(t))
        .map(|cp| (cp.message_count, cp.transcript_len))
        .unwrap_or((source.messages.len(), source.transcript.len()));

    if let Some(forked) = ed.agent.sessions.get_mut(&new_id) {
        forked.messages = source.messages.into_iter().take(msg_len).collect();
        forked.transcript = source.transcript.into_iter().take(tr_len).collect();
        forked.files = source.files;
        forked.todos = source.todos;
        forked.status = agent::AgentStatus::Completed;
        forked.custom_title = Some(format!(
            "Fork: {}",
            source
                .custom_title
                .unwrap_or_else(|| source.prompt.chars().take(32).collect())
        ));
    }
    persist_sessions(ed);
    Ok(new_id)
}

/// Kick off an inline edit scoped to the focused buffer (and optional selection).
pub fn start_inline_edit(
    ed: &mut Editor,
    instruction: &str,
    selected_text: Option<&str>,
    file_path: Option<&str>,
) -> Result<u64, String> {
    let target_desc = match (file_path, selected_text) {
        (Some(p), Some(sel)) if !sel.trim().is_empty() => format!(
            "Inline edit request for `{p}`.\nSelected code:\n```\n{sel}\n```\n\nInstruction: {instruction}\n\nApply the change directly using edit_file on `{p}`."
        ),
        (Some(p), _) => format!(
            "Inline edit request for `{p}`.\nInstruction: {instruction}\n\nApply the change directly using edit_file on `{p}`."
        ),
        _ => format!("Inline edit request:\nInstruction: {instruction}"),
    };
    crate::agent::loop_::start_session_with_mode(ed, &target_desc, agent::AgentMode::Agent)
}
