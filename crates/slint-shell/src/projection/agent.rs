//! Agent tool-window projections: sessions, transcript entries, status,
//! files/changes, approval previews, and `@` mention completions.

use std::collections::HashSet;

use kernel::agent::{AgentMode, AgentStatus};
use kernel::state::Editor;

use crate::{
    AgentApprovalView, AgentDiffLine, AgentEntry, AgentFileChip, AgentSessionChip, AgentTodoRow,
    PickerChoice,
};

use super::agent_markdown::{format_elapsed, project_session_entries, split_user_attachments};

/// The session the dock should render: the pinned one, else the newest.
fn agent_session(
    ed: &Editor,
    active: Option<u64>,
) -> (Option<&kernel::agent::AgentSession>, Option<u64>) {
    if active == Some(0) {
        return (None, None);
    }
    let latest = ed.agent.sessions.keys().copied().max();
    let id = active
        .filter(|a| ed.agent.sessions.contains_key(a))
        .or(latest);
    (id.and_then(|i| ed.agent.sessions.get(&i)), id)
}

/// The id backing the dock's current view (pinned or latest).
pub fn active_session_id(ed: &Editor, active: Option<u64>) -> Option<u64> {
    agent_session(ed, active).1
}

/// Title of the currently displayed session for the header switcher button.
pub fn agent_active_session_title(ed: &Editor, active: Option<u64>) -> String {
    let (session, _) = agent_session(ed, active);
    match session {
        Some(s) => session_title(s),
        None => "New conversation".to_string(),
    }
}

/// Status string of the currently displayed session (empty when on new conversation).
pub fn agent_active_session_status(ed: &Editor, active: Option<u64>) -> String {
    let (session, _) = agent_session(ed, active);
    session
        .map(|s| s.status.as_str().to_string())
        .unwrap_or_default()
}

pub fn agent_session_chips(
    ed: &Editor,
    active: Option<u64>,
    search: &str,
) -> Vec<AgentSessionChip> {
    let (_, active_id) = agent_session(ed, active);
    let needle = search.trim().to_ascii_lowercase();
    let mut sessions: Vec<_> = ed.agent.sessions.values().collect();
    sessions.sort_by_key(|s| std::cmp::Reverse(s.id));
    sessions
        .into_iter()
        .filter(|s| {
            if needle.is_empty() {
                return true;
            }
            session_title(s).to_ascii_lowercase().contains(&needle)
                || s.model.to_ascii_lowercase().contains(&needle)
        })
        .map(|s| {
            let steps = s.transcript.len();
            let meta = if !s.model.is_empty() {
                format!("{} · {steps} events", short_model(&s.model))
            } else {
                format!("{steps} events")
            };
            AgentSessionChip {
                id: s.id as i32,
                title: session_title(s).into(),
                status: s.status.as_str().into(),
                mode: s.mode.as_str().into(),
                meta: meta.into(),
                selected: active_id == Some(s.id),
            }
        })
        .collect()
}

fn short_model(model: &str) -> &str {
    model.rsplit('/').next().unwrap_or(model)
}

fn session_title(s: &kernel::agent::AgentSession) -> String {
    if let Some(custom) = &s.custom_title
        && !custom.trim().is_empty()
    {
        return custom.clone();
    }
    let (_, clean) = split_user_attachments(&s.prompt);
    let first_line = clean.lines().next().unwrap_or("").trim();
    let mut title: String = first_line.chars().take(34).collect();
    if first_line.chars().count() > 34 {
        title.push('…');
    }
    if title.is_empty() {
        title = "Untitled conversation".to_string();
    }
    title
}

pub fn agent_entries(
    ed: &Editor,
    active: Option<u64>,
    expanded: &HashSet<(u64, usize)>,
) -> Vec<AgentEntry> {
    let (session_view, _) = agent_session(ed, active);
    let Some(session) = session_view else {
        return Vec::new();
    };
    project_session_entries(session, expanded)
}

pub fn agent_turns_left(ed: &Editor, active: Option<u64>) -> i32 {
    let (session, _) = agent_session(ed, active);
    session
        .and_then(|s| ed.agent.turns_left_of(s.id))
        .unwrap_or(kernel::agent::MAX_TURNS) as i32
}

