//! Debugger commands for the Debug tool window.
//!
//! The lifecycle verbs (continue, step, pause) stay in Janet; these are the
//! primitives the redesigned Debug panel needs that had no command surface:
//! expanding a variables node, selecting a stack frame, and per-breakpoint
//! enable/remove from the breakpoints list.

use crate::command::args::{ArgSpec, ArgType, ArgValue};
use crate::state::Editor;

pub(super) fn register(editor: &mut Editor) {
    let cmds = &mut editor.commands;

    cmds.register_fn(
        "dbg-expand",
        "Fetch the child variables of a variables reference (Debug panel)",
        vec![ArgSpec::new("reference", ArgType::Integer)],
        |editor, args| {
            let r = args
                .get("reference")
                .and_then(|a| a.as_integer())
                .ok_or_else(|| "a variables reference is required".to_string())?;
            let sid = active_session(editor)?;
            crate::runtime_dap::request_variables(editor, sid, r);
            Ok(())
        },
    );

    cmds.register_fn(
        "dbg-frame",
        "Select the stack frame whose scopes the Debug panel inspects",
        vec![ArgSpec::new("frame", ArgType::Integer)],
        |editor, args| {
            let frame_id = args
                .get("frame")
                .and_then(|a| a.as_integer())
                .filter(|&i| i >= 0)
                .map(|i| i as u64)
                .ok_or_else(|| "a frame id is required".to_string())?;
            let sid = active_session(editor)?;
            let session = editor
                .debug
                .sessions
                .get_mut(&sid)
                .ok_or_else(|| "no active debug session".to_string())?;
            if !session.frames.iter().any(|f| f.id == frame_id) {
                return Err("no such frame in the current stack".to_string());
            }
            session.selected_frame = Some(frame_id);
            crate::script_runtime::send_dap_command(
                editor,
                sid,
                "scopes",
                &format!(r#"{{"frameId":{frame_id}}}"#),
            );
            crate::runtime_dap::evaluate_watches_for_frame(editor, sid, frame_id);
            Ok(())
        },
    );

    cmds.register_fn(
        "dbg-bp-enable",
        "Enable or disable the breakpoints at a file line (Debug panel)",
        vec![
            ArgSpec::new("path", ArgType::Path),
            ArgSpec::new("line", ArgType::Integer),
            ArgSpec::new("enabled", ArgType::Boolean),
        ],
        |editor, args| {
            let (path, line, enabled) = bp_args(args)?;
            crate::debug::set_breakpoint_enabled(editor, &path, line, enabled);
            Ok(())
        },
    );

    cmds.register_fn(
        "dbg-bp-remove",
        "Remove the breakpoints at a file line (Debug panel)",
        vec![
            ArgSpec::new("path", ArgType::Path),
            ArgSpec::new("line", ArgType::Integer),
        ],
        |editor, args| {
            let (path, line, _) = bp_args(args)?;
            crate::debug::remove_breakpoints_at(editor, &path, line);
            Ok(())
        },
    );

    cmds.register_fn(
        "dbg-bp-edit",
        "Update condition, hit condition, and log message for breakpoints at a file line",
        vec![
            ArgSpec::new("path", ArgType::Path),
            ArgSpec::new("line", ArgType::Integer),
            ArgSpec::optional("condition", ArgType::String, ArgValue::String(String::new())),
            ArgSpec::optional("hit_condition", ArgType::String, ArgValue::String(String::new())),
            ArgSpec::optional("log_message", ArgType::String, ArgValue::String(String::new())),
        ],
        |editor, args| {
            let (path, line, _) = bp_args(args)?;
            let opt_str = |k: &str| {
                args.get(k)
                    .and_then(|a| a.as_string())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            };
            crate::debug::set_breakpoint_condition(editor, &path, line, opt_str("condition"));
            crate::debug::set_breakpoint_hit_condition(
                editor,
                &path,
                line,
                opt_str("hit_condition"),
            );
            crate::debug::set_breakpoint_log_message(editor, &path, line, opt_str("log_message"));
            Ok(())
        },
    );

    cmds.register_fn(
        "dbg-exception-filters",
        "Set active DAP exception breakpoint filters (comma-separated)",
        vec![ArgSpec::new("filters", ArgType::String)],
        |editor, args| {
            let raw = args
                .get("filters")
                .and_then(|a| a.as_string())
                .unwrap_or("");
            let filters: Vec<String> = raw
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            editor.debug.exception_filters = filters.clone();
            if let Some(sid) = editor.debug.active_session {
                let payload = serde_json::json!({ "filters": filters }).to_string();
                crate::script_runtime::send_dap_command(
                    editor,
                    sid,
                    "setExceptionBreakpoints",
                    &payload,
                );
            }
            Ok(())
        },
    );

    cmds.register_fn(
        "dbg-eval",
        "Evaluate an expression in the active debug session REPL",
        vec![ArgSpec::new("expr", ArgType::String)],
        |editor, args| {
            let expr = args
                .get("expr")
                .and_then(|a| a.as_string())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "an expression is required".to_string())?;
            let sid = active_session(editor)?;
            let frame_id = editor
                .debug
                .sessions
                .get(&sid)
                .and_then(|s| s.selected_frame.or_else(|| s.frames.first().map(|f| f.id)));
            if let Some(session) = editor.debug.sessions.get_mut(&sid) {
                session.console.push(format!("> {expr}"));
            }
            let payload = match frame_id {
                Some(fid) => serde_json::json!({
                    "expression": expr,
                    "frameId": fid,
                    "context": "repl",
                }),
                None => serde_json::json!({
                    "expression": expr,
                    "context": "repl",
                }),
            };
            crate::script_runtime::send_dap_command(editor, sid, "evaluate", &payload.to_string());
            Ok(())
        },
    );

    cmds.register_fn(
        "dbg-read-memory",
        "Read debuggee memory at an address via DAP readMemory",
        vec![
            ArgSpec::new("address", ArgType::String),
            ArgSpec::optional("count", ArgType::Integer, ArgValue::Integer(64)),
        ],
        |editor, args| {
            let address = args
                .get("address")
                .and_then(|a| a.as_string())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "a memory address is required".to_string())?;
            let count = args
                .get("count")
                .and_then(|a| a.as_integer())
                .unwrap_or(64)
                .clamp(1, 4096);
            let sid = active_session(editor)?;
            let payload = serde_json::json!({
                "memoryReference": address,
                "count": count,
            });
            crate::script_runtime::send_dap_command(editor, sid, "readMemory", &payload.to_string());
            Ok(())
        },
    );

    cmds.register_fn(
        "dbg-disassemble",
        "Disassemble instructions at an address via DAP disassemble",
        vec![
            ArgSpec::new("address", ArgType::String),
            ArgSpec::optional("count", ArgType::Integer, ArgValue::Integer(64)),
        ],
        |editor, args| {
            let address = args
                .get("address")
                .and_then(|a| a.as_string())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "a memory address is required".to_string())?;
            let count = args
                .get("count")
                .and_then(|a| a.as_integer())
                .unwrap_or(24)
                .clamp(1, 256);
            let sid = active_session(editor)?;
            let payload = serde_json::json!({
                "memoryReference": address,
                "instructionCount": count,
            });
            crate::script_runtime::send_dap_command(
                editor,
                sid,
                "disassemble",
                &payload.to_string(),
            );
            Ok(())
        },
    );
}

fn active_session(editor: &Editor) -> Result<u64, String> {
    editor
        .debug
        .active_session
        .ok_or_else(|| "no active debug session".to_string())
}

/// The breakpoint commands share (path, 1-based line) plus an optional
/// enabled flag consumed only by `dbg-bp-enable`.
fn bp_args(
    args: &std::collections::HashMap<String, ArgValue>,
) -> Result<(String, usize, bool), String> {
    let path = args
        .get("path")
        .and_then(|a| a.as_string())
        .map(str::to_string)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "a path is required".to_string())?;
    let line = args
        .get("line")
        .and_then(|a| a.as_integer())
        .filter(|&l| l > 0)
        .map(|l| l as usize)
        .ok_or_else(|| "a 1-based line is required".to_string())?;
    let enabled = args
        .get("enabled")
        .and_then(|a| a.as_bool())
        .unwrap_or(true);
    Ok((path, line, enabled))
}
