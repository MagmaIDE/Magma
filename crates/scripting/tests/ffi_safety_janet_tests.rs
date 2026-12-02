#![cfg(feature = "janet")]

use kernel::state::Editor;
use kernel::storage::DiskFileSystem;

#[test]
fn ffi_borrow_guard_recovers_cleanly_after_janet_signal() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut ed = Editor::new(Box::new(DiskFileSystem));
    scripting::init(&mut ed);

    // Calling outside EditorScope must signal a catchable error.
    scripting::clear_editor_scope();
    let res = scripting::eval(r#"(try (editor/fs-read "/nonexistent") ([e] "caught"))"#);
    assert_eq!(res, "ok");

    // Signaling inside with_editor must reset the borrow guard so subsequent
    // calls in the same scope succeed.
    let res = scripting::scoped_editor(&mut ed, || {
        scripting::eval(
            r#"(do
                 (try (editor/fs-read "/definitely/does/not/exist/magma_test") ([e] nil))
                 (option/set "ffi-guard-probe" "alive"))"#,
        )
    });
    assert_eq!(res, "ok", "eval failed: {res}");
    assert_eq!(
        ed.options.get("ffi-guard-probe").map(String::as_str),
        Some("alive")
    );
}