pub fn agent_running(ed: &Editor, active: Option<u64>) -> bool {
    let (session, _) = agent_session(ed, active);
    session.is_some_and(|s| {
        matches!(
            s.status,
            AgentStatus::Running | AgentStatus::WaitingApproval
        )
    })
}

pub fn agent_phase(ed: &Editor, active: Option<u64>) -> String {
    let (session, _) = agent_session(ed, active);
    let Some(s) = session else {
        return "ready".to_string();
    };
    match s.status {
        AgentStatus::Running => "working".to_string(),
        AgentStatus::WaitingApproval => "waiting-approval".to_string(),
        AgentStatus::Completed => "completed".to_string(),
        AgentStatus::Failed => {
            if s.error.as_deref() == Some("stopped by user")
                || s.result.as_deref() == Some("stopped by user")
            {
                "stopped".to_string()
            } else {
                "failed".to_string()
            }
        }
    }
}

pub fn agent_phase_detail(ed: &Editor, active: Option<u64>) -> String {
    let (session, _) = agent_session(ed, active);
    let Some(s) = session else {
        return String::new();
    };
    match s.status {
        AgentStatus::Running => {
            let left = ed.agent.turns_left_of(s.id).unwrap_or(0);
            format!(
                "working · {} of {} turns left",
                left,
                kernel::agent::MAX_TURNS
            )
        }
        AgentStatus::WaitingApproval => "waiting for your approval".to_string(),
        AgentStatus::Completed | AgentStatus::Failed => {
            let word = if s.status == AgentStatus::Failed {
                "failed"
            } else {
                "completed"
            };
            format!(
                "{word} · {}",
                format_elapsed(ed.agent.elapsed_ms(s.id).unwrap_or(0))
            )
        }
    }
}

/// Rich approval card state for the active session.
pub fn agent_approval(ed: &Editor, active: Option<u64>) -> AgentApprovalView {
    let (session, _) = agent_session(ed, active);
    match session.and_then(|s| ed.agent.approval_of(s.id)) {
        Some(p) => AgentApprovalView {
            active: true,
            kind: p.kind.clone().into(),
            summary: p.summary.clone().into(),
            file_path: p.file_path.clone().into(),
            diff_preview: p.diff_preview.clone().into(),
        },
        None => AgentApprovalView {
            active: false,
            kind: "".into(),
            summary: "".into(),
            file_path: "".into(),
            diff_preview: "".into(),
        },
    }
}

/// Files the active session read or modified, with modified badges.
pub fn agent_files(ed: &Editor, active: Option<u64>) -> Vec<AgentFileChip> {
    let (session, _) = agent_session(ed, active);
    let Some(s) = session else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    // Modified files first so they are immediately visible.
    for path in &s.modified_files {
        if seen.insert(path.clone()) {
            let name = path.rsplit('/').next().unwrap_or(path);
            out.push(AgentFileChip {
                path: path.clone().into(),
                name: name.into(),
                modified: true,
            });
        }
    }
    for path in &s.files {
        if seen.insert(path.clone()) {
            let name = path.rsplit('/').next().unwrap_or(path);
            out.push(AgentFileChip {
                path: path.clone().into(),
                name: name.into(),
                modified: false,
            });
        }
    }
    out
}

pub fn agent_changed_count(ed: &Editor, active: Option<u64>) -> i32 {
    let (session, _) = agent_session(ed, active);
    session.map(|s| s.checkpoints.len() as i32).unwrap_or(0)
}

pub fn agent_can_execute_plan(ed: &Editor, active: Option<u64>) -> bool {
    let (session, _) = agent_session(ed, active);
    session.is_some_and(|s| s.mode == AgentMode::Plan && s.status == AgentStatus::Completed)
}

pub fn agent_can_continue(ed: &Editor, active: Option<u64>) -> bool {
    let (session, _) = agent_session(ed, active);
    session.is_some_and(|s| {
        s.status == AgentStatus::Completed
            && s.turns_left == 0
            && s.result
                .as_deref()
                .is_some_and(|r| r.contains("tool turns"))
    })
}

pub fn agent_todos(ed: &Editor, active: Option<u64>) -> Vec<AgentTodoRow> {
    let (session, _) = agent_session(ed, active);
    let Some(s) = session else {
        return Vec::new();
    };
    s.todos
        .iter()
        .map(|t| AgentTodoRow {
            id: t.id.clone().into(),
            content: t.content.clone().into(),
            status: t.status.clone().into(),
        })
        .collect()
}

