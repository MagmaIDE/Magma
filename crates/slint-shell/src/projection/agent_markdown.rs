//! Markdown block splitting, read-only tool grouping, and transcript projection
//! for the Agent dock.

use std::collections::HashSet;

use kernel::agent::{AgentSession, AgentStatus, EntryKind};

use crate::AgentEntry;

const OUTPUT_PREVIEW_LIMIT: usize = 2_000;

/// Split a user prompt that has `--- label ---\nbody\n\n` attachment headers
/// into `(attachment_labels_joined, clean_prompt)`.
pub fn split_user_attachments(raw: &str) -> (String, String) {
    let mut labels = Vec::new();
    let mut rest = raw;
    while let Some(after_open) = rest.strip_prefix("--- ") {
        let Some(end_header) = after_open.find(" ---\n") else {
            break;
        };
        let label = after_open[..end_header].trim();
        let after_header = &after_open[end_header + 5..];
        let Some(sep) = after_header.find("\n\n") else {
            break;
        };
        labels.push(label.to_string());
        rest = &after_header[sep + 2..];
    }
    (labels.join(" · "), rest.trim().to_string())
}

/// Split markdown text into `"prose"` and `"code"` `AgentEntry` blocks.
pub fn push_markdown_blocks(
    out: &mut Vec<AgentEntry>,
    text: &str,
    prose_kind: &str,
    base_idx: i32,
) {
    let mut prose = String::new();
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_buf = String::new();
    let mut block_seq = 0i32;

    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(after_fence) = trimmed.strip_prefix("```") {
            if !in_code {
                if !prose.trim().is_empty() {
                    out.push(make_entry(
                        prose_kind,
                        prose.trim(),
                        "",
                        "",
                        "",
                        "",
                        false,
                        -1,
                    ));
                    prose.clear();
                }
                in_code = true;
                code_lang = after_fence.trim().to_string();
                code_buf.clear();
            } else {
                let code_id = base_idx * 100 + block_seq;
                block_seq += 1;
                out.push(make_entry(
                    "code",
                    code_buf.trim_end(),
                    if code_lang.is_empty() {
                        "code"
                    } else {
                        &code_lang
                    },
                    "",
                    "",
                    "",
                    false,
                    code_id,
                ));
                in_code = false;
                code_lang.clear();
                code_buf.clear();
            }
            continue;
        }
        if in_code {
            if !code_buf.is_empty() {
                code_buf.push('\n');
            }
            code_buf.push_str(line);
        } else {
            if !prose.is_empty() {
                prose.push('\n');
            }
            prose.push_str(line);
        }
    }

    if in_code && !code_buf.trim().is_empty() {
        let code_id = base_idx * 100 + block_seq;
        out.push(make_entry(
            "code",
            code_buf.trim_end(),
            if code_lang.is_empty() {
                "code"
            } else {
                &code_lang
            },
            "",
            "",
            "",
            false,
            code_id,
        ));
    } else if !prose.trim().is_empty() {
        out.push(make_entry(
            prose_kind,
            prose.trim(),
            "",
            "",
            "",
            "",
            false,
            -1,
        ));
    }
}

/// Extract the `code_id`-th fenced code block from a session (for Copy / Insert actions).
pub fn extract_code_block(session: &AgentSession, code_id: i32) -> Option<String> {
    let entries = project_session_entries(session, &HashSet::new());
    entries
        .into_iter()
        .find(|e| e.kind == "code" && e.idx == code_id)
        .map(|e| e.text.to_string())
}

fn is_read_only_tool(command: &str) -> bool {
    matches!(
        command,
        "read_file"
            | "list_directory"
            | "grep_search"
            | "find_files"
            | "read_active_buffer"
            | "get_diagnostics"
            | "workspace_diagnostics"
            | "get_symbols"
            | "todo_write"
            | "list_editor_commands"
    )
}

/// Human width for a step duration: "320ms", "2.4s", "1m04s".
pub fn format_elapsed(ms: u64) -> String {
    if ms < 1_000 {
        format!("{ms}ms")
    } else if ms < 60_000 {
        format!("{:.1}s", ms as f64 / 1_000.0)
    } else {
        format!("{}m{:02}s", ms / 60_000, (ms % 60_000) / 1_000)
    }
}

fn preview_output(text: &str) -> String {
    if text.chars().count() <= OUTPUT_PREVIEW_LIMIT {
        return text.to_string();
    }
    let cut: String = text.chars().take(OUTPUT_PREVIEW_LIMIT).collect();
    let rest = text.chars().count() - OUTPUT_PREVIEW_LIMIT;
    format!("{cut}\n… [{rest} more characters]")
}

