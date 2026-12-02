//! Extended Janet API for Agent tools, permission policies, compaction,
//! checkpoints (rewind/fork), todos, token usage, and inline edits.

use super::conv;
use super::with_editor;
use evil_janet::*;
use kernel::agent::CustomToolSpec;

unsafe extern "C-unwind" fn c_agent_register_tool(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let name = match conv::get_str(argc, argv, 0) {
            Some(s) if !s.trim().is_empty() => s,
            _ => conv::signal_err("agent/register-tool: tool name required"),
        };
        let description = conv::get_str(argc, argv, 1).unwrap_or_default();
        let parameters_json = conv::get_str(argc, argv, 2)
            .unwrap_or_else(|| r#"{"type":"object","properties":{}}"#.to_string());
        let command = match conv::get_str(argc, argv, 3) {
            Some(s) if !s.trim().is_empty() => s,
            _ => conv::signal_err("agent/register-tool: editor command name required"),
        };
        let requires_approval = if argc > 4 {
            janet_truthy(*argv.add(4)) != 0
        } else {
            true
        };
        ed.agent.register_custom_tool(CustomToolSpec {
            name,
            description,
            parameters_json,
            command,
            requires_approval,
        });
        conv::nil()
    })
}

unsafe extern "C-unwind" fn c_agent_unregister_tool(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let name = match conv::get_str(argc, argv, 0) {
            Some(s) => s,
            None => conv::signal_err("agent/unregister-tool: tool name required"),
        };
        conv::boolean(ed.agent.unregister_custom_tool(&name))
    })
}

unsafe extern "C-unwind" fn c_agent_list_tools(_argc: i32, _argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let arr = janet_wrap_array(janet_array(ed.agent.custom_tools.len() as i32));
        for spec in &ed.agent.custom_tools {
            let tbl = janet_wrap_table(janet_table(4));
            let t = janet_unwrap_table(tbl);
            janet_table_put(t, conv::keyword("name"), conv::string(&spec.name));
            janet_table_put(
                t,
                conv::keyword("description"),
                conv::string(&spec.description),
            );
            janet_table_put(t, conv::keyword("command"), conv::string(&spec.command));
            janet_table_put(
                t,
                conv::keyword("requires-approval"),
                conv::boolean(spec.requires_approval),
            );
            janet_array_push(janet_unwrap_array(arr), tbl);
        }
        arr
    })
}

unsafe extern "C-unwind" fn c_agent_allow_rule(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let pattern = match conv::get_str(argc, argv, 0) {
            Some(s) => s,
            None => conv::signal_err("agent/allow-rule: pattern string required"),
        };
        ed.agent.policy.add_allow_rule(pattern);
        conv::nil()
    })
}

unsafe extern "C-unwind" fn c_agent_deny_rule(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let pattern = match conv::get_str(argc, argv, 0) {
            Some(s) => s,
            None => conv::signal_err("agent/deny-rule: pattern string required"),
        };
        ed.agent.policy.add_deny_rule(pattern);
        conv::nil()
    })
}

unsafe extern "C-unwind" fn c_agent_compact(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let id = conv::get_int(argc, argv, 0).unwrap_or(-1) as u64;
        match kernel::agent::session_ops::compact_session(ed, id) {
            Ok(msg) => conv::string(&msg),
            Err(e) => conv::signal_err(&e),
        }
    })
}

unsafe extern "C-unwind" fn c_agent_rewind(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let id = conv::get_int(argc, argv, 0).unwrap_or(-1) as u64;
        let turn = conv::get_int(argc, argv, 1).map(|t| t.max(0) as usize);
        match kernel::agent::session_ops::rewind_to_turn(ed, id, turn) {
            Ok(msg) => conv::string(&msg),
            Err(e) => conv::signal_err(&e),
        }
    })
}

unsafe extern "C-unwind" fn c_agent_fork(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let id = conv::get_int(argc, argv, 0).unwrap_or(-1) as u64;
        let turn = conv::get_int(argc, argv, 1).map(|t| t.max(0) as usize);
        match kernel::agent::session_ops::fork_session_at_turn(ed, id, turn) {
            Ok(new_id) => conv::integer(new_id as i32),
            Err(e) => conv::signal_err(&e),
        }
    })
}

