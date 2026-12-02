//! Project-tree commands: keymap-bindable verbs for navigating and mutating
//! the project view.  All navigation and UI-dialog verbs queue a `tree:*`
//! request on `Editor::ui_requests` for the shell; `tree-undo` and `tree-redo`
//! also work directly on `Editor::file_ops`.

use crate::command::CommandResult;
use crate::state::Editor;

fn request(editor: &mut Editor, op: &'static str) -> CommandResult {
    editor.ui_requests.push(op.to_string());
    Ok(())
}

pub(super) fn register(editor: &mut Editor) {
    let cmds = &mut editor.commands;

    cmds.register_fn(
        "tree-focus",
        "Focus the project tree sidebar",
        vec![],
        |ed, _| request(ed, "tree:focus"),
    );
    cmds.register_fn(
        "tree-up",
        "Select the previous row in the project tree",
        vec![],
        |ed, _| request(ed, "tree:up"),
    );
    cmds.register_fn(
        "tree-down",
        "Select the next row in the project tree",
        vec![],
        |ed, _| request(ed, "tree:down"),
    );
    cmds.register_fn(
        "tree-select-up",
        "Extend project tree selection to the previous row",
        vec![],
        |ed, _| request(ed, "tree:select-up"),
    );
    cmds.register_fn(
        "tree-select-down",
        "Extend project tree selection to the next row",
        vec![],
        |ed, _| request(ed, "tree:select-down"),
    );
    cmds.register_fn(
        "tree-select-all",
        "Select all visible rows in the project tree",
        vec![],
        |ed, _| request(ed, "tree:select-all"),
    );
    cmds.register_fn(
        "tree-expand",
        "Expand the selected folder or step into its first child",
        vec![],
        |ed, _| request(ed, "tree:expand"),
    );
    cmds.register_fn(
        "tree-collapse",
        "Collapse the selected folder or jump to its parent",
        vec![],
        |ed, _| request(ed, "tree:collapse"),
    );
    cmds.register_fn(
        "tree-open",
        "Open the selected file or toggle the selected folder",
        vec![],
        |ed, _| request(ed, "tree:open"),
    );
    cmds.register_fn(
        "tree-rename",
        "Rename the selected file or folder inline",
        vec![],
        |ed, _| request(ed, "tree:rename"),
    );
    cmds.register_fn(
        "tree-delete",
        "Delete the selected file or folder (with confirmation)",
        vec![],
        |ed, _| request(ed, "tree:delete"),
    );
    cmds.register_fn(
        "tree-new-file",
        "Create a new file in the selected directory",
        vec![],
        |ed, _| request(ed, "tree:new-file"),
    );
    cmds.register_fn(
        "tree-new-folder",
        "Create a new folder in the selected directory",
        vec![],
        |ed, _| request(ed, "tree:new-folder"),
    );
    cmds.register_fn(
        "tree-copy-path",
        "Copy the selected path to the clipboard",
        vec![],
        |ed, _| request(ed, "tree:copy-path"),
    );
    cmds.register_fn(
        "tree-reveal",
        "Reveal the selected path in the OS file manager",
        vec![],
        |ed, _| request(ed, "tree:reveal"),
    );
    cmds.register_fn(
        "tree-filter",
        "Toggle the project tree filter input",
        vec![],
        |ed, _| request(ed, "tree:filter"),
    );
    cmds.register_fn(
        "tree-refresh",
        "Refresh the project file index",
        vec![],
        |ed, _| request(ed, "tree:refresh"),
    );
    cmds.register_fn(
        "tree-escape",
        "Cancel inline rename, close filter, or return focus to editor",
        vec![],
        |ed, _| request(ed, "tree:escape"),
    );
    cmds.register_fn(
        "tree-undo",
        "Undo the last project file operation",
        vec![],
        |ed, _| request(ed, "tree:undo"),
    );
    cmds.register_fn(
        "tree-redo",
        "Redo the last undone project file operation",
        vec![],
        |ed, _| request(ed, "tree:redo"),
    );
}
