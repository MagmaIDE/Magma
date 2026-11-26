//! Project-tree callback wiring: row activation, inline filter, and JetBrains
//! toolbar actions (locate opened file, auto-select, compact middle dirs,
//! expand/collapse all, refresh, open folder).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use kernel::command::args::ArgValue;
use kernel::command::execute_command;
use kernel::project::tree::ancestor_dirs;
use slint::ComponentHandle;

use crate::{AppState, AppWindow, projection, sync::refresh};

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_tree_clicked(move |path| {
            let path = path.to_string();
            let mut s = state.borrow_mut();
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
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_tree_toolbar(move |action| {
            let mut s = state.borrow_mut();
            handle_toolbar(&mut s, &action);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_tree_filter_edited(move || {
            let mut s = state.borrow_mut();
            if let Some(a) = weak.upgrade() {
                s.tree_filter = a.get_tree_filter().to_string();
            }
            refresh(&weak, &mut s);
        });
    }
}

fn locate_current_file(s: &mut AppState) {
    let path = projection::current_path(&s.editor);
    if path.is_empty() {
        return;
    }
    for dir in ancestor_dirs(&path) {
        if s.dirs.contains(&dir) {
            s.expanded.insert(dir);
        }
    }
}

fn handle_toolbar(s: &mut AppState, action: &str) {
    match action {
        "locate" => locate_current_file(s),
        "auto-select" => {
            s.tree_auto_select = !s.tree_auto_select;
            if s.tree_auto_select {
                locate_current_file(s);
            }
        }
        "compact" => {
            s.tree_compact_middle = !s.tree_compact_middle;
        }
        "filter" => {
            s.tree_filter_active = !s.tree_filter_active;
            if !s.tree_filter_active {
                s.tree_filter.clear();
            }
        }
        "expand-all" => {
            s.expanded = s.dirs.clone();
        }
        "collapse-all" => {
            s.expanded.clear();
        }
        "refresh" => match execute_command(&mut s.editor, "index-project", &HashMap::new()) {
            Ok(()) => s.message.clear(),
            Err(e) => s.message = e,
        },
        "open-folder" => {
            super::open_project_dialog(s);
        }
        _ => {}
    }
}
