//! Callback wiring: Slint signals → commands and state changes.
//!
//! Every component callback lands here.  Actions go through the command
//! registry whenever one exists, so the Slint shell behaves exactly like the
//! keymap, the menu, and the egui chrome.  Wiring is grouped by surface:
//! editor input, docks, the agent tool window, and dialogs/settings.

mod agent;
mod agent_composer;
pub(crate) mod agent_context;
mod build_tools;
pub(crate) mod containers;
pub(crate) mod context_menu;
pub(crate) mod db;
mod debug;
mod dock;
pub(crate) mod dock_panels;
mod editor;
mod editor_mouse;
mod editor_scrollbar;
pub(crate) mod find_bar;
pub(crate) mod fonts;
pub(crate) mod gallery;
pub(crate) mod merge_rebase;
mod navigation;
pub(crate) mod picker;
pub(crate) mod plugins;
mod preview;
pub(crate) mod profiler;
pub(crate) mod remote;
pub(crate) mod run_config;
pub(crate) mod settings;
mod split_dnd;
mod tree;
pub(crate) mod tree_ops;
pub(crate) mod window;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use kernel::command::args::ArgValue;
use kernel::command::execute_command;

use slint::ComponentHandle;

use crate::{AppState, sync::refresh};

pub(crate) fn install(app: &crate::AppWindow, state: Rc<RefCell<AppState>>) {
    editor::install(app, Rc::clone(&state));
    split_dnd::install(app, Rc::clone(&state));
    tree::install(app, Rc::clone(&state));
    dock::install(app, Rc::clone(&state));
    dock_panels::install(app, Rc::clone(&state));
    db::install(app, Rc::clone(&state));
    preview::install(app, Rc::clone(&state));
    build_tools::install(app, Rc::clone(&state));
    containers::install(app, Rc::clone(&state));
    remote::install(app, Rc::clone(&state));
    merge_rebase::install(app, Rc::clone(&state));
    profiler::install(app, Rc::clone(&state));
    run_config::install(app, Rc::clone(&state));
    debug::install(app, Rc::clone(&state));
    agent::install(app, Rc::clone(&state));
    settings::install(app, Rc::clone(&state));
    navigation::install(app, Rc::clone(&state));
    find_bar::install(app, Rc::clone(&state));
    context_menu::install(app, Rc::clone(&state));
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_notify_dismiss(move |id| {
            let mut s = state.borrow_mut();
            s.editor.notifications.dismiss(id.max(0) as u64);
            s.editor.frame_dirty = true;
            refresh(&weak, &mut s);
        });
    }
}

/// File-picker → `open-file`.  Callers refresh afterwards.
pub(crate) fn open_file_dialog(s: &mut AppState) {
    let mut dialog = rfd::FileDialog::new();
    if let Some(root) = s.editor.project_manager.project.root.as_deref() {
        dialog = dialog.set_directory(root);
    }
    let Some(file) = dialog.pick_file() else {
        return;
    };
    let mut args = HashMap::new();
    args.insert(
        "path".to_string(),
        ArgValue::Path(file.to_string_lossy().into_owned()),
    );
    match execute_command(&mut s.editor, "open-file", &args) {
        Ok(()) => s.message.clear(),
        Err(e) => s.message = e,
    }
}

/// Folder-picker → `open-project`.  Shared by the editor's menu action and
/// the launcher window's Open Folder button.  Callers refresh afterwards.
pub(crate) fn open_project_dialog(s: &mut AppState) {
    let Some(dir) = rfd::FileDialog::new().pick_folder() else {
        return;
    };
    open_project_path(s, &dir.to_string_lossy());
}

/// `open-project` with a path, reporting failures on the status message.
pub(crate) fn open_project_path(s: &mut AppState, path: &str) {
    let mut args = HashMap::new();
    args.insert("path".to_string(), ArgValue::Path(path.to_string()));
    match execute_command(&mut s.editor, "open-project", &args) {
        Ok(()) => s.message.clear(),
        Err(e) => s.message = e,
    }
    s.tree_epoch = u64::MAX;
}
