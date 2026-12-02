#![cfg(feature = "janet")]

use kernel::state::Editor;
use kernel::storage::DiskFileSystem;

#[test]
fn init_core_defers_non_core_builtins_until_ensure_or_load_deferred() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut ed = Editor::new(Box::new(DiskFileSystem));
    scripting::init_core(&mut ed);

    assert!(!scripting::lazy_builtins::is_loaded("database"));
    assert!(!scripting::lazy_builtins::is_loaded("agent"));

    // On-demand load via Janet C function.
    let res = scripting::scoped_editor(&mut ed, || {
        scripting::eval(r#"(assert (= true (builtin/ensure "database")))"#)
    });
    assert_eq!(res, "ok", "builtin/ensure failed: {res}");
    assert!(scripting::lazy_builtins::is_loaded("database"));
    assert!(!scripting::lazy_builtins::is_loaded("agent"));

    // Unknown module returns false cleanly.
    let unknown = scripting::scoped_editor(&mut ed, || {
        scripting::eval(r#"(assert (= false (builtin/ensure "does-not-exist")))"#)
    });
    assert_eq!(unknown, "ok", "unknown builtin/ensure failed: {unknown}");

    // Loading remaining deferred builtins completes cleanly.
    scripting::load_deferred_builtins(&mut ed);
    assert!(scripting::lazy_builtins::is_loaded("agent"));
    assert!(scripting::take_builtin_load_errors().is_empty());
}
