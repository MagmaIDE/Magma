//! Pure Rust regression tests for task cancellation/generation guards,
//! multi-server LSP diagnostic provenance, project-switch semantic reset,
//! smart-case chunk search, and keymap persistence.

use std::sync::atomic::Ordering;

use crate::kernel::command::builtin::search_query::SearchQuery;
use crate::kernel::runtime::{BackgroundEvent, process_background_event};
use crate::kernel::semantic::{
    Diagnostic, DiagnosticSeverity, Event as LspEvent, Symbol, SymbolKind,
};
use crate::kernel::state::id::BufferId;
use crate::kernel::state::settings::{PersistedKeybind, load_settings_from, save_settings_to};
use crate::kernel::task::{Event as TaskEvent, TaskStatus};
use crate::kernel::text_engine::Buffer;
use crate::tests::helpers;

fn diag(msg: &str, line: usize) -> Diagnostic {
    Diagnostic {
        message: msg.to_string(),
        severity: DiagnosticSeverity::Error,
        line,
        column: 0,
        end_line: line,
        end_column: 5,
    }
}

#[test]
fn stale_task_completion_after_cancel_does_not_overwrite_quickfix_or_diagnostics() {
    let (mut ed, _bg, _rx) = helpers::editor_with_background();
    let buf_key = ed.create_buffer_from_str("main.rs", "fn main() {}\n");
    if let Some(arc) = ed.buffers.get_mut(buf_key) {
        arc.lock().unwrap_or_else(|e| e.into_inner()).path = Some("/repo/src/main.rs".into());
    }
    let id = ed.task_scheduler.define(
        "build".into(),
        "cargo check".into(),
        Default::default(),
        vec![],
    );
    ed.task_scheduler.tasks.get_mut(&id).unwrap().status = TaskStatus::Running;
    ed.task_scheduler.active_runs.insert(id, 42);

    // Seed an existing quickfix entry that must survive a stale completion.
    ed.quickfix_list.push(crate::kernel::task::QuickfixEntry {
        filename: "/repo/src/keep.rs".into(),
        line: 1,
        col: 1,
        severity: DiagnosticSeverity::Error,
        message: "keep me".into(),
    });

    ed.task_scheduler.cancel(id);
    assert_eq!(ed.task_scheduler.status(id), Some(&TaskStatus::Cancelled));

    process_background_event(
        &mut ed,
        BackgroundEvent::Task(TaskEvent::RunCompleted {
            id,
            run_id: 42,
            exit_code: 1,
            stdout: String::new(),
            stderr: "error: stale\n --> src/main.rs:1:1\n".into(),
            duration_ms: 10,
        }),
    );

    assert_eq!(ed.quickfix_list.len(), 1);
    assert_eq!(ed.quickfix_list[0].message, "keep me");
    assert_eq!(ed.task_scheduler.status(id), Some(&TaskStatus::Cancelled));
    assert!(ed.last_task_result.is_none());
}

#[test]
fn stale_run_id_after_relaunch_is_dropped() {
    let (mut ed, _bg, _rx) = helpers::editor_with_background();
    let id = ed.task_scheduler.define(
        "build".into(),
        "cargo check".into(),
        Default::default(),
        vec![],
    );
    ed.task_scheduler.tasks.get_mut(&id).unwrap().status = TaskStatus::Running;
    // Current active run is 2; an old completion from run 1 arrives late.
    ed.task_scheduler.active_runs.insert(id, 2);

    process_background_event(
        &mut ed,
        BackgroundEvent::Task(TaskEvent::RunCompleted {
            id,
            run_id: 1,
            exit_code: 0,
            stdout: "stale ok\n".into(),
            stderr: String::new(),
            duration_ms: 5,
        }),
    );

    assert_eq!(ed.task_scheduler.status(id), Some(&TaskStatus::Running));
    assert!(ed.last_task_result.is_none());
}

#[test]
fn task_cancel_marks_running_process_atomically() {
    let mut sched = crate::kernel::task::TaskScheduler::new();
    let id = sched.define("slow".into(), "sleep 10".into(), Default::default(), vec![]);
    sched.tasks.get_mut(&id).unwrap().status = TaskStatus::Running;
    let handle = std::sync::Arc::new(crate::kernel::task::scheduler::RunningProcess::default());
    sched.running.insert(id, handle.clone());
    sched.active_runs.insert(id, 1);

    sched.cancel(id);
    assert!(handle.cancelled.load(Ordering::SeqCst));
    assert!(!sched.active_runs.contains_key(&id));
    assert_eq!(sched.status(id), Some(&TaskStatus::Cancelled));
}

