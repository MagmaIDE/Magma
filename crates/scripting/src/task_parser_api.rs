//! Janet API for plugin-defined task output parsers.
//!
//! Registered C functions:
//!   (task/register-parser id matcher parser-fn) → nil
//!   (task/unregister-parser id)                 → bool
//!   (task/parsers)                              → array of parser ids
//!   (task/parse-output ctx)                     → parsed result table or nil

use std::path::Path;
use std::sync::{LazyLock, Mutex};

use evil_janet::*;
use kernel::task::{TaskItemKind, TaskOutcome, TaskParseInput, TaskResult, TaskResultItem};

use super::conv;
use super::extension_api::ExecContext;
use super::jtable;

#[derive(Clone, Copy)]
struct JanetSend(Janet);
unsafe impl Send for JanetSend {}
unsafe impl Sync for JanetSend {}

enum ParserMatcher {
    Programs(Vec<String>),
    Predicate(JanetSend),
}

struct RegisteredParser {
    id: String,
    matcher: ParserMatcher,
    parse_fn: JanetSend,
    ctx: ExecContext,
}

static TASK_PARSERS: LazyLock<Mutex<Vec<RegisteredParser>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));

/// Drop all registered parsers — called at the start of `init_vm`.
pub fn reset_task_parsers() {
    if let Ok(mut parsers) = TASK_PARSERS.lock() {
        for p in parsers.drain(..) {
            unsafe {
                if let ParserMatcher::Predicate(JanetSend(v)) = p.matcher {
                    janet_gcunroot(v);
                }
                janet_gcunroot(p.parse_fn.0);
            }
        }
    }
}

fn program_matches(command: &str, expected: &str) -> bool {
    let first = command.split_whitespace().next().unwrap_or("");
    if first == expected {
        return true;
    }
    Path::new(first)
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| name == expected)
}

unsafe fn call_janet_fn1(fn_val: Janet, arg: Janet, ctx: ExecContext) -> Option<Janet> {
    let mut result = None;
    super::extension_api::with_context(ctx, || unsafe {
        let func = janet_unwrap_function(fn_val);
        let args = [arg];
        let fiber = janet_fiber(func, 64, 1, args.as_ptr());
        if fiber.is_null() {
            return;
        }
        let mut out: Janet = std::mem::zeroed();
        let sig = janet_continue(fiber, janet_wrap_nil(), &mut out);
        if sig == JanetSignal_JANET_SIGNAL_OK {
            result = Some(out);
        }
    });
    result
}

type ParserSnapshot = (Option<Vec<String>>, Option<Janet>, Janet, ExecContext);

unsafe fn run_parsers_on_janet_ctx(ctx_val: Janet) -> Option<Janet> {
    let command = unsafe { jtable::get_str(ctx_val, "command") }.unwrap_or_default();
    let snapshot: Vec<ParserSnapshot> = {
        let guard = TASK_PARSERS.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .iter()
            .rev()
            .map(|p| match &p.matcher {
                ParserMatcher::Programs(progs) => {
                    (Some(progs.clone()), None, p.parse_fn.0, p.ctx.clone())
                }
                ParserMatcher::Predicate(JanetSend(v)) => {
                    (None, Some(*v), p.parse_fn.0, p.ctx.clone())
                }
            })
            .collect()
    };

    for (progs, pred, parse_fn, exec_ctx) in snapshot {
        let matched = if let Some(progs) = progs {
            progs.iter().any(|p| program_matches(&command, p))
        } else if let Some(pred_fn) = pred {
            unsafe {
                call_janet_fn1(pred_fn, ctx_val, exec_ctx.clone())
                    .is_some_and(|v| janet_truthy(v) != 0)
            }
        } else {
            false
        };
        if !matched {
            continue;
        }
        if let Some(out) = unsafe { call_janet_fn1(parse_fn, ctx_val, exec_ctx) }
            && unsafe { jtable::is_spec(out) }
        {
            return Some(out);
        }
    }
    None
}

