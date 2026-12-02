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
fn rust_plugin_parses_cargo_build_success_and_failure() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut ed = kernel::state::Editor::new(Box::new(kernel::storage::disk::DiskFileSystem::new()));
    kernel::command::builtin::register_builtin_commands(&mut ed);
    ed.project_manager.project.root = Some(std::path::PathBuf::from("/repo"));
    scripting::init(&mut ed);

    let parser_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/rust/task_parser.janet");
    scripting::scoped_editor(&mut ed, || {
        scripting::load_file(parser_path.to_str().unwrap()).expect("load rust task_parser.janet");
    });

    // 1. Clean cargo build -> Success, no noisy items
    let build_id =
        ed.task_scheduler
            .define("build".into(), "cargo".into(), Default::default(), vec![]);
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
            stderr: "   Compiling app v0.1.0 (/repo)\n    Finished `dev` profile in 0.42s\n".into(),
            duration_ms: 420,
        }),
    );
    let ok_res = ed.last_task_result.as_ref().expect("result populated");
    assert_eq!(ok_res.outcome, TaskOutcome::Success);
    assert_eq!(ok_res.kind, "build");
    assert_eq!(ok_res.title, "Build succeeded");
    assert!(
        ok_res.items.is_empty(),
        "clean build must have no error items"
    );

    // 2. Failed cargo build -> concise error message + details hidden in `details`
    if let Some(t) = ed.task_scheduler.tasks.get_mut(&build_id) {
        t.status = TaskStatus::Running;
    }
    let stderr = "\
error[E0308]: mismatched types
 --> src/main.rs:14:9
  |
14 |     let x: u32 = \"hello\";
  |                  ^^^^^^^ expected `u32`, found `&str`
  = note: expected type `u32`

error: aborting due to 1 previous error
";
    process_background_event(
        &mut ed,
        BackgroundEvent::Task(TaskEvent::RunCompleted {
            id: build_id,
            run_id: 0,
            exit_code: 101,
            stdout: String::new(),
            stderr: stderr.into(),
            duration_ms: 650,
        }),
    );
    let err_res = ed
        .last_task_result
        .as_ref()
        .expect("error result populated");
    assert_eq!(err_res.outcome, TaskOutcome::Failed);
    assert_eq!(err_res.title, "Build failed");
    assert_eq!(err_res.items.len(), 1);
    assert_eq!(err_res.items[0].kind, TaskItemKind::Error);
    assert_eq!(err_res.items[0].title, "mismatched types");
    assert_eq!(err_res.items[0].subtitle, "E0308");
    assert_eq!(err_res.items[0].path.as_deref(), Some("/repo/src/main.rs"));
    assert_eq!(err_res.items[0].line, Some(14));
    assert!(
        err_res.items[0]
            .details
            .contains("expected `u32`, found `&str`"),
        "full code frame must live in details"
    );
}

#[test]
fn rust_plugin_parses_cargo_test_pass_and_fail_with_details() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut ed = kernel::state::Editor::new(Box::new(kernel::storage::disk::DiskFileSystem::new()));
    kernel::command::builtin::register_builtin_commands(&mut ed);
    scripting::init(&mut ed);

    let parser_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/rust/task_parser.janet");
    scripting::scoped_editor(&mut ed, || {
        scripting::load_file(parser_path.to_str().unwrap()).expect("load rust task_parser.janet");
    });

    let test_id =
        ed.task_scheduler
            .define("test".into(), "cargo".into(), Default::default(), vec![]);
    if let Some(t) = ed.task_scheduler.tasks.get_mut(&test_id) {
        t.args = vec!["test".into()];
        t.status = TaskStatus::Running;
    }

    let stdout = "\
running 3 tests
test math::adds ... ok
test math::divides ... FAILED
test math::slow ... ignored

failures:

---- math::divides stdout ----
thread 'math::divides' panicked at src/math.rs:22:5:
assertion `left == right` failed
  left: 3
 right: 4
note: run with `RUST_BACKTRACE=1` for a backtrace

failures:
    math::divides

