//! Editor state → Slint models.
//!
//! Pure projections: no widget handles, no mutation.  Keeping them here makes
//! the shell's `refresh` a straight assignment pass.

mod agent;
pub(crate) mod agent_error;
pub(crate) mod agent_markdown;
mod agent_panel;
mod db;
pub(crate) mod db_grid;
mod db_structure;
mod debug_view;
mod menus;
pub(crate) mod outline;
mod settings;
mod tree;

pub use agent::{
    active_session_id, agent_active_session_status, agent_active_session_title, agent_approval,
    agent_can_continue, agent_can_execute_plan, agent_changed_count, agent_diff_lines,
    agent_entries, agent_files, agent_mentions, agent_phase, agent_phase_detail,
    agent_queued_count, agent_running, agent_session_chips, agent_todos, agent_turns_left,
    agent_usage_label,
};
pub use agent_panel::{
    active_model_choice, active_provider_choice, attachment_labels, auth_panel, model_choices,
    provider_cards, provider_choices, reasoning_choices, reasoning_label, reasoning_supported,
    send_blocked_reason,
};
pub use db::{
    db_active_source_name, db_busy, db_connected_label, db_querying, db_sources, db_tree,
};
pub use db_grid::{
    db_can_edit, db_can_next_page, db_can_prev_page, db_columns, db_elapsed, db_grid_title,
    db_has_tab, db_page_info, db_pending_count, db_row_count, db_rows, db_selected, db_status,
    db_tabs, db_truncated,
};
pub use debug_view::snapshot as debug_snapshot;
pub use menus::{menu_items, menu_title};
pub use settings::keybinding_rows;
pub use settings::{catalog_plugin_rows, disabled_plugins, plugin_rows, settings_rows};
pub use tree::{inline_placeholder_row, project_root_display, tree_rows};

use kernel::project::tree::{relative_to_project, segments};
use kernel::state::{Editor, MessageKind};

use kernel::render::tabs;

use crate::ProgressTask;

pub fn focused_key(ed: &Editor) -> Option<usize> {
    ed.view_tree
        .focused_window()
        .and_then(|window| ed.view_tree.buffer(window))
}

pub fn focused_file(ed: &Editor) -> (String, bool) {
    let Some(key) = focused_key(ed) else {
        return ("No buffer".into(), false);
    };
    match ed.buffers.get(key) {
        Some(arc) => {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            (tabs::display_label(&buf.name), buf.modified())
        }
        None => ("No buffer".into(), false),
    }
}

pub fn current_path(ed: &Editor) -> String {
    let Some(key) = focused_key(ed) else {
        return String::new();
    };
    let Some(arc) = ed.buffers.get(key) else {
        return String::new();
    };
    let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
    let path = buf.path.clone().unwrap_or_else(|| buf.name.clone());
    relative_to_project(ed.project_manager.project.root.as_deref(), &path)
}

pub fn breadcrumb_segments(ed: &Editor) -> Vec<String> {
    segments(&current_path(ed))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreadcrumbEntry {
    pub label: String,
    pub icon: &'static str,
    pub is_symbol: bool,
    pub clickable: bool,
    pub line: usize,
    pub col: usize,
}

fn symbol_breadcrumb_icon(kind: &str) -> &'static str {
    match kind {
        "fn" | "method" | "ctor" => "ui/function",
        "struct" | "class" | "interface" | "enum" | "impl" | "type" => "ui/struct",
        "module" | "namespace" | "package" => "ui/folder",
        _ => "ui/code",
    }
}

/// Path segments followed by the enclosing symbol chain at the current cursor line.
pub fn breadcrumb_entries(ed: &Editor) -> Vec<BreadcrumbEntry> {
    let path_segs = breadcrumb_segments(ed);
    let path_len = path_segs.len();
    let mut out: Vec<BreadcrumbEntry> = path_segs
        .into_iter()
        .enumerate()
        .map(|(i, label)| {
            let is_file = i + 1 == path_len;
            BreadcrumbEntry {
                label,
                icon: if is_file { "ui/file" } else { "ui/folder" },
                is_symbol: false,
                clickable: !is_file,
                line: 0,
                col: 0,
            }
        })
        .collect();

    if let Some(key) = focused_key(ed) {
        let cursor_line = ed
            .buffers
            .get(key)
            .map(|arc| {
                let offset = ed.view_of_buffer(key).map(|v| v.cursor.offset).unwrap_or(0);
                let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
                buf.position_of(offset.min(buf.len())).line
            })
            .unwrap_or(0);
        for sym in kernel::outline::symbol_breadcrumb_chain(ed, key, cursor_line) {
            out.push(BreadcrumbEntry {
                label: sym.name,
                icon: symbol_breadcrumb_icon(&sym.kind),
                is_symbol: true,
                clickable: true,
                line: sym.line,
                col: sym.column,
            });
        }
    }
    out
}

