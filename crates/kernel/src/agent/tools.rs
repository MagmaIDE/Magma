//! Agent tool execution and environment inspection primitives.

use std::collections::HashMap;
use std::path::Path;

use agent::llm::{self, ToolCall};
use serde_json::{Value, json};

use crate::command::args::ArgValue;
use crate::command::execute_command;
use crate::state::Editor;

/// Editor commands that never mutate files or spawn processes.  Every name
/// here must be a registered command: an exempt command that is not
/// registered falls through execute_tool's shell fallback and would run
/// without approval.
pub const APPROVAL_EXEMPT_COMMANDS: &[&str] = &["find-files", "search-buffer"];

pub fn requires_approval(call: &ToolCall) -> bool {
    match call.name.as_str() {
        "read_active_buffer"
        | "get_diagnostics"
        | "workspace_diagnostics"
        | "get_symbols"
        | "grep_search"
        | "find_files"
        | "todo_write"
        | "spawn_subagent"
        | "list_editor_commands"
        | "read_file"
        | "list_directory" => false,
        "write_file" | "edit_file" => true,
        "run_command" | "shell_command" | "bash" | "terminal" | "exec" => true,
        "run_editor_command" => {
            let args: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
            match args.get("command").and_then(Value::as_str) {
                Some(cmd) => !APPROVAL_EXEMPT_COMMANDS.contains(&cmd),
                None => true,
            }
        }
        _ => true,
    }
}

/// Evaluate whether a tool call requires approval, taking custom tool specs into account.
pub fn requires_approval_for_editor(ed: &Editor, call: &ToolCall) -> bool {
    if let Some(spec) = ed.agent.custom_tools.iter().find(|t| t.name == call.name) {
        return spec.requires_approval;
    }
    requires_approval(call)
}

/// Track observable side effects of an executed call for the session's file list.
pub fn record_side_effects(ed: &mut Editor, session_id: u64, call: &ToolCall) {
    let args: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
    match call.name.as_str() {
        "read_file" | "write_file" | "edit_file" => {
            if let Some(path) = args.get("path").and_then(Value::as_str) {
                ed.agent.record_file(session_id, path);
            }
        }
        "run_editor_command" => {
            let command = args.get("command").and_then(Value::as_str).unwrap_or("");
            if command == "open-file" {
                if let Some(path) = args
                    .get("args")
                    .and_then(|a| a.get("path"))
                    .and_then(Value::as_str)
                {
                    ed.agent.record_file(session_id, path);
                }
            }
        }
        _ => {}
    }
}

/// Human-readable one-liner for a tool call.
pub fn tool_summary(call: &ToolCall) -> String {
    let args: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
    match call.name.as_str() {
        "run_command" | "shell_command" | "bash" | "terminal" | "exec" => {
            let cmd = args
                .get("command")
                .or_else(|| args.get("cmd"))
                .and_then(Value::as_str)
                .unwrap_or("?");
            format!("$ {cmd}")
        }
        "read_file" => {
            let p = args.get("path").and_then(Value::as_str).unwrap_or("?");
            format!("read {p}")
        }
        "write_file" => {
            let p = args.get("path").and_then(Value::as_str).unwrap_or("?");
            format!("write {p}")
        }
        "edit_file" => {
            let p = args.get("path").and_then(Value::as_str).unwrap_or("?");
            format!("edit {p}")
        }
        "list_directory" => {
            let p = args.get("path").and_then(Value::as_str).unwrap_or(".");
            format!("ls {p}")
        }
        "grep_search" => {
            let pat = args.get("pattern").and_then(Value::as_str).unwrap_or("?");
            format!("grep {pat}")
        }
        "find_files" => {
            let pat = args.get("pattern").and_then(Value::as_str).unwrap_or("?");
            format!("find {pat}")
        }
        "workspace_diagnostics" => {
            let p = args.get("path").and_then(Value::as_str).unwrap_or("workspace");
            format!("diagnostics {p}")
        }
        "get_symbols" => {
            let q = args.get("query").and_then(Value::as_str).unwrap_or("*");
            format!("symbols {q}")
        }
        "todo_write" => {
            let n = args.get("todos").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
            format!("update checklist ({n} items)")
        }
        "spawn_subagent" => {
            let r = args.get("role").and_then(Value::as_str).unwrap_or("Researcher");
            format!("subagent: {r}")
        }
        "run_editor_command" => {
            let cmd = args.get("command").and_then(Value::as_str).unwrap_or("?");
            let rest = args.get("args").map(|a| a.to_string()).unwrap_or_default();
            if rest == "{}" || rest.is_empty() {
                cmd.to_string()
            } else {
                format!("{cmd} {rest}")
            }
        }
        _ => call.name.clone(),
    }
}