test result: FAILED. 1 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s
";
    process_background_event(
        &mut ed,
        BackgroundEvent::Task(TaskEvent::RunCompleted {
            id: test_id,
            run_id: 0,
            exit_code: 101,
            stdout: stdout.into(),
            stderr: String::new(),
            duration_ms: 310,
        }),
    );

    let res = ed.last_task_result.as_ref().expect("test result populated");
    assert_eq!(res.outcome, TaskOutcome::Failed);
    assert_eq!(res.kind, "test");
    assert_eq!(res.title, "1 test failed");
    assert!(res.summary.contains("1 passed, 1 failed, 1 ignored"));
    assert_eq!(res.items.len(), 3);
    // Failed test is ordered first
    assert_eq!(res.items[0].kind, TaskItemKind::TestFail);
    assert_eq!(res.items[0].title, "math::divides");
    assert!(
        res.items[0].subtitle.contains("assertion"),
        "concise assertion message in subtitle: {}",
        res.items[0].subtitle
    );
    assert!(
        res.items[0].details.contains("left: 3") && res.items[0].details.contains("right: 4"),
        "full failure block in details"
    );
    assert_eq!(res.items[1].kind, TaskItemKind::TestPass);
    assert_eq!(res.items[2].kind, TaskItemKind::TestSkip);
}

#[test]
fn all_plugin_task_parsers_load_and_parse() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut ed = kernel::state::Editor::new(Box::new(kernel::storage::disk::DiskFileSystem::new()));
    kernel::command::builtin::register_builtin_commands(&mut ed);
    scripting::init(&mut ed);

    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    let parsers = [
        "rust/task_parser.janet",
        "go/task_parser.janet",
        "python/task_parser.janet",
        "javascript/task_parser.janet",
        "java/task_parser.janet",
        "c/task_parser.janet",
        "zig/task_parser.janet",
        "swift/task_parser.janet",
        "elixir/task_parser.janet",
        "ruby/task_parser.janet",
        "dart/task_parser.janet",
        "janet/task_parser.janet",
    ];
    scripting::scoped_editor(&mut ed, || {
        for rel in parsers {
            let p = root.join(rel);
            scripting::load_file(p.to_str().unwrap())
                .unwrap_or_else(|e| panic!("failed to load {rel}: {e}"));
        }

        // Go test failure
        let go_title = scripting::eval_result(
            r#"((task/parse-output @{:command "go" :args @["test" "./..."] :exit-code 1
                :stdout "=== RUN   TestAdd\n    add_test.go:12: expected 4, got 5\n--- FAIL: TestAdd (0.00s)\nFAIL\n"
                :stderr "" :duration-ms 120}) :title)"#,
        )
        .unwrap();
        assert_eq!(go_title, "\"1 test failed\"");

        // TypeScript tsc error
        let ts_title = scripting::eval_result(
            r#"((get ((task/parse-output @{:command "tsc" :args @[] :exit-code 2
                :stdout "src/app.ts(10,5): error TS2322: Type 'string' is not assignable to type 'number'.\n"
                :stderr "" :duration-ms 200}) :items) 0) :title)"#,
        )
        .unwrap();
        assert_eq!(
            ts_title,
            "\"Type 'string' is not assignable to type 'number'.\""
        );

        // Python pytest failure
        let py_title = scripting::eval_result(
            r#"((task/parse-output @{:command "pytest" :args @[] :exit-code 1
                :stdout "tests/test_a.py::test_ok PASSED\ntests/test_a.py::test_bad FAILED\n"
                :stderr "" :duration-ms 90}) :title)"#,
        )
        .unwrap();
        assert_eq!(py_title, "\"1 test failed\"");

        // C/C++ gcc error
        let c_title = scripting::eval_result(
            r#"((get ((task/parse-output @{:command "make" :args @[] :exit-code 2
                :stdout "" :stderr "src/main.c:42:10: error: expected ';' before '}'\n"
                :duration-ms 80}) :items) 0) :title)"#,
        )
        .unwrap();
        assert_eq!(c_title, "\"expected ';' before '}'\"");

        // Rust cargo test with --nocapture interleaved stdout + test result summary
        let nocap = scripting::eval_result(
            r#"(let [r (task/parse-output @{:command "cargo" :args @["test" "my_test" "--" "--nocapture"] :exit-code 0
                :stdout "running 1 test\ntest my_test ... printed from test\nok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.01s\n"
                :stderr "" :duration-ms 150})]
                (string (r :title) "|" (length (r :items))))"#,
        )
        .unwrap();
        assert_eq!(nocap, "\"All tests passed|1\"");

        // Rust cargo test with quiet mode (only test result summary line)
        let quiet = scripting::eval_result(
            r#"(let [r (task/parse-output @{:command "cargo" :args @["test" "-q"] :exit-code 0
                :stdout "..\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n"
                :stderr "" :duration-ms 90})]
                (and (= (r :title) "All tests passed")
                     (not (nil? (string/find "2 passed" (r :summary))))))"#,
        )
        .unwrap();
        assert_eq!(quiet, "true");
    });
}