unsafe fn build_ctx_table(input: &TaskParseInput) -> Janet {
    unsafe {
        let tbl = janet_wrap_table(janet_table(8));
        let t = janet_unwrap_table(tbl);
        janet_table_put(t, conv::keyword("name"), conv::string(&input.name));
        janet_table_put(t, conv::keyword("command"), conv::string(&input.command));
        let args_arr = janet_wrap_array(janet_array(input.args.len() as i32));
        for a in &input.args {
            janet_array_push(janet_unwrap_array(args_arr), conv::string(a));
        }
        janet_table_put(t, conv::keyword("args"), args_arr);
        janet_table_put(
            t,
            conv::keyword("exit-code"),
            conv::integer(input.exit_code),
        );
        janet_table_put(t, conv::keyword("stdout"), conv::string(&input.stdout));
        janet_table_put(t, conv::keyword("stderr"), conv::string(&input.stderr));
        janet_table_put(
            t,
            conv::keyword("duration-ms"),
            conv::integer(input.duration_ms as i32),
        );
        if let Some(cwd) = &input.cwd {
            janet_table_put(t, conv::keyword("cwd"), conv::string(cwd));
        }
        tbl
    }
}

unsafe fn decode_task_result(spec: Janet, input: &TaskParseInput) -> TaskResult {
    unsafe {
        let outcome = match jtable::get_str(spec, "status").as_deref() {
            Some("success") | Some("ok") => TaskOutcome::Success,
            Some("warning") => TaskOutcome::Warning,
            Some("failed") | Some("error") => TaskOutcome::Failed,
            Some("running") => TaskOutcome::Running,
            _ => {
                if input.exit_code == 0 {
                    TaskOutcome::Success
                } else {
                    TaskOutcome::Failed
                }
            }
        };
        let kind = jtable::get_str(spec, "kind").unwrap_or_else(|| "task".to_string());
        let title = jtable::get_str(spec, "title").unwrap_or_else(|| {
            if outcome == TaskOutcome::Success {
                format!("{} succeeded", input.name)
            } else {
                format!("{} failed", input.name)
            }
        });
        let summary = jtable::get_str(spec, "summary").unwrap_or_default();
        let duration_ms = jtable::get_int(spec, "duration-ms")
            .map(|d| d.max(0) as u64)
            .unwrap_or(input.duration_ms);
        let raw_output = jtable::get_str(spec, "raw-output").unwrap_or_default();

        let mut items = Vec::new();
        if let Some(specs) = jtable::get_spec_array(spec, "items") {
            for item_spec in specs {
                let item_kind = match jtable::get_str(item_spec, "kind").as_deref() {
                    Some("error") => TaskItemKind::Error,
                    Some("warning") => TaskItemKind::Warning,
                    Some("test-pass") => TaskItemKind::TestPass,
                    Some("test-fail") => TaskItemKind::TestFail,
                    Some("test-skip") => TaskItemKind::TestSkip,
                    _ => TaskItemKind::Info,
                };
                let item_title = jtable::get_str(item_spec, "title").unwrap_or_default();
                let subtitle = jtable::get_str(item_spec, "subtitle").unwrap_or_default();
                let path = jtable::get_str(item_spec, "path").filter(|p| !p.is_empty());
                let line = jtable::get_int(item_spec, "line")
                    .filter(|&l| l > 0)
                    .map(|l| l as usize);
                let details = jtable::get_str(item_spec, "details").unwrap_or_default();
                items.push(TaskResultItem {
                    kind: item_kind,
                    title: item_title,
                    subtitle,
                    path,
                    line,
                    details,
                });
            }
        }

        TaskResult {
            task_id: 0,
            task_name: input.name.clone(),
            command: kernel::task::full_command(&input.command, &input.args),
            outcome,
            kind,
            title,
            summary,
            exit_code: Some(input.exit_code),
            duration_ms,
            items,
            raw_output,
        }
    }
}

/// Called from `JanetRuntime::parse_task_output` inside a `scoped_editor` block.
pub(crate) fn parse_task_output_scoped(input: &TaskParseInput) -> Option<TaskResult> {
    if TASK_PARSERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_empty()
    {
        return None;
    }
    unsafe {
        let ctx = build_ctx_table(input);
        janet_gcroot(ctx);
        let parsed = run_parsers_on_janet_ctx(ctx);
        janet_gcunroot(ctx);
        parsed.map(|spec| decode_task_result(spec, input))
    }
}

// ── C functions ──────────────────────────────────────────────────────────────

