//! Project-tree projection: editor file list → sidebar rows.
//!
//! Rebuilds the node tree when the walk epoch advances and flattens the
//! visible rows through the expanded set.  A new project root starts with
//! all folders collapsed (only top-level entries visible); user expansions
//! survive incremental walk batches.

use std::collections::HashSet;

use slint::ComponentHandle;
use kernel::project::tree::{ancestor_dirs, build, collect_dirs};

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
        let mut dirs = HashSet::new();
        collect_dirs(&state.tree_nodes, &mut dirs);
        if new_root {
            state.expanded.clear();
            state.tree_last_selected_path.clear();
        }
        state.dirs = dirs;
    }

    let selected_path = projection::current_path(&state.editor);
    if state.tree_auto_select
        && !selected_path.is_empty()
        && selected_path != state.tree_last_selected_path
    {
        for dir in ancestor_dirs(&selected_path) {
            if state.dirs.contains(&dir) {
                state.expanded.insert(dir);
            }
        }
    }
    state.tree_last_selected_path = selected_path.clone();

    let project = &state.editor.project_manager.project;
    let has_project = project.root.is_some();
    let (root_name, root_hint) = projection::project_root_display(&state.editor);
    let status_text = if !has_project {
        String::new()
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

    app.set_tree_has_project(has_project);
    app.set_tree_root_name(root_name.into());
    app.set_tree_root_hint(root_hint.into());
    app.set_tree_status_text(status_text.into());
    app.set_tree_empty(empty.into());
    app.set_tree_filter(state.tree_filter.as_str().into());
    app.set_tree_filter_active(state.tree_filter_active);
    app.set_tree_compact_middle(state.tree_compact_middle);
    app.set_tree_auto_select(state.tree_auto_select);

    let rows = if state.rail == 0 && has_project {
        projection::tree_rows(
            &state.editor,
            &state.tree_nodes,
            &state.expanded,
            &state.tree_filter,
            state.tree_compact_middle,
            app.window().scale_factor(),
        )
    } else {
        Vec::new()
    };
    state.m_tree.set(rows, |m| app.set_tree(m));
    app.set_selected_path(selected_path.into());
}
