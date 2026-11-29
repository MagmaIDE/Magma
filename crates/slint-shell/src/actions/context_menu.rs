//! Context menus: the right-click surface for tabs, the project tree, and
//! the editor.  The menu carries which object it was raised on so its
//! commands act on the right target; the shell's one overlay renders it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use kernel::command::execute_command;
use kernel::render::tabs;
use slint::ComponentHandle;

use super::tree_ops;
use crate::context::ContextTarget;
use crate::{AppState, AppWindow, sync::refresh};

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_tab_context(move |index, x, y| {
            let mut s = state.borrow_mut();
            s.context_menu = Some(ContextTarget::Tab(index.max(0) as usize));
            show(&weak, &mut s, x, y);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_tree_context(move |path, x, y| {
            let mut s = state.borrow_mut();
            let path_str = path.to_string();
            if !path_str.is_empty() && !s.tree_selected_set.contains(&path_str) {
                s.tree_selected = path_str.clone();
                s.tree_selected_set.clear();
                s.tree_selected_set.insert(path_str.clone());
                s.tree_selection_anchor = path_str.clone();
            }
            s.context_menu = Some(ContextTarget::Tree(path_str.clone()));
            s.context_path = path_str;
            show(&weak, &mut s, x, y);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_context_dismissed(move || {
            let mut s = state.borrow_mut();
            s.context_menu = None;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_context_command(move |cmd| {
            let mut s = state.borrow_mut();
            run_command(&weak, &mut s, &cmd);
            s.context_menu = None;
            refresh(&weak, &mut s);
        });
    }
}

/// The editor's right-click: raise the menu at the pointer after the mouse
/// event itself has been dispatched (cursor first, then the menu).
pub(super) fn raise_editor_menu(
    weak: &slint::Weak<AppWindow>,
    s: &mut AppState,
    x: f32,
    y: f32,
) {
    s.context_menu = Some(ContextTarget::Editor);
    show(weak, s, x, y);
}

/// Raise the shared overlay menu at a screen position (the database
/// explorer's right-click uses this).
pub(crate) fn raise(
    weak: &slint::Weak<AppWindow>,
    s: &mut AppState,
    x: f32,
    y: f32,
) {
    show(weak, s, x, y);
}

fn show(weak: &slint::Weak<AppWindow>, s: &mut AppState, x: f32, y: f32) {
    let has_selection = s.editor.selection.is_some();
    let items = s
        .context_menu
        .as_ref()
        .map(|target| crate::context::items_for(target, has_selection))
        .unwrap_or_default();
    // 26px per row + 9px per separator + 8px padding, matching MenuPopup.
    let menu_h = items
        .iter()
        .map(|i| if i.separator { 9.0 } else { 26.0 })
        .sum::<f32>()
        + 8.0;
    if let Some(a) = weak.upgrade() {
        a.set_context_items(slint::ModelRc::new(slint::VecModel::from(items)));
        a.set_context_menu_x(x);
        a.set_context_menu_y(y);
        a.set_context_menu_h(menu_h);
        a.set_context_menu_visible(true);
    }
    s.editor.frame_dirty = true;
}

fn run_command(weak: &slint::Weak<AppWindow>, s: &mut AppState, cmd: &str) {
    let target = s.context_menu.clone();
    match cmd {
        "context:tab-close" | "context:tab-close-others" | "context:tab-close-right"
        | "context:tab-close-all" | "context:tab-copy-path" => {
            let index = match target {
                Some(ContextTarget::Tab(i)) => i,
                _ => return,
            };
            let all = tabs::collect_tabs(&s.editor);
            let total = all.len() + s.editor.db.tabs.len();
            if cmd == "context:tab-copy-path" {
                if let Some(tab) = all.get(index) {
                    copy_buffer_path(s, tab.window_id);
                } else if let Some(db_tab) = s.editor.db.tabs.get(index.saturating_sub(all.len())) {
                    let title = db_tab.title.clone();
                    copy_absolute(s, &title);
                }
                return;
            }
            let close: Vec<usize> = match cmd {
                "context:tab-close" => vec![index],
                "context:tab-close-others" => (0..total).filter(|i| *i != index).collect(),
                "context:tab-close-right" => (index + 1..total).collect(),
                _ => (0..total).collect(),
            };
            let db_ids: Vec<u64> = s.editor.db.tabs.iter().map(|t| t.id).collect();
            let mut closed = 0;
            for i in close.into_iter().rev() {
                if let Some(tab) = all.get(i) {
                    tabs::close_tab(&mut s.editor, tab.window_id);
                    closed += 1;
                } else if let Some(&db_id) = db_ids.get(i - all.len()) {
                    s.editor.db.close_tab(db_id);
                    closed += 1;
                }
            }
            if cmd == "context:tab-close-others" && index >= all.len() {
                if let Some(&db_id) = db_ids.get(index - all.len()) {
                    s.editor.db.active_tab = Some(db_id);
                }
            }
            s.editor.frame_dirty = true;
            s.message = format!("Closed {closed} tab(s)");
        }
        "context:tree-new-file" => {
            let path = s.context_path.clone();
            tree_ops::begin_new_file(weak, s, &path);
        }
        "context:tree-new-folder" => {
            let path = s.context_path.clone();
            tree_ops::begin_new_folder(weak, s, &path);
        }
        "context:tree-copy-path" => {
            let paths = tree_ops::selected_paths_or(s, &s.context_path);
            tree_ops::copy_paths(s, &paths);
        }
        "context:tree-reveal" => {
            let path = s.context_path.clone();
            tree_ops::reveal_in_os(s, &path);
        }
        "context:db-refresh-node"
        | "context:db-open-table"
        | "context:db-open-structure"
        | "context:db-select-top"
        | "context:db-follow-fk"
        | "context:db-console"
        | "context:db-disconnect"
        | "context:db-properties"
        | "context:db-copy-name"
        | "context:db-copy-qualified" => {
            let key = match target {
                Some(ContextTarget::DbNode(key)) => key,
                _ => return,
            };
            let cmd = match cmd {
                "context:db-refresh-node" => "db-refresh-node",
                "context:db-open-table" => "db-open-table",
                "context:db-open-structure" => "db-open-structure",
                "context:db-select-top" => "db-select-top",
                "context:db-follow-fk" => "db-follow-fk",
                "context:db-console" => "db-console",
                "context:db-disconnect" => "db-disconnect",
                "context:db-properties" => {
                    let id = s.editor.db.active;
                    s.db_dialog = Some(super::db::open_dialog(&mut s.editor, id));
                    return;
                }
                "context:db-copy-name" => {
                    let name = key.rsplit('/').next().unwrap_or("");
                    copy_absolute(s, name);
                    return;
                }
                "context:db-copy-qualified" => {
                    let parts: Vec<&str> = key.split('/').filter(|p| !p.is_empty()).collect();
                    let qualified = match (parts.get(1), parts.get(3)) {
                        (Some(&schema), Some(&name)) if !schema.is_empty() && schema != "main" => {
                            format!("{schema}.{name}")
                        }
                        (_, Some(&name)) => name.to_string(),
                        _ => key.rsplit('/').next().unwrap_or("").to_string(),
                    };
                    copy_absolute(s, &qualified);
                    return;
                }
                _ => unreachable!(),
            };
            let mut args = HashMap::new();
            match cmd {
                "db-console" | "db-disconnect" => {}
                _ => {
                    args.insert(
                        "path".to_string(),
                        kernel::command::args::ArgValue::String(key.clone()),
                    );
                }
            }
            match execute_command(&mut s.editor, cmd, &args) {
                Ok(()) => s.message.clear(),
                Err(e) => s.message = e,
            }
        }
        "context:tree-rename" => {
            let path = s.context_path.clone();
            tree_ops::begin_rename(weak, s, path);
        }
        "context:tree-delete" => {
            let paths = tree_ops::selected_paths_or(s, &s.context_path);
            tree_ops::request_delete_many(s, paths);
        }
        "context:tree-undo" => {
            tree_ops::handle_request(weak, s, "tree:undo");
        }
        "context:agent-ask" => {
            if let Some(att) = super::agent_context::selection_attachment(s)
                .or_else(|| super::agent_context::active_buffer_attachment(s))
            {
                super::agent_context::push_unique_attachment(s, att);
            }
            s.agent_open = true;
            s.db_open = false;
            s.build_open = false;
            s.containers_open = false;
            s.message = "attached context to Agent".into();
        }
        // Editor menu rows carry kernel command names directly.
        other => match execute_command(&mut s.editor, other, &HashMap::new()) {
            Ok(()) => s.message.clear(),
            Err(e) => s.message = e,
        },
    }
}

fn absolute(s: &AppState, rel: &str) -> String {
    match &s.editor.project_manager.project.root {
        Some(root) if !std::path::Path::new(rel).is_absolute() => {
            root.join(rel).to_string_lossy().into_owned()
        }
        _ => rel.to_string(),
    }
}

pub(super) fn copy_absolute(s: &mut AppState, rel: &str) {
    let path = absolute(s, rel);
    s.editor.clipboard.set_text(&path);
    s.message = "Path copied".into();
}

fn copy_buffer_path(s: &mut AppState, window_id: kernel::state::id::WindowId) {
    let path = s
        .editor
        .view_tree
        .buffer(window_id)
        .and_then(|key| s.editor.buffers.get(key))
        .and_then(|arc| arc.lock().unwrap_or_else(|e| e.into_inner()).path.clone());
    match path {
        Some(p) => {
            s.editor.clipboard.set_text(&p);
            s.message = "Path copied".into();
        }
        None => s.message = "This tab has no file on disk.".into(),
    }
}
