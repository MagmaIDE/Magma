#[macro_use]
mod helpers;

use kernel::runtime::{BackgroundEvent, process_background_event};
use kernel::task::{Event as TaskEvent, TaskItemKind, TaskOutcome, TaskStatus};

#[test]
fn task_register_and_unregister_parser() {
    janet_test!(ed, {
        let _ = ed;
        scripting::eval(
            r#"(task/register-parser "custom" "mytool"
                 (fn [ctx] @{:status :success :title "Custom ok" :summary "fast" :items @[]}))"#,
        );
        let list = scripting::eval_result(r#"(string/join (task/parsers) ",")"#).unwrap();
        assert!(
            list.contains("custom"),
            "registered parser must be listed: {list}"
        );

        let title = scripting::eval_result(
            r#"((task/parse-output @{:command "mytool" :args @[] :exit-code 0 :stdout "" :stderr "" :duration-ms 50}) :title)"#,
        )
        .unwrap();
        assert_eq!(title, "\"Custom ok\"");

        let removed = scripting::eval_result(r#"(task/unregister-parser "custom")"#).unwrap();
        assert_eq!(removed, "true");
        let after = scripting::eval_result(
            r#"(nil? (task/parse-output @{:command "mytool" :args @[] :exit-code 0 :stdout "" :stderr "" :duration-ms 50}))"#,
        )
        .unwrap();
        assert_eq!(after, "true");
    });
}

#[test]
fn task_register_parser_supports_predicate_matcher() {
    janet_test!(ed, {
        let _ = ed;
        scripting::eval(
            r#"(task/register-parser "pred-test"
                 (fn [ctx] (= (get ctx :name) "special"))
                 (fn [ctx] @{:status :warning :title "Predicate matched" :items @[]}))"#,
        );
        let title = scripting::eval_result(
            r#"((task/parse-output @{:name "special" :command "anything" :exit-code 0 :stdout "" :stderr "" :duration-ms 10}) :title)"#,
        )
        .unwrap();
        assert_eq!(title, "\"Predicate matched\"");
    });
}

#[test]
fn custom_janet_parser_handles_build_success_and_failure_end_to_end() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut ed = kernel::state::Editor::new(Box::new(kernel::storage::disk::DiskFileSystem::new()));
    kernel::command::builtin::register_builtin_commands(&mut ed);
    ed.project_manager.project.root = Some(std::path::PathBuf::from("/repo"));
    scripting::init(&mut ed);

    scripting::scoped_editor(&mut ed, || {
        let r = scripting::eval(
            r#"(task/register-parser "fixture-build" "zzbuild"
                 (fn [ctx]
                   (if (= (ctx :exit-code) 0)
                     @{:status :success :kind :build :title "Build succeeded" :summary "ok" :items @[]}
                     @{:status :failed :kind :build :title "1 error" :summary "failed"
                       :items @[@{:kind :error :title "mismatched types" :subtitle "src/main.rs:12" :details (ctx :stderr)}]})))"#,
        );
        assert_eq!(r, "ok");
    });

    let build_id =
        ed.task_scheduler
            .define("build".into(), "zzbuild".into(), Default::default(), vec![]);
    if let Some(t) = ed.task_scheduler.tasks.get_mut(&build_id) {
        t.args = vec!["build".into()];
        t.status = TaskStatus::Running;
    }
    process_background_event(
        &mut ed,
        BackgroundEvent::Task(TaskEvent::RunCompleted {
            id: build_id,
            run_id: 0,
            exit_code: 0,
            stdout: String::new(),
            stderr: String::new(),
            duration_ms: 420,
        }),
    );
    let ok_res = ed.last_task_result.as_ref().expect("result populated");
    assert_eq!(ok_res.outcome, TaskOutcome::Success);
    assert_eq!(ok_res.kind, "build");
    assert_eq!(ok_res.title, "Build succeeded");
    assert!(ok_res.items.is_empty());

    if let Some(t) = ed.task_scheduler.tasks.get_mut(&build_id) {
        t.status = TaskStatus::Running;
    }
    process_background_event(
        &mut ed,
        BackgroundEvent::Task(TaskEvent::RunCompleted {
            id: build_id,
            run_id: 0,
            exit_code: 101,
            stdout: String::new(),
            stderr: "error: expected u32".into(),
            duration_ms: 810,
        }),
    );
    let err_res = ed.last_task_result.as_ref().expect("err result populated");
    assert_eq!(err_res.outcome, TaskOutcome::Failed);
    assert_eq!(err_res.kind, "build");
    assert_eq!(err_res.title, "1 error");
    assert_eq!(err_res.items.len(), 1);
    assert_eq!(err_res.items[0].kind, TaskItemKind::Error);
    assert_eq!(err_res.items[0].title, "mismatched types");
    assert!(err_res.items[0].details.contains("expected u32"));
}