/// Run a shell command synchronously in the editor workspace root, capturing stdout and stderr.
pub fn run_shell_command_sync(ed: &Editor, cmd_str: &str) -> String {
    let root = ed
        .project_manager
        .project
        .root
        .as_deref()
        .unwrap_or(Path::new("."));

    #[cfg(target_os = "windows")]
    let res = std::process::Command::new("cmd")
        .args(["/C", cmd_str])
        .current_dir(root)
        .output();

    #[cfg(not(target_os = "windows"))]
    let res = std::process::Command::new("sh")
        .args(["-c", cmd_str])
        .current_dir(root)
        .output();

    match res {
        Ok(out) => {
            let code = out.status.code().unwrap_or(-1);
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let mut result = format!("exit code: {code}\n");
            if !stdout.trim().is_empty() {
                result.push_str(&format!("stdout:\n{stdout}\n"));
            }
            if !stderr.trim().is_empty() {
                result.push_str(&format!("stderr:\n{stderr}\n"));
            }
            if stdout.trim().is_empty() && stderr.trim().is_empty() {
                result.push_str("(no output)\n");
            }
            llm::truncate_for_context(&result)
        }
        Err(e) => format!("error executing '{cmd_str}': {e}"),
    }
}

/// If a buffer for `path` is currently open in the editor, update its content.
pub fn reload_buffer_if_open(ed: &mut Editor, path_str: &str, new_content: &str) {
    for (_, arc) in ed.buffers.iter() {
        let mut buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        if buf.path.as_deref() == Some(path_str) {
            let len = buf.len();
            buf.replace(0, len, new_content);
        }
    }
}

