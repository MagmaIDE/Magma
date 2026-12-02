//! Project-tree operations: Finder-style inline rename, delete confirmation
//! dialog, keyboard navigation/keymaps, and undo/redo of file operations.

use std::collections::HashMap;
use std::path::Path;

use kernel::command::args::ArgValue;
use kernel::command::execute_command;
use kernel::project::tree::ancestor_dirs;

use crate::{AppState, AppWindow, projection};

/// Sentinel row path used for the synthetic inline "new file" / "new folder"
/// row while the user is typing its name in the project tree.
pub(crate) const INLINE_NEW_PATH: &str = "\x00__magma_new__";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TreeInlineMode {
    Rename(String),
    NewFile(String),
    NewFolder(String),
}

#[derive(Debug, Clone)]
pub(crate) struct DeleteTarget {
    pub(crate) rel_path: String,
    pub(crate) name: String,
    pub(crate) is_dir: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct DeleteConfirmState {
    pub(crate) targets: Vec<DeleteTarget>,
}

impl DeleteConfirmState {
    pub(crate) fn display_name(&self) -> String {
        self.targets
            .first()
            .map(|t| t.name.clone())
            .unwrap_or_default()
    }

    pub(crate) fn single_is_dir(&self) -> bool {
        self.targets.len() == 1 && self.targets[0].is_dir
    }