#[allow(clippy::too_many_arguments)]
fn make_entry(
    kind: &str,
    text: &str,
    detail: &str,
    output: &str,
    status: &str,
    elapsed: &str,
    expanded: bool,
    idx: i32,
) -> AgentEntry {
    AgentEntry {
        kind: kind.into(),
        text: text.into(),
        detail: detail.into(),
        output: output.into(),
        status: status.into(),
        elapsed: elapsed.into(),
        expanded,
        idx,
    }
}

/// Project one session into structured UI entries with:
/// - Clean user prompts (attachments separated into `detail`)
/// - Markdown prose + fenced code blocks
/// - Consecutive read-only tool calls grouped into a collapsible `"group"` row
/// - Action cards carrying their actual `StepOutput` in `output`
/// - Live streaming / working tail indicator while running
pub fn project_session_entries(
    session: &AgentSession,
    expanded: &HashSet<(u64, usize)>,
) -> Vec<AgentEntry> {
    let status_done = !matches!(
        session.status,
        AgentStatus::Running | AgentStatus::WaitingApproval
    );
    let waiting = session.status == AgentStatus::WaitingApproval;
    let mut out = Vec::new();

    let (att_labels, clean_prompt) = split_user_attachments(&session.prompt);
    out.push(make_entry(
        "user",
        &clean_prompt,
        &att_labels,
        "",
        "",
        "",
        false,
        -1,
    ));

    let len = session.transcript.len();
    let mut i = 0;
    while i < len {
        let entry = &session.transcript[i];
        match &entry.kind {
            EntryKind::User(text) => {
                let (atts, body) = split_user_attachments(text);
                out.push(make_entry(
                    "user", &body, &atts, "", "", "", false, i as i32,
                ));
                i += 1;
            }
            EntryKind::Thought(text) => {
                push_markdown_blocks(&mut out, text, "prose", (i + 1) as i32);
                i += 1;
            }
            EntryKind::Thinking(text) => {
                let is_open = expanded.contains(&(session.id, i));
                let preview = if text.chars().count() > 60 {
                    format!(
                        "{}…",
                        text.chars().take(60).collect::<String>().replace('\n', " ")
                    )
                } else {
                    text.replace('\n', " ")
                };
                out.push(make_entry(
                    "thinking",
                    &preview,
                    "Thought process",
                    &preview_output(text),
                    "ok",
                    "",
                    is_open,
                    i as i32,
                ));
                i += 1;
            }
            EntryKind::Action { command, .. } => {
                // Group 2+ consecutive completed read-only actions into one collapsible row.
                let group_start = i;
                let mut group_items: Vec<(String, String, u64)> = Vec::new();
                let mut scan = i;
                while scan < len {
                    if let EntryKind::Action {
                        command: cmd,
                        description: desc,
                    } = &session.transcript[scan].kind
                        && is_read_only_tool(cmd)
                        && let Some(next) = session.transcript.get(scan + 1)
                        && matches!(next.kind, EntryKind::StepOutput(ref o) if !o.starts_with("error:"))
                    {
                        let dur = next.at_ms.saturating_sub(session.transcript[scan].at_ms);
                        group_items.push((cmd.clone(), desc.clone(), dur));
                        scan += 2;
                    } else {
                        break;
                    }
                }

                if group_items.len() >= 2 {
                    let is_open = expanded.contains(&(session.id, group_start));
                    let total_ms: u64 = group_items.iter().map(|(_, _, d)| *d).sum();
                    let label = format!("Inspected {} items", group_items.len());
                    let summary_lines: String = group_items
                        .iter()
                        .map(|(_, desc, d)| format!("✓ {desc} ({})", format_elapsed(*d)))
                        .collect::<Vec<_>>()
                        .join("\n");
                    out.push(make_entry(
                        "group",
                        &label,
                        &format_elapsed(total_ms),
                        &summary_lines,
                        "ok",
                        &format_elapsed(total_ms),
                        is_open,
                        group_start as i32,
                    ));
                    i = scan;
                    continue;
                }

                // Single action card: attach its following StepOutput into `output`.
                let description = match &entry.kind {
                    EntryKind::Action { description, .. } => description.as_str(),
                    _ => "",
                };
                let (status, step_output, elapsed) = match session.transcript.get(i + 1) {
                    Some(next) => match &next.kind {
                        EntryKind::StepOutput(o) if o.starts_with("error:") => (
                            "error",
                            preview_output(o),
                            format_elapsed(next.at_ms.saturating_sub(entry.at_ms)),
                        ),
                        EntryKind::StepOutput(o) if o.contains("user declined this action") => (
                            "declined",
                            preview_output(o),
                            format_elapsed(next.at_ms.saturating_sub(entry.at_ms)),
                        ),
                        EntryKind::StepOutput(o) => (
                            "ok",
                            preview_output(o),
                            format_elapsed(next.at_ms.saturating_sub(entry.at_ms)),
                        ),
                        _ if waiting && len == i + 1 => ("pending", String::new(), String::new()),
                        _ if !status_done => ("running", String::new(), String::new()),
                        _ => ("planned", String::new(), String::new()),
                    },
                    None => {
                        if waiting {
                            ("pending", String::new(), String::new())
                        } else if !status_done {
                            ("running", String::new(), String::new())
                        } else {
                            ("planned", String::new(), String::new())
                        }
                    }
                };
                let is_open = expanded.contains(&(session.id, i))
                    && !step_output.is_empty()
                    && status != "running"
                    && status != "pending"
                    && status != "planned";
                out.push(make_entry(
                    "action",
                    description,
                    command,
                    &step_output,
                    status,
                    &elapsed,
                    is_open,
                    i as i32,
                ));
                if matches!(
                    session.transcript.get(i + 1).map(|e| &e.kind),
                    Some(EntryKind::StepOutput(_))
                ) {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            EntryKind::StepOutput(text) => {
                out.push(make_entry(
                    "output",
                    &preview_output(text),
                    "",
                    "",
                    "",
                    "",
                    false,
                    i as i32,
                ));
                i += 1;
            }
        }
    }

    if session.status == AgentStatus::Running {
        if !session.streaming_thought.trim().is_empty() {
            out.push(make_entry(
                "streaming",
                &session.streaming_thought,
                "",
                "",
                "running",
                "",
                false,
                -1,
            ));
        } else {
            out.push(make_entry(
                "working",
                "Thinking…",
                "",
                "",
                "running",
                "",
                false,
                -1,
            ));
        }
    }

    if let Some(result) = &session.result {
        push_markdown_blocks(&mut out, result, "result", 9_000);
    }
    if let Some(error) = &session.error {
        // text = headline, detail = provider message, elapsed = HTTP badge,
        // output = raw payload revealed by the card's Details toggle.
        let e = super::agent_error::humanize(error);
        let idx = super::agent_error::ERROR_ENTRY_IDX;
        let open = expanded.contains(&(session.id, idx as usize));
        out.push(make_entry(
            "error", &e.title, &e.message, &e.raw, "error", &e.badge, open, idx,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernel::agent::{AgentManager, AgentMode};

    #[test]
    fn splits_attachments_and_markdown_code_blocks() {
        let (atts, clean) = split_user_attachments("--- a.rs ---\nfn main(){}\n\nExplain this");
        assert_eq!(atts, "a.rs");
        assert_eq!(clean, "Explain this");

        let mut out = Vec::new();
        push_markdown_blocks(
            &mut out,
            "Here is code:\n```rust\nlet x = 1;\n```\nDone.",
            "prose",
            1,
        );
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].kind, "prose");
        assert_eq!(out[1].kind, "code");
        assert_eq!(out[1].detail, "rust");
        assert_eq!(out[1].text, "let x = 1;");
        assert_eq!(out[2].kind, "prose");
    }

    #[test]
    fn attaches_step_output_to_action_and_groups_consecutive_reads() {
        let mut mgr = AgentManager::new();
        let sid = mgr.create_session_with_mode("inspect", "openai", "gpt-4o", AgentMode::Agent);
        mgr.note_action(sid, "read_file", "read a.rs");
        mgr.note_step_output(sid, "content a");
        mgr.note_action(sid, "read_file", "read b.rs");
        mgr.note_step_output(sid, "content b");
        mgr.note_action(sid, "run_command", "$ cargo check");
        mgr.note_step_output(sid, "exit code: 0");

        let sess = mgr.sessions.get(&sid).unwrap();
        let entries = project_session_entries(sess, &HashSet::new());
        // user + grouped read_file (2 items) + run_command action + working tail
        assert!(
            entries
                .iter()
                .any(|e| e.kind == "group" && e.text == "Inspected 2 items")
        );
        let cmd = entries
            .iter()
            .find(|e| e.kind == "action" && e.detail == "run_command")
            .unwrap();
        assert_eq!(cmd.output, "exit code: 0");
    }
}