/// Execute one tool call on the foreground.
pub fn execute_tool(ed: &mut Editor, call: &ToolCall) -> String {
    let args: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
    match call.name.as_str() {
        "run_command" | "shell_command" | "bash" | "terminal" | "exec" => {
            let cmd = args
                .get("command")
                .or_else(|| args.get("cmd"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if cmd.trim().is_empty() {
                return "error: run_command requires a non-empty command".to_string();
            }
            run_shell_command_sync(ed, cmd)
        }
        "read_file" => {
            let Some(path_str) = args.get("path").and_then(Value::as_str) else {
                return "error: read_file requires a path".to_string();
            };
            let resolved = crate::project::resolve_path(
                ed.project_manager.project.root.as_deref(),
                path_str,
            );
            match std::fs::read_to_string(&resolved) {
                Ok(content) => {
                    let start_line = args
                        .get("start_line")
                        .and_then(Value::as_u64)
                        .unwrap_or(1)
                        .max(1) as usize;
                    let line_count = args
                        .get("line_count")
                        .and_then(Value::as_u64)
                        .map(|n| n as usize);
                    let lines: Vec<&str> = content.lines().collect();
                    let total = lines.len();
                    let end = match line_count {
                        Some(cnt) => (start_line + cnt - 1).min(total),
                        None => total,
                    };
                    let formatted = lines
                        .iter()
                        .enumerate()
                        .skip(start_line - 1)
                        .take(end.saturating_sub(start_line - 1))
                        .map(|(idx, line)| format!("{:4} | {}", idx + 1, line))
                        .collect::<Vec<_>>()
                        .join("\n");
                    llm::truncate_for_context(&format!(
                        "file: {path_str} (lines {start_line}..{end} of {total})\n{formatted}"
                    ))
                }
                Err(e) => format!("error reading '{path_str}': {e}"),
            }
        }
        "write_file" => {
            let Some(path_str) = args.get("path").and_then(Value::as_str) else {
                return "error: write_file requires a path".to_string();
            };
            let Some(content) = args.get("content").and_then(Value::as_str) else {
                return "error: write_file requires content".to_string();
            };
            let resolved = crate::project::resolve_path(
                ed.project_manager.project.root.as_deref(),
                path_str,
            );
            let path_obj = Path::new(&resolved);
            if let Some(parent) = path_obj.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match std::fs::write(path_obj, content) {
                Ok(()) => {
                    reload_buffer_if_open(ed, &resolved, content);
                    let mut msg = format!("ok: wrote {} bytes to {path_str}", content.len());
                    if let Some(diags) =
                        crate::agent::search_tools::diagnostics_for_path(ed, &resolved, path_str)
                    {
                        msg.push_str(&format!("\nDiagnostics for {path_str}:\n{diags}"));
                    }
                    msg
                }
                Err(e) => format!("error writing '{path_str}': {e}"),
            }
        }
        "edit_file" => {
            let Some(path_str) = args.get("path").and_then(Value::as_str) else {
                return "error: edit_file requires a path".to_string();
            };
            let Some(target) = args.get("target").and_then(Value::as_str) else {
                return "error: edit_file requires a target string to replace".to_string();
            };
            let Some(replacement) = args.get("replacement").and_then(Value::as_str) else {
                return "error: edit_file requires replacement content".to_string();
            };
            let replace_all = args
                .get("replace_all")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let resolved = crate::project::resolve_path(
                ed.project_manager.project.root.as_deref(),
                path_str,
            );
            let path_obj = Path::new(&resolved);
            match std::fs::read_to_string(path_obj) {
                Ok(content) => {
                    let occurrences = content.matches(target).count();
                    if occurrences == 0 {
                        return format!("error: target string not found in '{path_str}'");
                    }
                    if occurrences > 1 && !replace_all {
                        return format!(
                            "error: target string appeared {occurrences} times in '{path_str}'; provide more surrounding context or set replace_all=true"
                        );
                    }
                    let updated = if replace_all {
                        content.replace(target, replacement)
                    } else {
                        content.replacen(target, replacement, 1)
                    };
                    match std::fs::write(path_obj, &updated) {
                        Ok(()) => {
                            reload_buffer_if_open(ed, &resolved, &updated);
                            let mut msg = format!(
                                "ok: replaced {occurrences} occurrence(s) in '{path_str}'"
                            );
                            if let Some(diags) = crate::agent::search_tools::diagnostics_for_path(
                                ed,
                                &resolved,
                                path_str,
                            ) {
                                msg.push_str(&format!("\nDiagnostics for {path_str}:\n{diags}"));
                            }
                            msg
                        }
                        Err(e) => format!("error saving edited file '{path_str}': {e}"),
                    }
                }
                Err(e) => format!("error reading '{path_str}': {e}"),
            }
        }
        "grep_search" => {
            let pattern = args.get("pattern").and_then(Value::as_str).unwrap_or("");
            let path = args.get("path").and_then(Value::as_str);
            let ci = args
                .get("case_insensitive")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            crate::agent::search_tools::grep_search(ed, pattern, path, ci)
        }
        "find_files" => {
            let pattern = args.get("pattern").and_then(Value::as_str).unwrap_or("");
            let path = args.get("path").and_then(Value::as_str);
            crate::agent::search_tools::find_files(ed, pattern, path)
        }
        "workspace_diagnostics" => {
            let path = args.get("path").and_then(Value::as_str);
            crate::agent::search_tools::workspace_diagnostics(ed, path)
        }
        "get_symbols" => {
            let query = args.get("query").and_then(Value::as_str);
            crate::agent::search_tools::get_symbols(ed, query)
        }
        "list_directory" => {
            let path_str = args
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or(".");
            let resolved = crate::project::resolve_path(
                ed.project_manager.project.root.as_deref(),
                path_str,
            );
            match std::fs::read_dir(&resolved) {
                Ok(entries) => {
                    let mut items = Vec::new();
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                        if is_dir {
                            items.push(format!("{name}/"));
                        } else {
                            items.push(name);
                        }
                    }
                    items.sort();
                    if items.is_empty() {
                        format!("directory {path_str} is empty")
                    } else {
                        items.join("\n")
                    }
                }
                Err(e) => format!("error listing directory '{path_str}': {e}"),
            }
        }
        "read_active_buffer" => {
            let key = ed.focused_buffer_key();
            ed.buffers
                .get(key)
                .map(|arc| {
                    let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
                    let text = buf.slice(0, buf.len().min(65_536));
                    format!("buffer: {}\n{}", buf.name, llm::truncate_for_context(&text))
                })
                .unwrap_or_else(|| "no active buffer".to_string())
        }
        "get_diagnostics" => {
            let key = ed.focused_buffer_key();
            ed.buffers
                .get(key)
                .map(|arc| {
                    let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
                    let diags: Vec<String> = buf.diagnostic_strings();
                    if diags.is_empty() {
                        "no diagnostics".to_string()
                    } else {
                        diags.join("\n")
                    }
                })
                .unwrap_or_else(|| "no active buffer".to_string())
        }
        "list_editor_commands" => {
            let mut lines: Vec<String> = ed
                .commands
                .list_detailed()
                .into_iter()
                .map(|(name, desc, _has_args)| format!("{name}: {desc}"))
                .collect();
            lines.sort();
            lines.join("\n")
        }
        "run_editor_command" => {
            let Some(command) = args.get("command").and_then(Value::as_str) else {
                return "error: run_editor_command requires a command".to_string();
            };
            if command == "shell-command" {
                let cmd = args
                    .get("args")
                    .and_then(|a| a.get("command"))
                    .or_else(|| args.get("command_str"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                return run_shell_command_sync(ed, cmd);
            }
            if ed.commands.get_entry(command).is_none() && !command.starts_with(':') {
                return run_shell_command_sync(ed, command);
            }
            let mut cmd_args: HashMap<String, ArgValue> = HashMap::new();
            if let Some(obj) = args.get("args").and_then(Value::as_object) {
                for (k, v) in obj {
                    let val = match v {
                        Value::String(s) => s.clone(),
                        Value::Number(n) => n.to_string(),
                        Value::Bool(b) => b.to_string(),
                        other => other.to_string(),
                    };
                    cmd_args.insert(k.clone(), ArgValue::String(val));
                }
            }
            match execute_command(ed, command, &cmd_args) {
                Ok(()) => format!("ok: executed {command}"),
                Err(e) => format!("error: {e}"),
            }
        }
        other => {
            if let Some(spec) = ed
                .agent
                .custom_tools
                .iter()
                .find(|t| t.name == other)
                .cloned()
            {
                let mut cmd_args: HashMap<String, ArgValue> = HashMap::new();
                cmd_args.insert("arguments".into(), ArgValue::String(call.arguments.clone()));
                if let Some(obj) = args.as_object() {
                    for (k, v) in obj {
                        let val = match v {
                            Value::String(s) => s.clone(),
                            Value::Number(n) => n.to_string(),
                            Value::Bool(b) => b.to_string(),
                            other => other.to_string(),
                        };
                        cmd_args.insert(k.clone(), ArgValue::String(val));
                    }
                }
                match execute_command(ed, &spec.command, &cmd_args) {
                    Ok(()) => format!("ok: executed custom tool '{other}'"),
                    Err(e) => format!("error executing custom tool '{other}': {e}"),
                }
            } else {
                format!("error: unknown tool {other}")
            }
        }
    }
}

/// Session-aware tool execution (handles `todo_write` and `spawn_subagent`).
pub fn execute_tool_in_session(ed: &mut Editor, session_id: u64, call: &ToolCall) -> String {
    let args: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
    match call.name.as_str() {
        "todo_write" => {
            let items: Vec<agent::TodoItem> = args
                .get("todos")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|item| {
                            Some(agent::TodoItem {
                                id: item.get("id").and_then(Value::as_str)?.to_string(),
                                content: item.get("content").and_then(Value::as_str)?.to_string(),
                                status: item
                                    .get("status")
                                    .and_then(Value::as_str)
                                    .unwrap_or("pending")
                                    .to_string(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let count = items.len();
            ed.agent.set_todos(session_id, items);
            format!("ok: updated checklist with {count} item(s)")
        }
        "spawn_subagent" => {
            let role = args
                .get("role")
                .and_then(Value::as_str)
                .unwrap_or("Researcher");
            let prompt = args.get("prompt").and_then(Value::as_str).unwrap_or("");
            crate::agent::subagent::run_read_only_subagent(ed, session_id, role, prompt)
        }
        name if name.starts_with("mcp__") => match ed.mcp.call_tool(name, args) {
            Ok(out) => agent::llm::truncate_for_context(&out),
            Err(e) => format!("error: {e}"),
        },
        _ => execute_tool(ed, call),
    }
}