/// (task/register-parser id matcher parser-fn) → nil
unsafe extern "C-unwind" fn c_task_register_parser(argc: i32, argv: *mut Janet) -> Janet {
    unsafe {
        if argc < 3 {
            conv::signal_err("task/register-parser requires id, matcher, and parser-fn");
        }
        let id = match conv::get_str(argc, argv, 0) {
            Some(s) if !s.is_empty() => s,
            _ => conv::signal_err("task/register-parser: id must be a non-empty string"),
        };
        let matcher_val = *argv.add(1);
        let matcher = if janet_checktype(matcher_val, JanetType_JANET_FUNCTION) != 0 {
            janet_gcroot(matcher_val);
            ParserMatcher::Predicate(JanetSend(matcher_val))
        } else if let Some(s) = conv::get_str(argc, argv, 1) {
            ParserMatcher::Programs(vec![s])
        } else if let Some(arr) = conv::get_str_array(argc, argv, 1) {
            ParserMatcher::Programs(arr)
        } else {
            conv::signal_err(
                "task/register-parser: matcher must be a string, array of strings, or function",
            );
        };
        let parse_fn = *argv.add(2);
        if janet_checktype(parse_fn, JanetType_JANET_FUNCTION) == 0 {
            if let ParserMatcher::Predicate(JanetSend(v)) = matcher {
                janet_gcunroot(v);
            }
            conv::signal_err("task/register-parser: parser-fn must be a function");
        }
        janet_gcroot(parse_fn);
        let ctx = super::extension_api::current_context();

        let mut guard = TASK_PARSERS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pos) = guard.iter().position(|p| p.id == id) {
            let old = guard.remove(pos);
            if let ParserMatcher::Predicate(JanetSend(v)) = old.matcher {
                janet_gcunroot(v);
            }
            janet_gcunroot(old.parse_fn.0);
        }
        guard.push(RegisteredParser {
            id,
            matcher,
            parse_fn: JanetSend(parse_fn),
            ctx,
        });
        conv::nil()
    }
}

/// (task/unregister-parser id) → bool
unsafe extern "C-unwind" fn c_task_unregister_parser(argc: i32, argv: *mut Janet) -> Janet {
    unsafe {
        let Some(id) = conv::get_str(argc, argv, 0) else {
            return conv::boolean(false);
        };
        let mut guard = TASK_PARSERS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pos) = guard.iter().position(|p| p.id == id) {
            let old = guard.remove(pos);
            if let ParserMatcher::Predicate(JanetSend(v)) = old.matcher {
                janet_gcunroot(v);
            }
            janet_gcunroot(old.parse_fn.0);
            conv::boolean(true)
        } else {
            conv::boolean(false)
        }
    }
}

/// (task/parsers) → array of registered parser ids
unsafe extern "C-unwind" fn c_task_parsers(_argc: i32, _argv: *mut Janet) -> Janet {
    unsafe {
        let guard = TASK_PARSERS.lock().unwrap_or_else(|e| e.into_inner());
        let arr = janet_wrap_array(janet_array(guard.len() as i32));
        for p in guard.iter() {
            janet_array_push(janet_unwrap_array(arr), conv::string(&p.id));
        }
        arr
    }
}

/// (task/parse-output ctx) → parsed result table or nil
unsafe extern "C-unwind" fn c_task_parse_output(argc: i32, argv: *mut Janet) -> Janet {
    unsafe {
        if argc < 1 || !jtable::is_spec(*argv) {
            conv::signal_err("task/parse-output requires a context table or struct");
        }
        let ctx_val = *argv;
        run_parsers_on_janet_ctx(ctx_val).unwrap_or_else(conv::nil)
    }
}

// ── Registration ─────────────────────────────────────────────────────────────

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"task/register-parser".as_ptr() as *const _,
            cfun: Some(
                c_task_register_parser as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Register a task output parser (id, program/programs/predicate, parser-fn)".as_ptr() as *const _,
        },
        JanetReg {
            name: c"task/unregister-parser".as_ptr() as *const _,
            cfun: Some(
                c_task_unregister_parser as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Unregister a task output parser by id; returns true if removed".as_ptr() as *const _,
        },
        JanetReg {
            name: c"task/parsers".as_ptr() as *const _,
            cfun: Some(c_task_parsers as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Return an array of registered task output parser ids".as_ptr() as *const _,
        },
        JanetReg {
            name: c"task/parse-output".as_ptr() as *const _,
            cfun: Some(c_task_parse_output as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Run registered task output parsers on a context table and return the first parsed result or nil".as_ptr() as *const _,
        },
    ]
}
