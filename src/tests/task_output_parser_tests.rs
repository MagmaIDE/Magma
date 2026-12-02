//! Pure Rust tests for structured task output parsing and fallback behavior.

use std::path::Path;

use kernel::runtime::{BackgroundEvent, process_background_event};
use kernel::state::Editor;
use kernel::storage::disk::DiskFileSystem;
use kernel::task::{
    Event as TaskEvent, TaskItemKind, TaskOutcome, TaskParseInput, fallback_parse, format_duration,
    resolve_item_paths,
};

fn make_editor() -> Editor {
    Editor::new(Box::new(DiskFileSystem::new()))
}

#[test]
fn fallback_parse_clean_success_produces_success_outcome() {
    let input = TaskParseInput {
        name: "build".into(),
        command: "make".into(),
        args: vec!["all".into()],
        exit_code: 0,
        stdout: "All targets up to date.\n".into(),
        stderr: String::new(),
        duration_ms: 420,
        cwd: Some("/repo".into()),
    };
    let res = fallback_parse(&input, Path::new("/repo"));
    assert_eq!(res.outcome, TaskOutcome::Success);
    assert_eq!(res.title, "build succeeded");
    assert_eq!(res.summary, "420ms");
    assert!(res.items.is_empty());
}

#[test]
fn fallback_parse_failure_with_diagnostics_extracts_clickable_errors() {
    let input = TaskParseInput {
        name: "make".into(),
        command: "make".into(),
        args: vec![],
        exit_code: 2,
        stdout: String::new(),
        stderr: "src/main.c:12:5: error: expected ';'\n".into(),
        duration_ms: 1500,
        cwd: Some("/repo".into()),
    };
    let res = fallback_parse(&input, Path::new("/repo"));
    assert_eq!(res.outcome, TaskOutcome::Failed);
    assert_eq!(res.title, "make failed");
    assert_eq!(res.items.len(), 1);
    assert_eq!(res.items[0].kind, TaskItemKind::Error);
    assert_eq!(res.items[0].path.as_deref(), Some("/repo/src/main.c"));
    assert_eq!(res.items[0].line, Some(12));
}

#[test]
fn fallback_parse_failure_without_diagnostics_hides_extra_lines_in_details() {
    let input = TaskParseInput {
        name: "deploy".into(),
        command: "sh".into(),
        args: vec!["deploy.sh".into()],
        exit_code: 1,
        stdout: String::new(),
        stderr: "Fatal: missing API key\nstack line 1\nstack line 2\n".into(),
        duration_ms: 80,
        cwd: None,
    };
    let res = fallback_parse(&input, Path::new(""));
    assert_eq!(res.outcome, TaskOutcome::Failed);
    assert_eq!(res.items.len(), 1);
    assert_eq!(res.items[0].title, "Fatal: missing API key");
    assert!(res.items[0].details.contains("stack line 1"));
    assert!(res.items[0].details.contains("stack line 2"));
}

#[test]
fn resolve_item_paths_joins_relative_paths() {
    let mut res = fallback_parse(
        &TaskParseInput {
            name: "t".into(),
            command: "x".into(),
            args: vec![],
            exit_code: 0,
            stdout: String::new(),
            stderr: String::new(),
            duration_ms: 10,
            cwd: None,
        },
        Path::new(""),
    );
    res.items.push(kernel::task::TaskResultItem {
        kind: TaskItemKind::Error,
        title: "boom".into(),
        subtitle: String::new(),
        path: Some("src/lib.rs".into()),
        line: Some(7),
        details: String::new(),
    });
    resolve_item_paths(&mut res, Some(Path::new("/proj")));
    assert_eq!(res.items[0].path.as_deref(), Some("/proj/src/lib.rs"));
}

#[test]
fn run_completed_populates_last_task_result() {
    let mut ed = make_editor();
    let id = ed
        .task_scheduler
        .define("check".into(), "make".into(), Default::default(), vec![]);
    if let Some(t) = ed.task_scheduler.tasks.get_mut(&id) {
        t.status = kernel::task::TaskStatus::Running;
    }
    process_background_event(
        &mut ed,
        BackgroundEvent::Task(TaskEvent::RunCompleted {
            id,
            run_id: 0,
            exit_code: 0,
            stdout: "ok\n".into(),
            stderr: String::new(),
            duration_ms: 120,
        }),
    );
    let res = ed.last_task_result.as_ref().expect("last_task_result set");
    assert_eq!(res.outcome, TaskOutcome::Success);
    assert_eq!(res.task_name, "check");
    assert_eq!(format_duration(res.duration_ms), "120ms");
}

#[test]
fn task_history_tracks_all_runs_and_supports_select_and_close() {
    let mut ed = make_editor();
    let id1 = ed
        .task_scheduler
        .define("build".into(), "make".into(), Default::default(), vec![]);
    let id2 = ed.task_scheduler.define(
        "test".into(),
        "make test".into(),
        Default::default(),
        vec![],
    );
    if let Some(t) = ed.task_scheduler.tasks.get_mut(&id1) {
        t.status = kernel::task::TaskStatus::Running;
    }
    process_background_event(
        &mut ed,
        BackgroundEvent::Task(TaskEvent::OutputLine {
            id: id1,
            stream: "stdout".into(),
            line: "building...".into(),
        }),
    );
    assert_eq!(ed.task_history.runs.len(), 1);
    assert_eq!(ed.task_history.runs[0].outcome, TaskOutcome::Running);

    process_background_event(
        &mut ed,
        BackgroundEvent::Task(TaskEvent::RunCompleted {
            id: id1,
            run_id: 0,
            exit_code: 0,
            stdout: "done\n".into(),
            stderr: String::new(),
            duration_ms: 100,
        }),
    );
    assert_eq!(
        ed.task_history.runs.len(),
        1,
        "completed run updates running slot in-place"
    );
    assert_eq!(ed.task_history.runs[0].outcome, TaskOutcome::Success);

    if let Some(t) = ed.task_scheduler.tasks.get_mut(&id2) {
        t.status = kernel::task::TaskStatus::Running;
    }
    process_background_event(
        &mut ed,
        BackgroundEvent::Task(TaskEvent::RunCompleted {
            id: id2,
            run_id: 0,
            exit_code: 1,
            stdout: String::new(),
            stderr: "boom\n".into(),
            duration_ms: 50,
        }),
    );
    assert_eq!(ed.task_history.runs.len(), 2);
    assert_eq!(ed.task_history.active, Some(1));
    assert_eq!(ed.task_history.active_run().unwrap().task_name, "test");

    assert!(ed.task_history.select(0));
    assert_eq!(ed.task_history.active_run().unwrap().task_name, "build");

    assert!(ed.task_history.remove(0));
    assert_eq!(ed.task_history.runs.len(), 1);
    assert_eq!(ed.task_history.active_run().unwrap().task_name, "test");
}