pub fn cursor_position(ed: &Editor) -> String {
    let Some(key) = focused_key(ed) else {
        return String::new();
    };
    let offset = ed.view_of_buffer(key).map(|v| v.cursor.offset).unwrap_or(0);
    let Some(arc) = ed.buffers.get(key) else {
        return String::new();
    };
    let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
    let pos = buf.position_of(offset.min(buf.len()));
    format!("Ln {}, Col {}", pos.line + 1, pos.column + 1)
}

pub fn branch_label(ed: &Editor) -> String {
    ed.vc
        .last_status
        .as_ref()
        .map(|s| s.branch.clone())
        .unwrap_or_default()
}

pub fn status_message(ed: &Editor, fallback: &str, ttl: std::time::Duration) -> (String, bool) {
    if let Some(msg) = &ed.status_message
        && msg.at.elapsed() < ttl
    {
        return (msg.text.clone(), msg.kind == MessageKind::Error);
    }
    (fallback.to_string(), false)
}

pub fn pane_message(ed: &Editor) -> String {
    if focused_key(ed).is_some() {
        return String::new();
    }
    // While the async open is still delivering, the empty pane is a state in
    // progress, not a dead end — say so instead of suggesting the dialog.
    if ed.project_manager.project.indexing || ed.chrome.session_restore_pending > 0 {
        "Opening project…".to_string()
    } else {
        "No buffer open. Use File › Open Folder…".to_string()
    }
}

/// The async-open pipeline as user-visible chips, in the order the stages
/// run.  Only stages with live kernel state appear — no synthetic progress.
pub fn progress_tasks(ed: &Editor) -> Vec<ProgressTask> {
    let proj = &ed.project_manager.project;
    let mut tasks = Vec::new();
    if proj.indexing {
        tasks.push(ProgressTask {
            label: "Scanning project files".into(),
            detail: format!("{} found", proj.files.len()).into(),
        });
    }
    let pending = ed.index.stats().pending;
    if pending > 0 {
        tasks.push(ProgressTask {
            label: "Indexing symbols".into(),
            detail: format!("{pending} left").into(),
        });
    }
    if ed.chrome.session_restore_pending > 0 {
        tasks.push(ProgressTask {
            label: "Restoring session".into(),
            detail: format!("{} buffers", ed.chrome.session_restore_pending).into(),
        });
    }
    if proj.detecting_tasks {
        tasks.push(ProgressTask {
            label: "Detecting build tasks".into(),
            detail: "".into(),
        });
    }
    if let Some(job) = &ed.integrations.template_jobs.generating {
        tasks.push(ProgressTask {
            label: "Creating project".into(),
            detail: job.name.as_str().into(),
        });
    }
    for (token, message) in &ed.chrome.lsp_progress {
        tasks.push(ProgressTask {
            label: format!("LSP: {token}").into(),
            detail: message.as_str().into(),
        });
    }
    tasks
}

// ── Tool windows ──────────────────────────────────────────────────────────────

pub fn terminal_text(ed: &Editor) -> String {
    let manager = &ed.io.terminals;
    let id = manager
        .focused
        .or_else(|| manager.sessions.first().map(|s| s.id));
    let Some(id) = id else { return String::new() };
    let Some(session) = manager.get(id) else {
        return String::new();
    };
    session.screen.tail(60).join("\n")
}

pub mod dock;
pub mod task_output;
pub use dock::{output_lines, output_title, problem_rows};
pub use task_output::output_summary;

pub fn running_session(ed: &Editor) -> Option<u64> {
    ed.agent
        .sessions
        .values()
        .filter(|s| s.status == kernel::agent::AgentStatus::Running)
        .max_by_key(|s| s.id)
        .map(|s| s.id)
}

pub(crate) mod recents;

pub fn recent_projects(ed: &Editor) -> Vec<String> {
    ed.project_manager
        .recent_projects
        .iter()
        .take(30)
        .cloned()
        .collect()
}

pub fn status_mode(ed: &Editor) -> String {
    let Some(key) = focused_key(ed) else {
        return String::new();
    };
    let Some(arc) = ed.buffers.get(key) else {
        return String::new();
    };
    arc.lock()
        .unwrap_or_else(|e| e.into_inner())
        .major_mode
        .name()
        .to_string()
}

/// The live notification stack as toast cards, newest first.
pub fn notification_cards(ed: &Editor) -> Vec<crate::NotificationCard> {
    let mut cards: Vec<crate::NotificationCard> = ed
        .notifications
        .list()
        .iter()
        .rev()
        .map(|n| crate::NotificationCard {
            id: n.id as i32,
            kind: n.kind.clone().into(),
            title: n.title.clone().into(),
            body: n.body.clone().into(),
        })
        .collect();
    cards.reverse();
    cards
}