#[test]
fn multi_server_lsp_diagnostics_merge_without_clobbering() {
    let mut ed = helpers::make_editor();
    let key = ed.create_buffer_from_str("lib.rs", "fn a() {}\nfn b() {}\n");
    if let Some(arc) = ed.buffers.get_mut(key) {
        arc.lock().unwrap_or_else(|e| e.into_inner()).path = Some("/tmp/multi.rs".into());
    }

    process_background_event(
        &mut ed,
        BackgroundEvent::Lsp(LspEvent::Diagnostics {
            server: "rust-analyzer".into(),
            path: "/tmp/multi.rs".into(),
            version: None,
            diagnostics: vec![diag("ra error", 0)],
        }),
    );
    process_background_event(
        &mut ed,
        BackgroundEvent::Lsp(LspEvent::Diagnostics {
            server: "clippy".into(),
            path: "/tmp/multi.rs".into(),
            version: None,
            diagnostics: vec![diag("clippy warn", 1)],
        }),
    );

    let all = ed.semantic.diagnostics_for_path("/tmp/multi.rs");
    assert_eq!(all.len(), 2, "diagnostics from distinct servers must merge");
    let buf_diags = ed
        .buffers
        .get(key)
        .unwrap()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_diagnostics()
        .to_vec();
    assert_eq!(buf_diags.len(), 2);

    // Clearing clippy must preserve rust-analyzer's diagnostic.
    process_background_event(
        &mut ed,
        BackgroundEvent::Lsp(LspEvent::Diagnostics {
            server: "clippy".into(),
            path: "/tmp/multi.rs".into(),
            version: None,
            diagnostics: vec![],
        }),
    );
    let remaining = ed.semantic.diagnostics_for_path("/tmp/multi.rs");
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].message, "ra error");
}

#[test]
fn open_root_clears_stale_semantic_workspace_state() {
    let mut ed = helpers::make_editor();
    ed.semantic.symbol_index.add_symbols(
        "/old/a.rs",
        vec![Symbol {
            name: "old_fn".into(),
            kind: SymbolKind::Function,
            file: "/old/a.rs".into(),
            line: 0,
            column: 0,
            documentation: None,
        }],
    );
    ed.semantic
        .project_graph
        .add_file("/old/a.rs", "rust", vec!["old_fn".into()]);
    ed.semantic
        .update_diagnostics("/old/a.rs", vec![diag("old err", 0)]);

    let tmp = std::env::temp_dir().join(format!("magma-open-root-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    crate::kernel::project::open_root(&mut ed, tmp.to_str().unwrap()).unwrap();

    assert_eq!(ed.semantic.symbol_index.symbol_count(), 0);
    assert_eq!(ed.semantic.project_graph.file_count(), 0);
    assert!(ed.semantic.diagnostics.is_empty());
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn smart_case_ascii_literal_uses_chunk_scanner_not_regex() {
    let q = SearchQuery::compile("hello", false).unwrap();
    assert!(
        matches!(q, SearchQuery::LiteralAsciiCi(_)),
        "lowercase ASCII literal must use the chunk-scanned LiteralAsciiCi fast path"
    );
    let b = Buffer::from_string(BufferId(1), "t", "Hello world HELLO hello");
    assert_eq!(q.find_from(&b, 0), Some((0, 5)));
    assert_eq!(q.find_from(&b, 1), Some((12, 17)));
    assert_eq!(q.rfind_before(&b, 18), Some((12, 17)));
    assert_eq!(q.find_all(&b, 0, 10), vec![(0, 5), (12, 17), (18, 23)]);
}

#[test]
fn persisted_keybinds_round_trip_and_apply() {
    let dir = std::env::temp_dir().join(format!("magma-keybinds-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let mut ed = helpers::make_editor();
    ed.user_keybinds.push(PersistedKeybind {
        layer: "global".into(),
        old_key: "C-s".into(),
        new_key: "C-S-s".into(),
        command: "save-buffer".into(),
    });
    ed.user_keybinds.push(PersistedKeybind {
        layer: "normal".into(),
        old_key: "g g".into(),
        new_key: "g t".into(),
        command: "goto-top".into(),
    });
    save_settings_to(&dir, &ed);

    let mut restored = helpers::make_editor();
    load_settings_from(&dir, &mut restored);
    assert_eq!(restored.user_keybinds.len(), 2);
    assert_eq!(
        restored.keymaps.resolve("C-S-s").as_deref(),
        Some("save-buffer")
    );
    assert!(
        restored
            .keymaps
            .list_layer("normal")
            .iter()
            .any(|(k, cmd)| k == "g t" && cmd == "goto-top"),
        "normal layer keybind must be restored"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
