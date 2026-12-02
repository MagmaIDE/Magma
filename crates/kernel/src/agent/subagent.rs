//! Read-only research subagent delegation (`spawn_subagent` tool).
//!
//! Creates a tracked child session in `Ask` (read-only) mode and runs a focused
//! codebase research pass, returning a concise summary to the parent session.

use agent::types::{AgentMode, Planner};

use crate::agent::context::EditorContextProvider;
use crate::agent::search_tools;
use crate::agent::types::ContextProvider;
use crate::state::Editor;

/// Spawn a read-only research subagent session and return its findings.
pub fn run_read_only_subagent(
    ed: &mut Editor,
    parent_session_id: u64,
    role: &str,
    prompt: &str,
) -> String {
    let title = format!("[Subagent:{role}] {prompt}");
    let child_id =
        ed.agent
            .create_session_with_mode(&title, "subagent", "read-only", AgentMode::Ask);
    ed.agent
        .rename_session(child_id, format!("Subagent: {role}"));

    let ctx = EditorContextProvider.gather(ed);
    let plan = agent::BuiltinPlanner.plan(prompt, &ctx);

    let mut report = Vec::new();
    report.push(format!(
        "Subagent '{role}' (session #{child_id}, parent #{parent_session_id}):"
    ));
    if !plan.rationale.is_empty() {
        report.push(plan.rationale.clone());
    }

    // Gather targeted symbols & diagnostics relevant to keywords in the prompt.
    let keywords: Vec<&str> = prompt
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| w.len() >= 4)
        .take(3)
        .collect();
    for kw in keywords {
        let syms = search_tools::get_symbols(ed, Some(kw));
        if !syms.starts_with("no matching") {
            report.push(format!("Symbols matching '{kw}':\n{syms}"));
        }
    }
    let diags = search_tools::workspace_diagnostics(ed, None);
    if !diags.starts_with("no workspace") {
        report.push(format!("Workspace diagnostics:\n{diags}"));
    }

    let summary = report.join("\n\n");
    ed.agent.note_thought(child_id, &summary);
    ed.agent.complete_session(child_id, summary.clone());
    summary
}