unsafe extern "C-unwind" fn c_agent_todos(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let id = conv::get_int(argc, argv, 0).unwrap_or(-1) as u64;
        let todos = ed
            .agent
            .sessions
            .get(&id)
            .map(|s| s.todos.as_slice())
            .unwrap_or(&[]);
        let arr = janet_wrap_array(janet_array(todos.len() as i32));
        for item in todos {
            let tbl = janet_wrap_table(janet_table(3));
            let t = janet_unwrap_table(tbl);
            janet_table_put(t, conv::keyword("id"), conv::string(&item.id));
            janet_table_put(t, conv::keyword("content"), conv::string(&item.content));
            janet_table_put(t, conv::keyword("status"), conv::string(&item.status));
            janet_array_push(janet_unwrap_array(arr), tbl);
        }
        arr
    })
}

unsafe extern "C-unwind" fn c_agent_usage(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let id = conv::get_int(argc, argv, 0).unwrap_or(-1) as u64;
        let usage = ed
            .agent
            .sessions
            .get(&id)
            .map(|s| s.usage.clone())
            .unwrap_or_default();
        let tbl = janet_wrap_table(janet_table(4));
        let t = janet_unwrap_table(tbl);
        janet_table_put(
            t,
            conv::keyword("input-tokens"),
            conv::integer(usage.input_tokens as i32),
        );
        janet_table_put(
            t,
            conv::keyword("output-tokens"),
            conv::integer(usage.output_tokens as i32),
        );
        janet_table_put(
            t,
            conv::keyword("context-window"),
            conv::integer(usage.context_window as i32),
        );
        janet_table_put(
            t,
            conv::keyword("fill-percent"),
            conv::integer(usage.fill_percent() as i32),
        );
        tbl
    })
}

unsafe extern "C-unwind" fn c_agent_inline_edit(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let instruction = match conv::get_str(argc, argv, 0) {
            Some(s) if !s.trim().is_empty() => s,
            _ => conv::signal_err("agent/inline-edit: instruction required"),
        };
        let file_path = conv::get_str(argc, argv, 1);
        let selected = conv::get_str(argc, argv, 2);
        match kernel::agent::session_ops::start_inline_edit(
            ed,
            &instruction,
            selected.as_deref(),
            file_path.as_deref(),
        ) {
            Ok(id) => conv::integer(id as i32),
            Err(e) => conv::signal_err(&e),
        }
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"agent/register-tool".as_ptr() as *const _,
            cfun: Some(
                c_agent_register_tool as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Register a custom tool backed by an editor command".as_ptr()
                as *const _,
        },
        JanetReg {
            name: c"agent/unregister-tool".as_ptr() as *const _,
            cfun: Some(
                c_agent_unregister_tool as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Unregister a previously registered custom agent tool".as_ptr()
                as *const _,
        },
        JanetReg {
            name: c"agent/list-tools".as_ptr() as *const _,
            cfun: Some(c_agent_list_tools as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"List all registered custom agent tools".as_ptr() as *const _,
        },
        JanetReg {
            name: c"agent/allow-rule".as_ptr() as *const _,
            cfun: Some(c_agent_allow_rule as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Add a glob permission allow rule for agent tool calls".as_ptr()
                as *const _,
        },
        JanetReg {
            name: c"agent/deny-rule".as_ptr() as *const _,
            cfun: Some(c_agent_deny_rule as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Add a glob permission deny rule for agent tool calls".as_ptr()
                as *const _,
        },
        JanetReg {
            name: c"agent/compact".as_ptr() as *const _,
            cfun: Some(c_agent_compact as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Compact older messages in an agent session".as_ptr() as *const _,
        },
        JanetReg {
            name: c"agent/rewind".as_ptr() as *const _,
            cfun: Some(c_agent_rewind as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Rewind an agent session and its files to an earlier turn".as_ptr()
                as *const _,
        },
        JanetReg {
            name: c"agent/fork".as_ptr() as *const _,
            cfun: Some(c_agent_fork as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Fork an agent session into a new session".as_ptr() as *const _,
        },
        JanetReg {
            name: c"agent/todos".as_ptr() as *const _,
            cfun: Some(c_agent_todos as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Return the live checklist items for an agent session".as_ptr()
                as *const _,
        },
        JanetReg {
            name: c"agent/usage".as_ptr() as *const _,
            cfun: Some(c_agent_usage as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Return token usage and context-window fill stats for a session"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"agent/inline-edit".as_ptr() as *const _,
            cfun: Some(
                c_agent_inline_edit as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Start an inline edit agent session for a buffer or selection".as_ptr()
                as *const _,
        },
    ]
}
