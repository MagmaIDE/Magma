//! Actions for generic dockable `DockArea` / `ToolWindowRegistry` panels.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use kernel::command::args::ArgValue;
use kernel::command::{execute_command, execute_command_line};
use kernel::render::damage::DirtyMask;
use kernel::state::tool_windows::ToolWindowSide;
use slint::ComponentHandle;

use crate::{AppState, AppWindow, sync::refresh};

fn side_slot(side: ToolWindowSide) -> usize {
    match side {
        ToolWindowSide::Left => 0,
        ToolWindowSide::Right => 1,
        ToolWindowSide::Bottom | ToolWindowSide::Floating => 2,
    }
}

pub(crate) fn focus_panel(s: &mut AppState, id: &str) {
    if let Some(side) = s.editor.tool_windows.get(id).map(|p| p.side) {
        s.editor.tool_windows.set_visible(id, true);
        s.active_dock_panels[side_slot(side)] = Some(id.to_string());
        s.editor.invalidation.mark(DirtyMask::TOOL_WINDOWS);
        s.editor.frame_dirty = true;
    }
}

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_dock_panel_selected(move |id| {
            let mut s = state.borrow_mut();
            focus_panel(&mut s, id.as_str());
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_dock_panel_moved(move |id, side_str| {
            let mut s = state.borrow_mut();
            let side = ToolWindowSide::parse(side_str.as_str());
            if s.editor.tool_windows.set_dock(id.as_str(), side) {
                s.editor.tool_windows.set_visible(id.as_str(), true);
                s.active_dock_panels[side_slot(side)] = Some(id.to_string());
                s.editor.invalidation.mark(DirtyMask::TOOL_WINDOWS);
                s.editor.frame_dirty = true;
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_dock_panel_closed(move |id| {
            let mut s = state.borrow_mut();
            if s.editor.tool_windows.set_visible(id.as_str(), false) {
                for slot in &mut s.active_dock_panels {
                    if slot.as_deref() == Some(id.as_str()) {
                        *slot = None;
                    }
                }
                s.editor.invalidation.mark(DirtyMask::TOOL_WINDOWS);
                s.editor.frame_dirty = true;
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_dock_panel_action(move |cmd| {
            let mut s = state.borrow_mut();
            match execute_command_line(&mut s.editor, cmd.as_str()) {
                Ok(()) => s.message.clear(),
                Err(e) => s.message = e,
            }
            s.editor.frame_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_dock_panel_item_activated(move |path, line, cmd| {
            let mut s = state.borrow_mut();
            if !cmd.is_empty() {
                match execute_command_line(&mut s.editor, cmd.as_str()) {
                    Ok(()) => s.message.clear(),
                    Err(e) => s.message = e,
                }
            } else if !path.is_empty() {
                let mut open_args = HashMap::new();
                open_args.insert("path".to_string(), ArgValue::Path(path.to_string()));
                if let Err(e) = execute_command(&mut s.editor, "open-file", &open_args) {
                    s.message = e;
                } else {
                    s.message.clear();
                    if line > 0 {
                        let mut line_args = HashMap::new();
                        line_args.insert("line".to_string(), ArgValue::Integer(line as i64));
                        let _ = execute_command(&mut s.editor, "goto-line", &line_args);
                    }
                }
            }
            s.editor.frame_dirty = true;
            refresh(&weak, &mut s);
        });
    }
}
