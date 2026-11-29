//! Project-tree callback wiring: row activation, inline filter, and JetBrains
//! toolbar actions (locate opened file, auto-select, compact middle dirs,
//! expand/collapse all, refresh, open folder).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use kernel::command::execute_command;
use kernel::project::tree::ancestor_dirs;
use slint::ComponentHandle;

use crate::{AppState, AppWindow, input, projection, sync::refresh};

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_project_view_mode_changed(move |mode| {
            let mut s = state.borrow_mut();
            s.project_view_mode = mode;
            if mode == 1 {
                let buf_key = kernel::input::focused_buffer_id(&s.editor);
                kernel::outline::request(&mut s.editor, buf_key);
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_tree_clicked(move |path, toggle, range| {
            let mut s = state.borrow_mut();
            super::tree_ops::handle_row_click(&mut s, path.to_string(), toggle, range);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_tree_rename_commit(move || {
            let mut s = state.borrow_mut();
            super::tree_ops::commit_rename(&weak, &mut s);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_tree_rename_cancel(move || {
            let mut s = state.borrow_mut();
            super::tree_ops::cancel_rename(&weak, &mut s);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_tree_key(move |text, ctrl, shift, alt, meta| {
            let Some(key) = input::translate_key(&text, ctrl, shift, alt, meta) else {
                return;
            };
            let mut s = state.borrow_mut();
            super::tree_ops::handle_tree_key(&weak, &mut s, &key);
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
