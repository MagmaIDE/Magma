//! Project file operations: rename, delete, create, undo/redo, buffer tracking,
//! project file-list sync, and `tree-*` keymap commands.

use std::collections::HashMap;
use std::path::PathBuf;

use kernel::command::args::ArgValue;
use kernel::command::builtin;
use kernel::command::execute_command;
use kernel::state::Editor;
use kernel::storage::disk::DiskFileSystem;

fn temp_project_dir(tag: &str) -> PathBuf {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "magma-fileops-test-{tag}-{}-{nonce}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn test_editor(root: &std::path::Path) -> Editor {
    let mut ed = Editor::new(Box::new(DiskFileSystem::new()));
    builtin::register_builtin_commands(&mut ed);
    ed.project_manager.project.root = Some(root.to_path_buf());
    ed
}

#[test]
fn rename_undo_and_redo_tracks_disk_buffers_and_project_files() {
    let root = temp_project_dir("rename");
    let orig = root.join("src/hello.rs");
    std::fs::create_dir_all(orig.parent().unwrap()).unwrap();
    std::fs::write(&orig, "fn main() {}\n").unwrap();

    let mut ed = test_editor(&root);
    ed.project_manager.project.files = vec!["src/hello.rs".into()];
    ed.project_manager
        .project
        .files_hash
        .insert("src/hello.rs".into());
    let key = ed.create_buffer_from_str("hello.rs", "fn main() {}\n");
    ed.buffers.get(key).unwrap().lock().unwrap().path = Some(orig.to_string_lossy().into_owned());

    let mut args = HashMap::new();
    args.insert("from".into(), ArgValue::Path("src/hello.rs".into()));
    args.insert("to".into(), ArgValue::Path("src/world.rs".into()));
    execute_command(&mut ed, "rename-path", &args).unwrap();

    let renamed = root.join("src/world.rs");
    assert!(!orig.exists());
    assert!(renamed.exists());
    assert_eq!(
        ed.buffers.get(key).unwrap().lock().unwrap().path.as_deref(),
        Some(renamed.to_string_lossy().as_ref())
    );
    assert_eq!(ed.project_manager.project.files, vec!["src/world.rs"]);
    assert!(ed.file_ops.can_undo());

    execute_command(&mut ed, "file-op-undo", &HashMap::new()).unwrap();
    assert!(orig.exists());
    assert!(!renamed.exists());
    assert_eq!(
        ed.buffers.get(key).unwrap().lock().unwrap().path.as_deref(),
        Some(orig.to_string_lossy().as_ref())
    );
    assert_eq!(ed.project_manager.project.files, vec!["src/hello.rs"]);
    assert!(ed.file_ops.can_redo());

    execute_command(&mut ed, "file-op-redo", &HashMap::new()).unwrap();
    assert!(!orig.exists());
    assert!(renamed.exists());
    assert_eq!(ed.project_manager.project.files, vec!["src/world.rs"]);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn delete_non_empty_dir_can_be_undone_and_redone() {
    let root = temp_project_dir("deldir");
    let nested = root.join("pkg/sub/mod.rs");
    std::fs::create_dir_all(nested.parent().unwrap()).unwrap();
    std::fs::write(&nested, "pub const X: i32 = 1;\n").unwrap();

    let mut ed = test_editor(&root);
    ed.project_manager.project.files = vec!["pkg/sub/mod.rs".into()];
    ed.project_manager
        .project
        .files_hash
        .insert("pkg/sub/mod.rs".into());

    let mut args = HashMap::new();
    args.insert("path".into(), ArgValue::Path("pkg".into()));
    execute_command(&mut ed, "delete-path", &args).unwrap();

    assert!(!root.join("pkg").exists());
    assert!(ed.project_manager.project.files.is_empty());

    execute_command(&mut ed, "file-op-undo", &HashMap::new()).unwrap();
    assert!(nested.exists());
    assert_eq!(
        std::fs::read_to_string(&nested).unwrap(),
        "pub const X: i32 = 1;\n"
    );
    assert!(
        ed.project_manager
            .project
            .files
            .contains(&"pkg/sub/mod.rs".to_string())
    );

    execute_command(&mut ed, "file-op-redo", &HashMap::new()).unwrap();
    assert!(!root.join("pkg").exists());
    assert!(ed.project_manager.project.files.is_empty());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn create_file_and_create_dir_can_be_undone_and_redone() {
    let root = temp_project_dir("create");
    let mut ed = test_editor(&root);

    let mut fargs = HashMap::new();
    fargs.insert("path".into(), ArgValue::Path("notes.txt".into()));
    execute_command(&mut ed, "create-file", &fargs).unwrap();
    assert!(root.join("notes.txt").exists());
    assert!(
        ed.project_manager
            .project
            .files
            .contains(&"notes.txt".to_string())
    );

    let mut dargs = HashMap::new();
    dargs.insert("path".into(), ArgValue::Path("assets/img".into()));
    execute_command(&mut ed, "create-dir", &dargs).unwrap();
    assert!(root.join("assets/img").is_dir());
    assert!(ed.project_manager.project.dirs.contains("assets/img"));

    let mut nodes = kernel::project::tree::build(
        &ed.project_manager.project.files,
        &ed.project_manager.project.ignored_files,
    );
    kernel::project::tree::insert_dirs(&mut nodes, &ed.project_manager.project.dirs);
    let mut expanded = std::collections::HashSet::new();
    expanded.insert("assets".to_string());
    let rows = kernel::project::tree::visible_rows(&nodes, &expanded);
    assert!(rows.iter().any(|r| r.path == "assets/img" && r.is_dir));

    // Undo dir creation
    execute_command(&mut ed, "file-op-undo", &HashMap::new()).unwrap();
    assert!(!root.join("assets/img").exists());
    assert!(!ed.project_manager.project.dirs.contains("assets/img"));

    // Undo file creation
    execute_command(&mut ed, "file-op-undo", &HashMap::new()).unwrap();
    assert!(!root.join("notes.txt").exists());
    assert!(
        !ed.project_manager
            .project
            .files
            .contains(&"notes.txt".to_string())
    );

    // Redo both
    execute_command(&mut ed, "file-op-redo", &HashMap::new()).unwrap();
    assert!(root.join("notes.txt").exists());
    execute_command(&mut ed, "file-op-redo", &HashMap::new()).unwrap();
    assert!(root.join("assets/img").is_dir());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn tree_commands_queue_matching_ui_requests() {
    let root = temp_project_dir("treecmds");
    let mut ed = test_editor(&root);

    let cases = [
        ("tree-focus", "tree:focus"),
        ("tree-up", "tree:up"),
        ("tree-down", "tree:down"),
        ("tree-select-up", "tree:select-up"),
        ("tree-select-down", "tree:select-down"),
        ("tree-select-all", "tree:select-all"),
        ("tree-expand", "tree:expand"),
        ("tree-collapse", "tree:collapse"),
        ("tree-open", "tree:open"),
        ("tree-rename", "tree:rename"),
        ("tree-delete", "tree:delete"),
        ("tree-new-file", "tree:new-file"),
        ("tree-new-folder", "tree:new-folder"),
        ("tree-copy-path", "tree:copy-path"),
        ("tree-reveal", "tree:reveal"),
        ("tree-undo", "tree:undo"),
        ("tree-redo", "tree:redo"),
        ("tree-filter", "tree:filter"),
        ("tree-refresh", "tree:refresh"),
        ("tree-escape", "tree:escape"),
    ];

    for (cmd, expected) in cases {
        ed.ui_requests.clear();
        execute_command(&mut ed, cmd, &HashMap::new()).unwrap();
        assert_eq!(ed.ui_requests, vec![expected.to_string()], "{cmd}");
    }

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn delete_batch_undoes_and_redoes_atomically() {
    let root = temp_project_dir("batchdel");
    std::fs::create_dir_all(root.join("dir")).unwrap();
    std::fs::write(root.join("a.txt"), "a").unwrap();
    std::fs::write(root.join("b.txt"), "b").unwrap();
    std::fs::write(root.join("dir/c.txt"), "c").unwrap();

    let mut ed = test_editor(&root);
    ed.project_manager.project.files = vec!["a.txt".into(), "b.txt".into(), "dir/c.txt".into()];
    ed.project_manager.project.files_hash =
        ed.project_manager.project.files.iter().cloned().collect();

    // Passing both "dir" and "dir/c.txt" deduplicates nested children.
    let count = kernel::project::file_ops::delete_batch(
        &mut ed,
        &[
            "a.txt".into(),
            "b.txt".into(),
            "dir".into(),
            "dir/c.txt".into(),
        ],
    )
    .unwrap();
    assert_eq!(count, 3);
    assert!(!root.join("a.txt").exists());
    assert!(!root.join("b.txt").exists());
    assert!(!root.join("dir").exists());
    assert_eq!(ed.file_ops.undo_len(), 1);

    // One undo restores all 3 deleted items.
    execute_command(&mut ed, "file-op-undo", &HashMap::new()).unwrap();
    assert!(root.join("a.txt").exists());
    assert!(root.join("b.txt").exists());
    assert!(root.join("dir/c.txt").exists());

    // One redo deletes all 3 again.
    execute_command(&mut ed, "file-op-redo", &HashMap::new()).unwrap();
    assert!(!root.join("a.txt").exists());
    assert!(!root.join("b.txt").exists());
    assert!(!root.join("dir").exists());

    let _ = std::fs::remove_dir_all(&root);
}
