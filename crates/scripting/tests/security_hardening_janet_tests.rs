//! Janet API tests for Phase 0 security hardening and project workspace parsing:
//! - Capability gating on editor/eval, editor/shell, editor/fs-*, editor/load-file,
//!   editor/run-command, ui/load-theme, project/fs-read.
//! - Blocking extension/declare self-escalation from non-Core contexts.
//! - Pure-data parsing of `.magma/plugins.janet` (no arbitrary code execution).
//! - Multi-line Cargo.toml `[workspace] members = [...]` parsing in `builtins/project.janet`.

#![cfg(feature = "janet")]

use kernel::command::builtin::register_builtin_commands;
use kernel::state::Editor;
use kernel::storage::disk::DiskFileSystem;

fn make_editor() -> Editor {
    let mut ed = Editor::new(Box::new(DiskFileSystem::new()));
    register_builtin_commands(&mut ed);
    ed
}

fn run_janet(code: &str) -> Result<String, String> {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut ed = make_editor();
    scripting::init(&mut ed);
    scripting::scoped_editor(&mut ed, || scripting::eval_result(code))
}

#[test]
fn ungated_editor_io_and_eval_require_capabilities() {
    let cases = [
        ("editor/eval", r#"(editor/eval "(+ 1 2)")"#),
        ("editor/shell", r#"(editor/shell "echo hi")"#),
        ("editor/fs-read", r#"(editor/fs-read "/tmp/nonexistent")"#),
        ("editor/fs-write", r#"(editor/fs-write "/tmp/x" "hi")"#),
        ("editor/load-file", r#"(editor/load-file "/tmp/x.janet")"#),
        ("editor/run-command", r#"(editor/run-command "quit")"#),
        ("ui/load-theme", r#"(ui/load-theme "/tmp/t.janet")"#),
        ("project/fs-read", r#"(project/fs-read "/tmp/x")"#),
        ("os/execute", r#"(os/execute ["echo" "hi"] :p)"#),
        ("os/shell", r#"(os/shell "echo hi")"#),
        ("slurp", r#"(slurp "/tmp/nonexistent")"#),
        ("spit", r#"(spit "/tmp/x" "hi")"#),
        ("file/open", r#"(file/open "/tmp/nonexistent" :r)"#),
        ("eval-string", r#"(eval-string "(+ 1 2)")"#),
    ];

    for (name, call) in cases {
        let script = format!(
            r#"
            (extension/declare "untrusted" "1.0" "u.janet" @[])
            (try
              (do {call} "allowed")
              ([err] (string "denied:" err)))
            "#
        );
        let out = run_janet(&script).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            out.contains("denied:") && out.contains("capability"),
            "{name} must be rejected without capability, got: {out}"
        );
    }
}

#[test]
fn active_extension_cannot_redeclare_to_escalate_capabilities() {
    let script = r#"
        (extension/declare "low-priv" "1.0" "a.janet" @[])
        (try
          (do (extension/declare "low-priv" "1.0" "a.janet" @[:filesystem :process-execution])
              "escalated")
          ([err] (string "blocked:" err)))
    "#;
    let out = run_janet(script).unwrap();
    assert!(
        out.contains("blocked:"),
        "active extension must not be able to re-call extension/declare, got: {out}"
    );
}

#[test]
fn malicious_project_plugins_janet_does_not_execute_code() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut ed = make_editor();
    scripting::init(&mut ed);

    let root = std::env::temp_dir().join(format!("magma-rce-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".magma")).unwrap();
    // If eval-string were used, this would set the option "pwned" to "yes".
    std::fs::write(
        root.join(".magma/plugins.janet"),
        r#"(do (option/set "pwned" "yes") {:enable []})"#,
    )
    .unwrap();

    scripting::scoped_editor(&mut ed, || {
        let code = format!(
            r#"(event/emit "project-opened" {{"root" "{}"}})"#,
            root.to_str().unwrap().replace('\\', "/")
        );
        scripting::eval(&code);
    });
    ed.dispatch_events_scoped();

    assert_ne!(
        ed.options.get("pwned").map(String::as_str),
        Some("yes"),
        ".magma/plugins.janet must be parsed as data only, never evaluated"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn project_janet_parses_multiline_cargo_workspace_members() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut ed = make_editor();
    scripting::init(&mut ed);

    let root = std::env::temp_dir().join(format!("magma-ws-parse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("crates/alpha")).unwrap();
    std::fs::create_dir_all(root.join("crates/beta")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\n  \"crates/alpha\",\n  \"crates/beta\",\n]\n",
    )
    .unwrap();

    scripting::scoped_editor(&mut ed, || {
        let code = format!(
            r#"(event/emit "project-opened" {{"root" "{}"}})"#,
            root.to_str().unwrap().replace('\\', "/")
        );
        scripting::eval(&code);
    });
    ed.dispatch_events_scoped();

    let names: Vec<String> = ed
        .project_manager
        .project
        .workspace
        .as_ref()
        .map(|ws| ws.members.iter().map(|m| m.name.clone()).collect())
        .unwrap_or_default();
    assert_eq!(names, vec!["crates/alpha", "crates/beta"]);
    let _ = std::fs::remove_dir_all(&root);
}
