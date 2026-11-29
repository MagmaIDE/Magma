//! Janet API tests for declarative plugin tool windows:
//!   (ui/register-tool-window id title side &opt icon)
//!   (ui/unregister-tool-window id)
//!   (ui/tool-window-set-items id items)
//!   (ui/tool-window-list)

#![cfg(feature = "janet")]

use kernel::command::builtin::register_builtin_commands;
use kernel::state::Editor;
use kernel::storage::disk::DiskFileSystem;

fn make_editor() -> Editor {
    let mut ed = Editor::new(Box::new(DiskFileSystem::new()));
    register_builtin_commands(&mut ed);
    ed
}

#[test]
fn tool_window_lifecycle_and_items_from_janet() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut ed = make_editor();
    scripting::init(&mut ed);

    let out = scripting::scoped_editor(&mut ed, || {
        scripting::eval_result(
            r#"
            (def r (ui/register-tool-window "todos" "TODO List" "bottom" "check"))
            (def n (ui/tool-window-set-items "todos"
                     @[["Refactor parser" "src/lib.rs:10" "src/lib.rs" 10]
                       ["Add docs" "README.md"]]))
            (def lst (ui/tool-window-list))
            (string r "," n "," (length lst) "," (get (first lst) :item-count))
            "#,
        )
        .unwrap()
    });
    assert_eq!(out, r#""ok,2,1,2""#);
    assert_eq!(ed.tool_windows.get("todos").unwrap().items.len(), 2);

    let removed = scripting::scoped_editor(&mut ed, || {
        scripting::eval_result(r#"(ui/unregister-tool-window "todos")"#).unwrap()
    });
    assert_eq!(removed, "true");
    assert!(ed.tool_windows.get("todos").is_none());
}

#[test]
fn tool_window_apis_require_editor_access_capability() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut ed = make_editor();
    scripting::init(&mut ed);

    let out = scripting::scoped_editor(&mut ed, || {
        scripting::eval_result(
            r#"
            (extension/declare "untrusted" "1.0" "u.janet" @[])
            (try
              (do (ui/register-tool-window "evil" "Evil" "left") "ok")
              ([err] (string "denied:" err)))
            "#,
        )
        .unwrap()
    });
    assert!(out.contains("denied:") && out.contains("EditorAccess"));
}
