//! Verify that `builtins/project_tree_keybindings.janet` populates the
//! `:project-tree` keymap layer and every binding targets a real command.

#[macro_use]
mod helpers;

use kernel::command::builtin;
use kernel::state::Editor;
use kernel::storage::disk::DiskFileSystem;
use scripting;

fn shipped_editor() -> Box<Editor> {
    let mut ed = Box::new(Editor::new(Box::new(DiskFileSystem::new())));
    builtin::register_builtin_commands(&mut ed);
    scripting::init(&mut ed);
    ed
}

#[test]
fn project_tree_layer_bindings_resolve_to_registered_commands() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut ed = shipped_editor();

    assert_eq!(
        ed.keymaps.resolve("ctrl-1").as_deref(),
        Some("tree-focus"),
        "ctrl-1 focuses the project tree from the editor"
    );

    ed.keymaps.push_layer("project-tree");
    let expected = [
        ("up", "tree-up"),
        ("down", "tree-down"),
        ("shift-up", "tree-select-up"),
        ("shift-down", "tree-select-down"),
        ("ctrl-a", "tree-select-all"),
        ("right", "tree-expand"),
        ("left", "tree-collapse"),
        ("return", "tree-open"),
        ("f2", "tree-rename"),
        ("r", "tree-rename"),
        ("delete", "tree-delete"),
        ("backspace", "tree-delete"),
        ("d", "tree-delete"),
        ("ctrl-z", "tree-undo"),
        ("u", "tree-undo"),
        ("ctrl-shift-z", "tree-redo"),
        ("esc", "tree-escape"),
    ];
    for (key, cmd) in expected {
        assert_eq!(
            ed.keymaps.resolve(key).as_deref(),
            Some(cmd),
            "{key} in :project-tree must resolve to {cmd}"
        );
        assert!(
            ed.commands.exists(cmd),
            "{cmd} bound in :project-tree must be registered"
        );
    }
    ed.keymaps.pop_layer("project-tree");
}
