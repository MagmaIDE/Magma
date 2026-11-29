//! Project-tree projection: editor file list → sidebar rows.
//!
//! Rebuilds the node tree when the walk epoch advances and flattens the
//! visible rows through the expanded set.  A new project root starts with
//! all folders collapsed (only top-level entries visible); user expansions
//! survive incremental walk batches.

use std::collections::HashSet;

use slint::ComponentHandle;
use kernel::project::tree::{ancestor_dirs, build, collect_dirs, insert_dirs};

use crate::actions::tree_ops::{INLINE_NEW_PATH, TreeInlineMode};
use crate::{AppState, AppWindow, projection};

pub(crate) fn sync_tree(app: &AppWindow, state: &mut AppState) {
    let project = &state.editor.project_manager.project;
    let root = project.root.clone();
    if state.tree_epoch != project.files_epoch || state.tree_root != root {
        let new_root = state.tree_root != root;
        state.tree_epoch = project.files_epoch;
        state.tree_root = root;
        let mut all: Vec<String> = project.files.clone();
        all.extend(project.ignored_files.iter().cloned());
        let ignored: HashSet<String> = project.ignored_files.clone();
        state.tree_nodes = build(&all, &ignored);
        insert_dirs(&mut state.tree_nodes, &project.dirs);
        let mut dirs = HashSet::new();
        collect_dirs(&state.tree_nodes, &mut dirs);
        if new_root {
            state.expanded.clear();
            state.tree_last_selected_path.clear();
            state.tree_selected.clear();
            state.tree_selected_set.clear();
            state.tree_selection_anchor.clear();
            state.tree_inline_edit = None;
            state.tree_rename_text.clear();
            state.delete_confirm = None;
        }
        state.dirs = dirs;
    }

    let editor_path = projection::current_path(&state.editor);
    if !editor_path.is_empty() && editor_path != state.tree_last_selected_path {
        if state.tree_auto_select {
            for dir in ancestor_dirs(&editor_path) {
                if state.dirs.contains(&dir) {
                    state.expanded.insert(dir);
                }
            }
            state.tree_selected = editor_path.clone();
        } else if state.tree_selected.is_empty() {
            state.tree_selected = editor_path.clone();
        }
    }
    state.tree_last_selected_path = editor_path.clone();
    let selected_path = if !state.tree_selected.is_empty() {
        state.tree_selected.clone()
    } else {
        editor_path
    };

    let project = &state.editor.project_manager.project;
    let has_project = project.root.is_some();
    let (root_name, root_hint) = projection::project_root_display(&state.editor);
    let status_text = if !has_project {
        String::new()
    } else if state.tree_selected_set.len() > 1 {
        format!("{} selected", state.tree_selected_set.len())
    } else if project.indexing {
        "indexing…".to_string()
    } else {
        let count = project.files.len();
        if count == 1 {
            "1 file".to_string()
        } else {
            format!("{count} files")
        }
    };

    let empty = if !has_project {
        "No project open. Use File › Open Folder…"
    } else if project.indexing {
        "Indexing files…"
    } else if !state.tree_filter.trim().is_empty() {
        "No matching files"
    } else {
        "Project folder is empty"
    };

    app.set_project_view_mode(state.project_view_mode);
    app.set_tree_has_project(has_project);
    app.set_tree_root_name(root_name.into());
    app.set_tree_root_hint(root_hint.into());
    app.set_tree_status_text(status_text.into());
    app.set_tree_empty(empty.into());
    app.set_tree_filter(state.tree_filter.as_str().into());
    app.set_tree_filter_active(state.tree_filter_active);
    app.set_tree_compact_middle(state.tree_compact_middle);
    app.set_tree_auto_select(state.tree_auto_select);

    let scale = app.window().scale_factor();
    let mut rows = if state.rail == 0 && state.project_view_mode == 0 && has_project {
        projection::tree_rows(
            &state.editor,
            &state.tree_nodes,
            &state.expanded,
            &state.tree_selected_set,
            &state.tree_filter,
            state.tree_compact_middle,
            scale,
        )
    } else {
        Vec::new()
    };
    state.tree_visible_paths = rows.iter().map(|r| r.path.to_string()).collect();

    let renaming_path = match state.tree_inline_edit.as_ref() {
        Some(TreeInlineMode::Rename(path)) => path.as_str(),
        Some(TreeInlineMode::NewFile(parent)) if state.rail == 0 && has_project => {
            insert_inline_row(&state.editor, &mut rows, parent, false, scale);
            INLINE_NEW_PATH
        }
        Some(TreeInlineMode::NewFolder(parent)) if state.rail == 0 && has_project => {
            insert_inline_row(&state.editor, &mut rows, parent, true, scale);
            INLINE_NEW_PATH
        }
        _ => "",
    };

    state.m_tree.set(rows, |m| app.set_tree(m));
    app.set_selected_path(selected_path.into());
    app.set_tree_renaming_path(renaming_path.into());
    if let Some(pending) = state.delete_confirm.as_ref() {
        app.set_delete_confirm_visible(true);
        app.set_delete_confirm_name(pending.display_name().into());
        app.set_delete_confirm_path(pending.display_paths().into());
        app.set_delete_confirm_is_dir(pending.single_is_dir());
        app.set_delete_confirm_count(pending.targets.len() as i32);
    } else {
        app.set_delete_confirm_visible(false);
    }
}

fn insert_inline_row(
    ed: &kernel::state::Editor,
    rows: &mut Vec<crate::TreeItem>,
    parent: &str,
    is_dir: bool,
    scale: f32,
) {
    let placeholder = if is_dir {
        "New folder name…"
    } else {
        "New file name…"
    };
    let (insert_at, depth) = if parent.is_empty() {
        (0, 0)
    } else if let Some(idx) = rows.iter().position(|r| r.path.as_str() == parent) {
        (idx + 1, rows[idx].depth + 1)
    } else {
        (0, 0)
    };
    let item = projection::inline_placeholder_row(
        ed,
        INLINE_NEW_PATH,
        placeholder,
        is_dir,
        depth,
        scale,
    );
    rows.insert(insert_at, item);
}