pub fn agent_usage_label(ed: &Editor, active: Option<u64>) -> String {
    let (session, _) = agent_session(ed, active);
    let Some(s) = session else {
        return String::new();
    };
    if s.usage.input_tokens == 0 && s.usage.output_tokens == 0 {
        return String::new();
    }
    let used = kernel::agent::catalog::format_tokens(s.usage.input_tokens);
    if s.usage.context_window > 0 {
        let win = kernel::agent::catalog::format_tokens(s.usage.context_window);
        format!("{used} / {win} · {}%", s.usage.fill_percent())
    } else {
        format!("{used} in")
    }
}

pub fn agent_queued_count(ed: &Editor, active: Option<u64>) -> i32 {
    let (session, _) = agent_session(ed, active);
    session.map(|s| s.queued_prompts.len() as i32).unwrap_or(0)
}

pub fn agent_diff_lines(ed: &Editor, active: Option<u64>) -> Vec<AgentDiffLine> {
    let (session, _) = agent_session(ed, active);
    let Some(preview) = session
        .and_then(|s| ed.agent.approval_of(s.id))
        .map(|p| p.diff_preview.as_str())
    else {
        return Vec::new();
    };
    if preview.is_empty() {
        return Vec::new();
    }
    preview
        .lines()
        .map(|line| {
            let kind = if line.starts_with("+ ") || line.starts_with('+') {
                "add"
            } else if line.starts_with("- ") || line.starts_with('-') {
                "del"
            } else {
                "ctx"
            };
            AgentDiffLine {
                kind: kind.into(),
                text: line.into(),
            }
        })
        .collect()
}

/// Extract trailing `@query` or leading `/command` from the composer prompt.
pub fn agent_mentions(ed: &Editor, prompt: &str) -> Vec<PickerChoice> {
    // Leading slash-command autocomplete
    if let Some(rest) = prompt.trim_start().strip_prefix('/')
        && !rest.contains(char::is_whitespace)
    {
        let needle = rest.to_ascii_lowercase();
        let root = ed.project_manager.project.root.as_deref();
        return kernel::agent::rules::list_slash_commands(root)
            .into_iter()
            .filter(|c| needle.is_empty() || c.name.to_ascii_lowercase().contains(&needle))
            .take(10)
            .map(|c| PickerChoice {
                id: format!("/{}", c.name).into(),
                label: format!("/{}", c.name).into(),
                hint: c.description.into(),
            })
            .collect();
    }

    let Some(at_pos) = prompt.rfind('@') else {
        return Vec::new();
    };
    if at_pos > 0 {
        let prev = prompt[..at_pos].chars().last().unwrap_or(' ');
        if !prev.is_whitespace() {
            return Vec::new();
        }
    }
    let query = &prompt[at_pos + 1..];
    if query.contains(char::is_whitespace) {
        return Vec::new();
    }
    let needle = query.to_ascii_lowercase();
    let mut choices = Vec::new();

    let builtins = [
        ("@selection", "@selection", "Current editor selection"),
        (
            "@diagnostics",
            "@diagnostics",
            "Active buffer errors & warnings",
        ),
        ("@git-diff", "@git-diff", "Uncommitted git changes"),
        ("@buffer", "@buffer", "Currently focused buffer"),
    ];
    for (id, label, hint) in builtins {
        if needle.is_empty() || label[1..].contains(&needle) {
            choices.push(PickerChoice {
                id: id.into(),
                label: label.into(),
                hint: hint.into(),
            });
        }
    }

    // Open buffers
    for (_, arc) in ed.buffers.iter() {
        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        let path = buf.path.as_deref().unwrap_or(&buf.name);
        let rel = kernel::project::tree::relative_to_project(
            ed.project_manager.project.root.as_deref(),
            path,
        );
        if needle.is_empty() || rel.to_ascii_lowercase().contains(&needle) {
            choices.push(PickerChoice {
                id: format!("file:{rel}").into(),
                label: format!("@{rel}").into(),
                hint: "open buffer".into(),
            });
        }
        if choices.len() >= 10 {
            break;
        }
    }
    choices
}
