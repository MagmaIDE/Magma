//! Janet API tests for plugin-contributed semantic intelligence:
//!   (semantic/publish-symbols path lang symbols)
//!   (semantic/publish-references path refs)
//!   (semantic/publish-dependencies path deps)
//!   (semantic/publish-diagnostics server path diagnostics)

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
fn plugin_can_publish_symbols_references_dependencies_and_diagnostics() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut ed = make_editor();
    let buf_key = ed.create_buffer_from_str("mod.janet", "(defn greet [] :hi)\n");
    if let Some(arc) = ed.buffers.get_mut(buf_key) {
        arc.lock().unwrap_or_else(|e| e.into_inner()).path = Some("/repo/mod.janet".into());
    }
    scripting::init(&mut ed);

    let out = scripting::scoped_editor(&mut ed, || {
        scripting::eval_result(
            r#"
            (def s (semantic/publish-symbols "/repo/mod.janet" "janet"
                     @[["greet" "function" 0 6 "Say hi"]]))
            (def r (semantic/publish-references "/repo/app.janet"
                     @[["greet" 4 2]]))
            (def d (semantic/publish-dependencies "/repo/app.janet"
                     @["/repo/mod.janet"]))
            (def m1 (semantic/publish-diagnostics "jlsp" "/repo/mod.janet"
                      @[[0 0 "warning" "unused helper"]]))
            (def m2 (semantic/publish-diagnostics "linter" "/repo/mod.janet"
                      @[[0 6 "info" "consider docstring"]]))
            (string s "," r "," d "," m1 "," m2)
            "#,
        )
        .unwrap()
    });
    assert_eq!(out, r#""1,1,1,1,2""#);

    let defs = ed.semantic.definitions("greet");
    assert_eq!(defs.len(), 1);
    assert_eq!(defs[0].file, "/repo/mod.janet");
    assert_eq!(defs[0].documentation.as_deref(), Some("Say hi"));

    let refs = ed.semantic.references("greet");
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].file, "/repo/app.janet");
    assert_eq!(refs[0].line, 4);

    assert_eq!(
        ed.semantic.project_graph.dependencies_of("/repo/app.janet"),
        vec!["/repo/mod.janet".to_string()]
    );

    let diags = ed.semantic.diagnostics_for_path("/repo/mod.janet");
    assert_eq!(diags.len(), 2);
    let buf_diags = ed
        .buffers
        .get(buf_key)
        .unwrap()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_diagnostics();
    assert_eq!(buf_diags.len(), 2);
}

#[test]
fn semantic_publish_apis_require_editor_access_capability() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut ed = make_editor();
    scripting::init(&mut ed);

    let calls = [
        r#"(semantic/publish-symbols "/a" "rust" @[])"#,
        r#"(semantic/publish-references "/a" @[])"#,
        r#"(semantic/publish-dependencies "/a" @[])"#,
        r#"(semantic/publish-diagnostics "srv" "/a" @[])"#,
    ];
    for call in calls {
        let mut ed = make_editor();
        scripting::init(&mut ed);
        let script = format!(
            r#"
            (extension/declare "no-cap" "1.0" "x.janet" @[])
            (try (do {call} "ok") ([err] (string "denied:" err)))
            "#
        );
        let out = scripting::scoped_editor(&mut ed, || scripting::eval_result(&script).unwrap());
        assert!(
            out.contains("denied:") && out.contains("EditorAccess"),
            "{call} must require EditorAccess, got: {out}"
        );
    }
}
