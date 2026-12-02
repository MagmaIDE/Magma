//! Context attachment helpers for the Agent composer: active buffer,
//! current selection, diagnostics, git diff, file picker, and `@` mentions.

use crate::app_state::AgentAttachment;
use crate::{AppState, projection};

const ATTACH_BODY_LIMIT: usize = 12_000;

pub(crate) fn push_unique_attachment(s: &mut AppState, att: AgentAttachment) {
    if let Some(existing) = s
        .agent_attachments
        .iter_mut()
        .find(|a| a.label == att.label)
    {
        existing.body = att.body;
    } else {
        s.agent_attachments.push(att);
    }
}

pub(crate) fn active_buffer_attachment(s: &mut AppState) -> Option<AgentAttachment> {
    let key = projection::focused_key(&s.editor)?;
    let buf = s.editor.buffers.get(key)?;
    let buf = buf.lock().unwrap_or_else(|e| e.into_inner());
    let text: String = buf.slice(0, buf.len().min(ATTACH_BODY_LIMIT));
    if text.trim().is_empty() {
        return None;
    }
    Some(AgentAttachment {
        label: buf.name.clone(),
        body: text,
    })
}

pub(crate) fn selection_attachment(s: &mut AppState) -> Option<AgentAttachment> {
    let sel = s.editor.selection.as_ref()?;
    let key = projection::focused_key(&s.editor)?;
    let head = s
        .editor
        .view_of_buffer(key)
        .map(|v| v.cursor.offset)
        .unwrap_or(sel.anchor);
    let buf = s.editor.buffers.get(key)?;
    let buf = buf.lock().unwrap_or_else(|e| e.into_inner());
    let (start, end) = if sel.anchor <= head {
        (sel.anchor, head)
    } else {
        (head, sel.anchor)
    };
    let end = end.min(buf.len());
    if start >= end {
        return None;
    }
    let text = buf.slice(start, end.min(start + ATTACH_BODY_LIMIT));
    if text.trim().is_empty() {
        return None;
    }
    Some(AgentAttachment {
        label: format!("{}:selection", buf.name),
        body: text,
    })
}

pub(crate) fn diagnostics_attachment(s: &mut AppState) -> Option<AgentAttachment> {
    let mut lines = Vec::new();
    for (path, diags) in &s.editor.semantic.diagnostics {
        for d in diags {
            lines.push(format!(
                "{path}:{}: {:?}: {}",
                d.line + 1,
                d.severity,
                d.message
            ));
        }
    }
    if lines.is_empty() {
        return None;
    }
    Some(AgentAttachment {
        label: "diagnostics".to_string(),
        body: truncate_body(&lines.join("\n")),
    })
}

pub(crate) fn git_diff_attachment(s: &mut AppState) -> Option<AgentAttachment> {
    let root = s.editor.project_manager.project.root.as_deref()?;
    let out = std::process::Command::new("git")
        .args(["diff", "--no-color"])
        .current_dir(root)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    if text.trim().is_empty() {
        return None;
    }
    Some(AgentAttachment {
        label: "git-diff".to_string(),
        body: truncate_body(&text),
    })
}

pub(crate) fn file_attachment(s: &AppState, rel_or_abs: &str) -> Option<AgentAttachment> {
    let resolved =
        kernel::project::resolve_path(s.editor.project_manager.project.root.as_deref(), rel_or_abs);
    let content = std::fs::read_to_string(&resolved).ok()?;
    Some(AgentAttachment {
        label: rel_or_abs.to_string(),
        body: truncate_body(&content),
    })
}

pub(crate) fn truncate_body(content: &str) -> String {
    if content.chars().count() <= ATTACH_BODY_LIMIT {
        return content.to_string();
    }
    let cut: String = content.chars().take(ATTACH_BODY_LIMIT).collect();
    format!("{cut}\n…[truncated]")
}

/// Strip the trailing `@query` token from `prompt` after a mention is picked.
pub(crate) fn strip_trailing_mention(prompt: &str) -> String {
    if let Some(pos) = prompt.rfind('@') {
        prompt[..pos].trim_end().to_string()
    } else {
        prompt.to_string()
    }
}