    pub(crate) fn display_paths(&self) -> String {
        const MAX_SHOWN: usize = 5;
        let mut lines: Vec<String> = self
            .targets
            .iter()
            .take(MAX_SHOWN)
            .map(|t| t.rel_path.clone())
            .collect();
        if self.targets.len() > MAX_SHOWN {
            lines.push(format!("… and {} more", self.targets.len() - MAX_SHOWN));
        }
        lines.join("\n")
    }
}

pub(crate) fn handle_row_click(s: &mut AppState, path: String, toggle: bool, range: bool) {
    if range {
        let anchor = if !s.tree_selection_anchor.is_empty() {
            s.tree_selection_anchor.clone()
        } else {
            active_tree_path(s)
        };
        select_range(s, &anchor, &path);
        s.tree_selected = path;
        return;
    }
    if toggle {
        if s.tree_selected_set.is_empty() && !s.tree_selected.is_empty() {
            s.tree_selected_set.insert(s.tree_selected.clone());
        }
        if !s.tree_selected_set.remove(&path) {
            s.tree_selected_set.insert(path.clone());
        }
        s.tree_selected = path.clone();
        s.tree_selection_anchor = path;
        return;
    }

    set_single_selection(s, &path);
    if s.dirs.contains(&path) {
        if !s.expanded.remove(&path) {
            s.expanded.insert(path);
        }
    } else {
        let mut args = HashMap::new();
        args.insert("path".to_string(), ArgValue::Path(path));
        match execute_command(&mut s.editor, "open-file", &args) {
            Ok(()) => s.message.clear(),
            Err(e) => s.message = e,
        }
        s.editor.frame_dirty = true;
    }
}

pub(crate) fn set_single_selection(s: &mut AppState, path: &str) {
    s.tree_selected = path.to_string();
    s.tree_selected_set.clear();
    if !path.is_empty() {
        s.tree_selected_set.insert(path.to_string());
    }
    s.tree_selection_anchor = path.to_string();
}

pub(crate) fn selected_paths(s: &AppState) -> Vec<String> {
    if s.tree_selected_set.is_empty() {
        let one = active_tree_path(s);
        return if one.is_empty() {
            Vec::new()
        } else {
            vec![one]
        };
    }
    let mut ordered: Vec<String> = s
        .tree_visible_paths
        .iter()
        .filter(|p| s.tree_selected_set.contains(*p))
        .cloned()
        .collect();
    for p in &s.tree_selected_set {
        if !ordered.contains(p) {
            ordered.push(p.clone());
        }
    }
    ordered
}

pub(crate) fn selected_paths_or(s: &AppState, fallback: &str) -> Vec<String> {
    if s.tree_selected_set.len() > 1 && s.tree_selected_set.contains(fallback) {
        selected_paths(s)
    } else if !fallback.is_empty() {
        vec![fallback.to_string()]
    } else {
        selected_paths(s)
    }
}

pub(crate) fn copy_paths(s: &mut AppState, rel_paths: &[String]) {
    if rel_paths.is_empty() {
        return;
    }
    let abs: Vec<String> = rel_paths.iter().map(|p| absolute(s, p)).collect();
    s.editor.clipboard.set_text(&abs.join("\n"));
    s.message = if abs.len() == 1 {
        "Path copied".into()
    } else {
        format!("Copied {} paths", abs.len())
    };
}

pub(crate) fn bump_tree_focus(weak: &slint::Weak<AppWindow>) {
    if let Some(a) = weak.upgrade() {
        a.set_tree_focus_seq(a.get_tree_focus_seq() + 1);
    }
}

pub(crate) fn active_tree_path(s: &AppState) -> String {
    if !s.tree_selected.is_empty() {
        return s.tree_selected.clone();
    }
    let cur = projection::current_path(&s.editor);
    if !cur.is_empty() {
        return cur;
    }
    s.tree_visible_paths.first().cloned().unwrap_or_default()
}

pub(crate) fn begin_rename(weak: &slint::Weak<AppWindow>, s: &mut AppState, rel_path: String) {
    if rel_path.is_empty() {
        return;
    }
    let initial = name_of(&rel_path);
    s.tree_selected = rel_path.clone();
    s.tree_inline_edit = Some(TreeInlineMode::Rename(rel_path.clone()));
    s.tree_rename_text = initial.clone();
    if let Some(a) = weak.upgrade() {
        a.set_tree_rename_text(initial.into());
        a.set_tree_renaming_path(rel_path.into());
    }
}

pub(crate) fn begin_new_file(weak: &slint::Weak<AppWindow>, s: &mut AppState, target_path: &str) {
    begin_inline_create(weak, s, target_path, false);
}

pub(crate) fn begin_new_folder(weak: &slint::Weak<AppWindow>, s: &mut AppState, target_path: &str) {
    begin_inline_create(weak, s, target_path, true);
}

fn begin_inline_create(
    weak: &slint::Weak<AppWindow>,
    s: &mut AppState,
    target_path: &str,
    is_dir: bool,
) {
    let parent = if target_path.is_empty() {
        String::new()
    } else {
        dir_of(s, target_path)
    };
    if !parent.is_empty() {
        for anc in ancestor_dirs(&parent) {
            s.expanded.insert(anc);
        }
        s.expanded.insert(parent.clone());
    }
    s.rail = 0;
    s.project_view_mode = 0;
    s.sidebar_open = true;
    s.tree_inline_edit = Some(if is_dir {
        TreeInlineMode::NewFolder(parent)
    } else {
        TreeInlineMode::NewFile(parent)
    });
    s.tree_rename_text.clear();
    if let Some(a) = weak.upgrade() {
        a.set_tree_rename_text("".into());
        a.set_tree_renaming_path(INLINE_NEW_PATH.into());
    }
}

pub(crate) fn commit_rename(weak: &slint::Weak<AppWindow>, s: &mut AppState) {
    let Some(mode) = s.tree_inline_edit.take() else {
        return;
    };
    let raw_name = weak
        .upgrade()
        .map(|a| a.get_tree_rename_text().to_string())
        .unwrap_or_else(|| s.tree_rename_text.clone());
    s.tree_rename_text.clear();

    let new_name = raw_name.trim().to_string();
    match mode {
        TreeInlineMode::Rename(from_rel) => {
            let old_name = name_of(&from_rel);
            if new_name.is_empty() || new_name == old_name {
                bump_tree_focus(weak);
                return;
            }
            if new_name.contains('/')
                || new_name.contains('\\')
                || new_name == "."
                || new_name == ".."
            {
                s.message = format!("Invalid name: {new_name}");
                bump_tree_focus(weak);
                return;
            }
            let parent = Path::new(&from_rel)
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let to_rel = join_rel(&parent, &new_name);
            let mut args = HashMap::new();
            args.insert("from".to_string(), ArgValue::Path(from_rel.clone()));
            args.insert("to".to_string(), ArgValue::Path(to_rel.clone()));
            match execute_command(&mut s.editor, "rename-path", &args) {
                Ok(()) => {
                    rewrite_expanded_prefix(s, &from_rel, &to_rel);
                    s.tree_selected = to_rel;
                    s.message = format!("Renamed {old_name} → {new_name}");
                    s.tree_epoch = u64::MAX;
                    s.editor.frame_dirty = true;
                }
                Err(e) => s.message = e,
            }
            bump_tree_focus(weak);
        }
        TreeInlineMode::NewFile(parent) => {
            if new_name.is_empty() {
                bump_tree_focus(weak);
                return;
            }
            if !valid_create_rel(&new_name) {
                s.message = format!("Invalid file name: {new_name}");
                bump_tree_focus(weak);
                return;
            }
            let new_rel = join_rel(&parent, &new_name);
            let mut args = HashMap::new();
            args.insert("path".to_string(), ArgValue::Path(new_rel.clone()));
            match execute_command(&mut s.editor, "create-file", &args) {
                Ok(()) => {
                    for anc in ancestor_dirs(&new_rel) {
                        s.expanded.insert(anc);
                    }
                    s.tree_selected = new_rel;
                    s.message.clear();
                    s.tree_epoch = u64::MAX;
                    s.editor.frame_dirty = true;
                    if let Some(a) = weak.upgrade() {
                        a.invoke_focus_editor();
                    }
                }
                Err(e) => {
                    s.message = e;
                    bump_tree_focus(weak);
                }
            }
        }
        TreeInlineMode::NewFolder(parent) => {
            if new_name.is_empty() {
                bump_tree_focus(weak);
                return;
            }
            if !valid_create_rel(&new_name) {
                s.message = format!("Invalid folder name: {new_name}");
                bump_tree_focus(weak);
                return;
            }
            let new_rel = join_rel(&parent, &new_name);
            let mut args = HashMap::new();
            args.insert("path".to_string(), ArgValue::Path(new_rel.clone()));
            match execute_command(&mut s.editor, "create-dir", &args) {
                Ok(()) => {
                    for anc in ancestor_dirs(&new_rel) {
                        s.expanded.insert(anc);
                    }
                    s.tree_selected = new_rel;
                    s.message.clear();
                    s.tree_epoch = u64::MAX;
                    s.editor.frame_dirty = true;
                }
                Err(e) => s.message = e,
            }
            bump_tree_focus(weak);
        }
    }
}

pub(crate) fn cancel_rename(weak: &slint::Weak<AppWindow>, s: &mut AppState) {
    if s.tree_inline_edit.take().is_some() {
        s.tree_rename_text.clear();
        bump_tree_focus(weak);
    }
}

fn join_rel(parent: &str, name: &str) -> String {
    let trimmed = name.trim_matches('/');
    if parent.is_empty() {
        trimmed.to_string()
    } else {
        format!("{parent}/{trimmed}")
    }
}

fn valid_create_rel(name: &str) -> bool {
    !name.starts_with('/')
        && !name.contains('\\')
        && name
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

pub(crate) fn request_delete_many(s: &mut AppState, rel_paths: Vec<String>) {
    let targets: Vec<DeleteTarget> = rel_paths
        .into_iter()
        .filter(|p| !p.is_empty())
        .map(|rel_path| {
            let is_dir = s.dirs.contains(&rel_path) || Path::new(&absolute(s, &rel_path)).is_dir();
            DeleteTarget {
                name: name_of(&rel_path),
                rel_path,
                is_dir,
            }
        })
        .collect();
    if targets.is_empty() {
        return;
    }
    s.delete_confirm = Some(DeleteConfirmState { targets });
}

pub(crate) fn resolve_delete(weak: &slint::Weak<AppWindow>, s: &mut AppState, cmd: &str) {
    let Some(pending) = s.delete_confirm.take() else {
        return;
    };
    if cmd == "delete:confirm" {
        let rels: Vec<String> = pending.targets.iter().map(|t| t.rel_path.clone()).collect();
        let next_sel = rels
            .last()
            .map(|last| neighbor_path(&s.tree_visible_paths, last))
            .unwrap_or_default();
        match kernel::project::file_ops::delete_batch(&mut s.editor, &rels) {
            Ok(count) => {
                for rel in &rels {
                    remove_expanded_prefix(s, rel);
                }
                set_single_selection(s, &next_sel);
                s.message = if count == 1 {
                    format!("Deleted {} (Undo available)", pending.display_name())
                } else {
                    format!("Deleted {count} items (Undo available)")
                };
                s.tree_epoch = u64::MAX;
                s.editor.frame_dirty = true;
            }
            Err(e) => s.message = e,
        }
    } else {
        s.message.clear();
    }
    bump_tree_focus(weak);
}

pub(crate) fn handle_tree_key(weak: &slint::Weak<AppWindow>, s: &mut AppState, key: &str) {
    if s.context_menu.is_some() {
        s.context_menu = None;
        if key == "esc" {
            return;
        }
    }
    if s.delete_confirm.is_some() {
        match key {
            "return" => resolve_delete(weak, s, "delete:confirm"),
            "esc" => resolve_delete(weak, s, "delete:cancel"),
            _ => {}
        }
        return;
    }
    if s.tree_inline_edit.is_some() {
        if key == "esc" {
            cancel_rename(weak, s);
        }
        return;
    }

    s.editor.keymaps.push_layer("project-tree");
    let resolved = s.editor.keymaps.resolve(key);
    s.editor.keymaps.pop_layer("project-tree");

    if let Some(cmd) = resolved {
        match execute_command(&mut s.editor, &cmd, &HashMap::new()) {
            Ok(()) => {}
            Err(e) => s.message = e,
        }
        s.editor.dispatch_events_scoped();
        s.editor.frame_dirty = true;
    }
}

pub(crate) fn handle_request(
    weak: &slint::Weak<AppWindow>,
    s: &mut AppState,
    request: &str,
) -> bool {
    match request {
        "tree:focus" => {
            s.rail = 0;
            s.project_view_mode = 0;
            s.sidebar_open = true;
            if s.tree_selected.is_empty() {
                s.tree_selected = active_tree_path(s);
            }
            bump_tree_focus(weak);
        }
        "tree:up" => move_selection(s, -1, false),
        "tree:down" => move_selection(s, 1, false),
        "tree:select-up" => move_selection(s, -1, true),
        "tree:select-down" => move_selection(s, 1, true),
        "tree:select-all" => {
            s.tree_selected_set = s.tree_visible_paths.iter().cloned().collect();
            if s.tree_selected.is_empty()
                && let Some(first) = s.tree_visible_paths.first()
            {
                s.tree_selected = first.clone();
                s.tree_selection_anchor = first.clone();
            }
        }
        "tree:expand" => {
            let sel = active_tree_path(s);
            if !sel.is_empty() && s.dirs.contains(&sel) {
                if !s.expanded.contains(&sel) {
                    s.expanded.insert(sel);
                } else {
                    move_selection(s, 1, false);
                }
            }
        }
        "tree:collapse" => {
            let sel = active_tree_path(s);
            if !sel.is_empty() {
                if s.dirs.contains(&sel) && s.expanded.contains(&sel) {
                    s.expanded.remove(&sel);
                } else if let Some(parent) = Path::new(&sel).parent() {
                    let parent_str = parent.to_string_lossy().into_owned();
                    if !parent_str.is_empty() {
                        set_single_selection(s, &parent_str);
                    }
                }
            }
        }
        "tree:open" => {
            let paths = selected_paths(s);
            if paths.is_empty() {
                return true;
            }
            if paths.len() == 1 && s.dirs.contains(&paths[0]) {
                let dir = paths[0].clone();
                if !s.expanded.remove(&dir) {
                    s.expanded.insert(dir);
                }
            } else {
                let mut opened_any = false;
                for p in paths {
                    if s.dirs.contains(&p) {
                        continue;
                    }
                    let mut args = HashMap::new();
                    args.insert("path".to_string(), ArgValue::Path(p));
                    match execute_command(&mut s.editor, "open-file", &args) {
                        Ok(()) => opened_any = true,
                        Err(e) => s.message = e,
                    }
                }
                if opened_any {
                    s.message.clear();
                    if let Some(a) = weak.upgrade() {
                        a.invoke_focus_editor();
                    }
                }
                s.editor.frame_dirty = true;
            }
        }
        "tree:rename" => {
            let sel = active_tree_path(s);
            begin_rename(weak, s, sel);
        }
        "tree:delete" => {
            let paths = selected_paths(s);
            request_delete_many(s, paths);
        }
        "tree:new-file" => {
            let sel = active_tree_path(s);
            begin_new_file(weak, s, &sel);
        }
        "tree:new-folder" => {
            let sel = active_tree_path(s);
            begin_new_folder(weak, s, &sel);
        }
        "tree:copy-path" => {
            let paths = selected_paths(s);
            copy_paths(s, &paths);
        }
        "tree:reveal" => {
            let sel = active_tree_path(s);
            if !sel.is_empty() {
                reveal_in_os(s, &sel);
            }
        }
        "tree:filter" => {
            s.tree_filter_active = !s.tree_filter_active;
            if !s.tree_filter_active {
                s.tree_filter.clear();
                bump_tree_focus(weak);
            }
        }
        "tree:refresh" => match execute_command(&mut s.editor, "index-project", &HashMap::new()) {
            Ok(()) => s.message.clear(),
            Err(e) => s.message = e,
        },
        "tree:undo" => match kernel::project::file_ops::undo(&mut s.editor) {
            Ok(msg) => {
                s.message = msg;
                s.tree_epoch = u64::MAX;
            }
            Err(e) => s.message = e,
        },
        "tree:redo" => match kernel::project::file_ops::redo(&mut s.editor) {
            Ok(msg) => {
                s.message = msg;
                s.tree_epoch = u64::MAX;
            }
            Err(e) => s.message = e,
        },
        "tree:escape" => {
            if s.tree_inline_edit.is_some() {
                cancel_rename(weak, s);
            } else if s.tree_selected_set.len() > 1 {
                let sel = active_tree_path(s);
                set_single_selection(s, &sel);
            } else if s.tree_filter_active {
                s.tree_filter_active = false;
                s.tree_filter.clear();
                bump_tree_focus(weak);
            } else if let Some(a) = weak.upgrade() {
                a.invoke_focus_editor();
            }
        }
        _ => return false,
    }
    true
}

fn move_selection(s: &mut AppState, delta: isize, extend: bool) {
    if s.tree_visible_paths.is_empty() {
        return;
    }
    let current = active_tree_path(s);
    let idx = s
        .tree_visible_paths
        .iter()
        .position(|p| p == &current)
        .unwrap_or(0);
    let next = (idx as isize + delta).clamp(0, s.tree_visible_paths.len() as isize - 1) as usize;
    let next_path = s.tree_visible_paths[next].clone();
    if extend {
        let anchor = if !s.tree_selection_anchor.is_empty() {
            s.tree_selection_anchor.clone()
        } else {
            current
        };
        select_range(s, &anchor, &next_path);
        s.tree_selected = next_path;
    } else {
        set_single_selection(s, &next_path);
    }
}

fn select_range(s: &mut AppState, anchor: &str, target: &str) {
    let a = s.tree_visible_paths.iter().position(|p| p == anchor);
    let b = s.tree_visible_paths.iter().position(|p| p == target);
    s.tree_selected_set.clear();
    if let (Some(i), Some(j)) = (a, b) {
        let (lo, hi) = if i <= j { (i, j) } else { (j, i) };
        for p in &s.tree_visible_paths[lo..=hi] {
            s.tree_selected_set.insert(p.clone());
        }
        s.tree_selection_anchor = anchor.to_string();
    } else if !target.is_empty() {
        s.tree_selected_set.insert(target.to_string());
        s.tree_selection_anchor = target.to_string();
    }
}

fn neighbor_path(paths: &[String], target: &str) -> String {
    let Some(idx) = paths.iter().position(|p| p == target) else {
        return String::new();
    };
    if idx + 1 < paths.len() {
        paths[idx + 1].clone()
    } else if idx > 0 {
        paths[idx - 1].clone()
    } else {
        String::new()
    }
}

fn rewrite_expanded_prefix(s: &mut AppState, from: &str, to: &str) {
    let prefix = format!("{from}/");
    let to_prefix = format!("{to}/");
    let updated: Vec<String> = s
        .expanded
        .iter()
        .map(|p| {
            if p == from {
                to.to_string()
            } else if let Some(rest) = p.strip_prefix(&prefix) {
                format!("{to_prefix}{rest}")
            } else {
                p.clone()
            }
        })
        .collect();
    s.expanded = updated.into_iter().collect();
}

fn remove_expanded_prefix(s: &mut AppState, path: &str) {
    let prefix = format!("{path}/");
    s.expanded.retain(|p| p != path && !p.starts_with(&prefix));
}

pub(crate) fn reveal_in_os(s: &mut AppState, rel_path: &str) {
    let path = absolute(s, rel_path);
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open")
        .args(["-R", &path])
        .status()
        .map(|_| ())
        .map_err(|e| e.to_string());
    #[cfg(target_os = "linux")]
    let result = std::process::Command::new("xdg-open")
        .arg(dir_of(s, &path))
        .status()
        .map(|_| ())
        .map_err(|e| e.to_string());
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("explorer")
        .arg(format!("/select,{path}"))
        .status()
        .map(|_| ())
        .map_err(|e| e.to_string());
    match result {
        Ok(()) => s.message.clear(),
        Err(e) => s.message = e,
    }
}

fn dir_of(s: &AppState, path: &str) -> String {
    if s.dirs.contains(path) {
        path.to_string()
    } else {
        Path::new(path)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

fn absolute(s: &AppState, rel: &str) -> String {
    match &s.editor.project_manager.project.root {
        Some(root) if !Path::new(rel).is_absolute() => {
            root.join(rel).to_string_lossy().into_owned()
        }
        _ => rel.to_string(),
    }
}

fn name_of(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}
