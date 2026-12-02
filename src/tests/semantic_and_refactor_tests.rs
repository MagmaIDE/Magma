//! Phase 3 pure Rust tests: revision-safe PendingRefactor, multi-file
//! WorkspaceEdit (unopened disk files + create/rename/delete resource ops),
//! command-aware tool_diag routing, and indexed agent file search.

use serde_json::json;

use crate::kernel::semantic::edit_apply::{
    PendingRefactor, apply_pending_refactor, apply_workspace_edit,
};
use crate::tests::helpers;

#[test]
fn pending_refactor_aborts_when_open_buffer_changes_after_staging() {
    let mut ed = helpers::make_editor();
    let key = ed.create_buffer_from_str("lib.rs", "fn old_name() {}\n");
    if let Some(arc) = ed.buffers.get_mut(key) {
        arc.lock().unwrap_or_else(|e| e.into_inner()).path = Some("/repo/lib.rs".into());
    }

    let edit = json!({
        "changes": {
            "file:///repo/lib.rs": [{
                "range": { "start": { "line": 0, "character": 3 }, "end": { "line": 0, "character": 11 } },
                "newText": "new_name"
            }]
        }
    });
    let pending = PendingRefactor::stage(&ed, "Rename", edit).expect("staged");

    // User edits the buffer while the refactor preview is open.
    if let Some(view) = ed.view_of_buffer_mut(key) {
        view.insert(0, "// comment\n");
    }

    let err = apply_pending_refactor(&mut ed, &pending).unwrap_err();
    assert!(err.contains("aborted"));
    let text = ed
        .buffers
        .get(key)
        .unwrap()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .slice(0, 100);
    assert!(
        text.contains("old_name"),
        "aborted refactor must not mutate the buffer"
    );
}

#[test]
fn workspace_edit_updates_unopened_disk_files_and_resource_ops() {
    let dir = std::env::temp_dir().join(format!("magma-ws-edit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let closed_file = dir.join("closed.rs");
    std::fs::write(&closed_file, "fn old_fn() {}\n").unwrap();
    let to_create = dir.join("created.rs");
    let to_rename_src = dir.join("before.rs");
    let to_rename_dst = dir.join("after.rs");
    std::fs::write(&to_rename_src, "// moved\n").unwrap();
    let to_delete = dir.join("obsolete.rs");
    std::fs::write(&to_delete, "// bye\n").unwrap();

    let edit = json!({
        "changes": {
            format!("file://{}", closed_file.to_string_lossy()): [{
                "range": { "start": { "line": 0, "character": 3 }, "end": { "line": 0, "character": 9 } },
                "newText": "new_fn"
            }]
        },
        "documentChanges": [
            { "kind": "create", "uri": format!("file://{}", to_create.to_string_lossy()) },
            {
                "kind": "rename",
                "oldUri": format!("file://{}", to_rename_src.to_string_lossy()),
                "newUri": format!("file://{}", to_rename_dst.to_string_lossy())
            },
            { "kind": "delete", "uri": format!("file://{}", to_delete.to_string_lossy()) }
        ]
    });

    let mut ed = helpers::make_editor();
    apply_workspace_edit(&mut ed, &edit);

    assert_eq!(
        std::fs::read_to_string(&closed_file).unwrap(),
        "fn new_fn() {}\n"
    );
    assert!(to_create.exists());
    assert!(!to_rename_src.exists());
    assert_eq!(
        std::fs::read_to_string(&to_rename_dst).unwrap(),
        "// moved\n"
    );
    assert!(!to_delete.exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tool_diag_routes_patterns_by_command_family() {
    let cwd = std::path::Path::new("/repo");
    let cmake_out = "CMake Error at CMakeLists.txt:12 (add_executable):\n  missing target\n";
    let rust_out = "error[E0308]: mismatched types\n --> src/main.rs:4:5\n";

    assert_eq!(
        tool_diag::parse_tool_output("cmake --build .", cmake_out, cwd).len(),
        1
    );
    assert_eq!(
        tool_diag::parse_tool_output("cargo check", cmake_out, cwd).len(),
        0,
        "cargo command must not trigger CMake header parser"
    );
    assert_eq!(
        tool_diag::parse_tool_output("cargo check", rust_out, cwd).len(),
        1
    );
    assert_eq!(
        tool_diag::parse_tool_output("cmake --build .", rust_out, cwd).len(),
        0,
        "cmake command must not trigger rustc header parser"
    );
    assert_eq!(
        tool_diag::parse_tool_output("make", &format!("{cmake_out}{rust_out}"), cwd).len(),
        2,
        "wrapper command make runs all tool families"
    );
}
