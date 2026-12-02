#![cfg(feature = "janet")]

use std::time::{Duration, Instant};

use kernel::state::Editor;
use kernel::storage::disk::DiskFileSystem;

#[test]
fn watchdog_interrupts_infinite_loop_and_recovers_vm() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    let mut ed = Editor::new(Box::new(DiskFileSystem::new()));
    scripting::init(&mut ed);

    let t0 = Instant::now();
    let res = scripting::scoped_editor(&mut ed, || {
        scripting::eval_budgeted("(while true (+ 1 1))", Duration::from_millis(40))
    });
    let elapsed = t0.elapsed();

    assert!(res.is_err(), "infinite loop must be interrupted");
    assert!(
        elapsed < Duration::from_secs(2),
        "watchdog must break infinite loop promptly, took {:?}",
        elapsed
    );

    let ok = scripting::scoped_editor(&mut ed, || {
        scripting::eval_budgeted("(+ 20 22)", Duration::from_millis(200))
    });
    assert_eq!(ok.as_deref(), Ok("42"));
}

#[test]
fn plugin_load_ensures_deferred_formatter_builtin_and_enforces_budget() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    let mut ed = Editor::new(Box::new(DiskFileSystem::new()));
    scripting::init(&mut ed);
    ed.options
        .insert("plugin-load-budget-ms".into(), "60".into());

    let dir = std::env::temp_dir().join(format!(
        "magma_plugin_guard_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let ok_dir = dir.join("fmt_ok");
    let loop_dir = dir.join("runaway");
    std::fs::create_dir_all(&ok_dir).unwrap();
    std::fs::create_dir_all(&loop_dir).unwrap();

    std::fs::write(
        ok_dir.join("main.janet"),
        r#"(formatter/register "mytestlang" {:command "cat" :args @[]})"#,
    )
    .unwrap();
    std::fs::write(loop_dir.join("main.janet"), "(while true (+ 1 1))").unwrap();

    let ok_root = ok_dir.to_string_lossy().replace('\\', "/");
    let loop_root = loop_dir.to_string_lossy().replace('\\', "/");

    let load_ok = scripting::scoped_editor(&mut ed, || {
        scripting::eval_result(&format!(
            r#"(do
                 (plugin/register "fmt-ok" "0.1.0" "{ok_root}" "main.janet" @[] @[] @[])
                 (plugin/load "fmt-ok"))"#
        ))
    });
    assert_eq!(load_ok.as_deref(), Ok(":ok"));
    assert!(ed.plugin_registry.get("fmt-ok").unwrap().loaded);

    let t0 = Instant::now();
    let load_loop = scripting::scoped_editor(&mut ed, || {
        scripting::eval_result(&format!(
            r#"(do
                 (plugin/register "runaway" "0.1.0" "{loop_root}" "main.janet" @[] @[] @[])
                 (plugin/load "runaway"))"#
        ))
    });
    let elapsed = t0.elapsed();
    assert_eq!(load_loop.as_deref(), Ok(":error"));
    assert!(!ed.plugin_registry.get("runaway").unwrap().loaded);
    assert!(
        elapsed < Duration::from_secs(2),
        "runaway plugin must be interrupted by budget, took {:?}",
        elapsed
    );

    let _ = std::fs::remove_dir_all(&dir);
}
