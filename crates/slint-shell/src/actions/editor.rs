//! Editor-surface wiring: keyboard, mouse, tabs, tree, rail, and the
//! command dispatcher shared by menus and toolbar buttons.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use kernel::command::execute_command;
use kernel::render::tabs;
use slint::ComponentHandle;

use super::settings;
use crate::{AppState, AppWindow, input, logical_size, projection, sync::refresh};

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_key(move |text, ctrl, shift, alt, meta| {
            let Ok(mut s) = state.try_borrow_mut() else {
                return;
            };
            let key =
                if s.double_shift
                    .on_key_pressed(&text, ctrl, alt, meta, std::time::Instant::now())
                {
                    "double-shift".to_string()
                } else {
                    let Some(k) = input::translate_key(&text, ctrl, shift, alt, meta) else {
                        return;
                    };
                    k
                };
            // An open context menu dismisses on the first key: Escape
            // consumes it, everything else closes it and flows on.
            if s.context_menu.is_some() {
                s.context_menu = None;
                if key == "esc" {
                    refresh(&weak, &mut s);
                    return;
                }
            }
            // The New Project wizard is modal while it has no text field
            // focused: Escape closes, Return creates, arrows move the
            // template selection, everything else stays out of the buffer.
            if s.new_project.visible {
                match key.as_str() {
                    "esc" if !s.editor.integrations.template_jobs.is_generating() => {
                        crate::new_project::close(&mut s);
                    }
                    "return" | "enter"
                        if s.new_project.can_create && !s.editor.integrations.template_jobs.is_generating() =>
                    {
                        crate::new_project::command(&weak, &mut s, "new-project:create");
                        return;
                    }
                    "up" => {
                        crate::new_project::command(&weak, &mut s, "new-project:move:-1");
                        return;
                    }
                    "down" => {
                        crate::new_project::command(&weak, &mut s, "new-project:move:1");
                        return;
                    }
                    _ => {}
                }
                return;
            }
            // The unsaved-changes dialog is modal: Return saves, Escape
            // cancels, and everything else stays out of the buffer.
            if s.quit_confirm_visible {
                match key.as_str() {
                    "return" => crate::lifecycle::confirm_command(&weak, &mut s, "quit:save"),
                    "esc" => crate::lifecycle::confirm_command(&weak, &mut s, "quit:cancel"),
                    _ => {}
                }
                return;
            }
            if s.delete_confirm.is_some() {
                match key.as_str() {
                    "return" => {
                        super::tree_ops::resolve_delete(&weak, &mut s, "delete:confirm");
                        refresh(&weak, &mut s);
                    }
                    "esc" => {
                        super::tree_ops::resolve_delete(&weak, &mut s, "delete:cancel");
                        refresh(&weak, &mut s);
                    }
                    _ => {}
                }
                return;
            }
            // An install offer is modal too: Return accepts, Escape declines.
            if !s.editor.chrome.offers.is_empty() {
                match key.as_str() {
                    "return" => crate::offers::resolve_command(&weak, &mut s, "offer:accept"),
                    "esc" => crate::offers::resolve_command(&weak, &mut s, "offer:decline"),
                    _ => {}
                }
                return;
            }
            kernel::input::dispatch_key(&mut s.editor, &key);
            s.editor.frame_dirty = true;
            let already_scheduled = s.refresh_scheduled;
            if !already_scheduled {
                s.refresh_scheduled = true;
            }
            drop(s);
            if !already_scheduled {
                let state_cb = Rc::clone(&state);
                let weak_cb = weak.clone();
                slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                    if let Ok(mut s) = state_cb.try_borrow_mut() {
                        s.refresh_scheduled = false;
                        if s.editor.frame_dirty {
                            s.editor.frame_dirty = false;
                            refresh(&weak_cb, &mut s);
                        }
                    }
                });
            }
        });
    }
    {
        let state = Rc::clone(&state);
        app.on_key_released(move |text, _ctrl, _shift, _alt, _meta| {
            if let Ok(mut s) = state.try_borrow_mut() {
                s.double_shift
                    .on_key_released(&text, std::time::Instant::now());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_tab_clicked(move |index| {
            let Ok(mut s) = state.try_borrow_mut() else {
                return;
            };
            let idx = index.max(0) as usize;
            let tabs = tabs::collect_tabs(&s.editor);
            if let Some(tab) = tabs.get(idx) {
                s.editor.db.active_tab = None;
                s.editor.view_tree.focus(tab.window_id);
                s.editor.invalidation.mark(
                    kernel::render::damage::DirtyMask::SURFACE
                        | kernel::render::damage::DirtyMask::CHROME_TABS
                        | kernel::render::damage::DirtyMask::MINIMAP,
                );
                s.editor.frame_dirty = true;
            } else if let Some(db_tab) = s.editor.db.tabs.get(idx - tabs.len()) {
                s.editor.db.active_tab = Some(db_tab.id);
                s.editor.invalidation.mark(
                    kernel::render::damage::DirtyMask::SURFACE
                        | kernel::render::damage::DirtyMask::CHROME_TABS,
                );
                s.editor.frame_dirty = true;
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_tab_closed(move |index| {
            let Ok(mut s) = state.try_borrow_mut() else {
                return;
            };
            let idx = index.max(0) as usize;
            let tabs = tabs::collect_tabs(&s.editor);
            if let Some(tab) = tabs.get(idx) {
                tabs::close_tab(&mut s.editor, tab.window_id);
                s.editor.frame_dirty = true;
            } else if let Some(db_tab) = s.editor.db.tabs.get(idx - tabs.len()) {
                let id = db_tab.id;
                s.editor.db.close_tab(id);
                s.editor.frame_dirty = true;
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rail_selected(move |index| {
            let Ok(mut s) = state.try_borrow_mut() else {
                return;
            };
            if s.rail == index {
                s.sidebar_open = !s.sidebar_open;
            } else {
                s.rail = index;
                s.sidebar_open = true;
                if index == 1 {
                    let _ = execute_command(&mut s.editor, "vc-refresh", &HashMap::new());
                } else if index == 0 && s.project_view_mode == 1 {
                    let buf_key = kernel::input::focused_buffer_id(&s.editor);
                    kernel::outline::request(&mut s.editor, buf_key);
                }
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_outline_clicked(move |line, col| {
            let Ok(mut s) = state.try_borrow_mut() else {
                return;
            };
            let mut args = HashMap::new();
            args.insert(
                "line".to_string(),
                kernel::command::args::ArgValue::Integer((line + 1) as i64),
            );
            let _ = execute_command(&mut s.editor, "goto-line", &args);
            let buf_key = kernel::input::focused_buffer_id(&s.editor);
            if let Some(view) = s.editor.view_of_buffer_mut(buf_key) {
                let target_col = col.max(0) as usize;
                let max_len = view.buffer.lock().unwrap_or_else(|e| e.into_inner()).len();
                let new_off = (view.cursor.offset + target_col).min(max_len);
                view.set_cursor(new_off);
            }
            s.editor.frame_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_outline_toggle_collapse(move |id| {
            let Ok(mut s) = state.try_borrow_mut() else {
                return;
            };
            let id = id.to_string();
            if !s.outline_collapsed.remove(&id) {
                s.outline_collapsed.insert(id);
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_outline_toolbar(move |action| {
            let Ok(mut s) = state.try_borrow_mut() else {
                return;
            };
            match action.as_str() {
                "filter" => {
                    s.outline_filter_active = !s.outline_filter_active;
                    if !s.outline_filter_active {
                        s.outline_filter.clear();
                    }
                }
                "sort" => {
                    s.outline_sort_alpha = !s.outline_sort_alpha;
                }
                "expand-all" => {
                    s.outline_collapsed.clear();
                }
                "collapse-all" => {
                    let buf_key = kernel::input::focused_buffer_id(&s.editor);
                    let syms = kernel::outline::effective_symbols(&s.editor, buf_key);
                    s.outline_collapsed = projection::outline::collect_container_ids(&syms);
                }
                _ => {}
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_outline_filter_edited(move || {
            let Ok(mut s) = state.try_borrow_mut() else {
                return;
            };
            if let Some(a) = weak.upgrade() {
                s.outline_filter = a.get_outline_filter().to_string();
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_outline_refresh(move || {
            let Ok(mut s) = state.try_borrow_mut() else {
                return;
            };
            let buf_key = kernel::input::focused_buffer_id(&s.editor);
            kernel::outline::request(&mut s.editor, buf_key);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_refactor_preview_apply(move || {
            let Ok(mut s) = state.try_borrow_mut() else {
                return;
            };
            if let Some(pending) = s.editor.pending_refactor_mut().take() {
                match kernel::semantic::edit_apply::apply_pending_refactor(&mut s.editor, &pending)
                {
                    Ok(count) => {
                        s.message = format!("{} applied across {count} file(s)", pending.title);
                    }
                    Err(err) => {
                        s.message = err;
                    }
                }
                s.editor.frame_dirty = true;
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_refactor_preview_cancel(move || {
            let Ok(mut s) = state.try_borrow_mut() else {
                return;
            };
            *s.editor.pending_refactor_mut() = None;
            s.message = "Refactor cancelled".into();
            s.editor.frame_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_menu_opened(move |title, x| {
            let Ok(mut s) = state.try_borrow_mut() else {
                return;
            };
            let next = projection::menu_title(&title);
            if s.menu_visible && s.menu_title == Some(next) {
                s.menu_visible = false;
                s.menu_title = None;
            } else {
                let width = weak
                    .upgrade()
                    .map(|a| logical_size(&a).0)
                    .unwrap_or(1200.0);
                s.menu_title = Some(next);
                s.menu_x = x.min(width - 212.0).max(4.0);
                s.menu_visible = true;
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_menu_hovered(move |title, x| {
            let Ok(mut s) = state.try_borrow_mut() else {
                return;
            };
            if !s.menu_visible {
                return;
            }
            let width = weak
                .upgrade()
                .map(|a| logical_size(&a).0)
                .unwrap_or(1200.0);
            s.menu_title = Some(projection::menu_title(&title));
            s.menu_x = x.min(width - 212.0).max(4.0);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_menu_dismissed(move || {
            let Ok(mut s) = state.try_borrow_mut() else {
                return;
            };
            s.menu_visible = false;
            s.menu_title = None;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_command(move |command| {
            let Ok(mut s) = state.try_borrow_mut() else {
                return;
            };
            let command = command.to_string();
            match command.as_str() {
                "open-file-dialog" => {
                    super::open_file_dialog(&mut s);
                }
                "open-project-dialog" => {
                    super::open_project_dialog(&mut s);
                }
                "new-window" => {
                    super::window::open_new_window(&mut s);
                }
                "open-project-new-window-dialog" => {
                    super::window::open_project_new_window_dialog(&mut s);
                }
                "toggle-theme" => {
                    let current = s
                        .editor
                        .options
                        .get("gui-theme")
                        .cloned()
                        .unwrap_or_else(|| s.theme_name.clone());
                    let next = crate::theme::next_theme(&s.editor, &current);
                    s.editor.options.insert("gui-theme".into(), next);
                    kernel::state::persist::save_settings(&s.editor);
                    s.theme_name.clear();
                }
                "rail:0" | "rail:1" | "rail:2" => {
                    s.rail = command.trim_start_matches("rail:").parse().unwrap_or(0);
                    if s.rail == 1 {
                        let _ = execute_command(&mut s.editor, "vc-refresh", &HashMap::new());
                    }
                }
                "debug-config" | "dbg-start" => {
                    s.rail = 2;
                    match execute_command(&mut s.editor, &command, &HashMap::new()) {
                        Ok(()) => s.message.clear(),
                        Err(e) => s.message = e,
                    }
                }
                "run-config" => {
                    s.bottom = 2;
                    match execute_command(&mut s.editor, &command, &HashMap::new()) {
                        Ok(()) => s.message.clear(),
                        Err(e) => s.message = e,
                    }
                }
                "new-project-dialog" => {
                    crate::new_project::open(&weak, &mut s);
                }
                c if c.starts_with("new-project:") => {
                    crate::new_project::command(&weak, &mut s, c);
                }
                c if c.starts_with("quit:") => {
                    crate::lifecycle::confirm_command(&weak, &mut s, c);
                }
                c if c.starts_with("delete:") => {
                    super::tree_ops::resolve_delete(&weak, &mut s, c);
                }
                c if c.starts_with("offer:") => {
                    crate::offers::resolve_command(&weak, &mut s, c);
                }
                "conflict:reload" => {
                    if let Some(conflict) = s.editor.chrome.file_conflicts.first().cloned() {
                        kernel::storage::reload::resolve_conflict_reload(
                            &mut s.editor,
                            conflict.buf_key,
                        );
                    }
                }
                "conflict:keep" => {
                    if let Some(conflict) = s.editor.chrome.file_conflicts.first().cloned() {
                        kernel::storage::reload::resolve_conflict_keep(
                            &mut s.editor,
                            conflict.buf_key,
                        );
                    }
                }
                "dialog:icons-gallery" => {
                    crate::actions::gallery::open(&weak, &mut s);
                }
                "dialog:run-configs" => {
                    crate::actions::run_config::open(&mut s);
                }
                "dialog:remote" => {
                    crate::actions::remote::open(&mut s);
                }
                "dialog:merge" => {
                    crate::actions::merge_rebase::open(&mut s, 0);
                }
                "dialog:rebase" => {
                    crate::actions::merge_rebase::open(&mut s, 1);
                }
                "dialog:profiler" => {
                    crate::actions::profiler::open(&mut s, 0);
                }
                "dialog:coverage" => {
                    crate::actions::profiler::open(&mut s, 1);
                }
                c if c.starts_with("settings:") || c.starts_with("dialog:") => {
                    settings::command(&weak, &mut s, &command);
                }
                _ => match execute_command(&mut s.editor, &command, &HashMap::new()) {
                    Ok(()) => s.message.clear(),
                    Err(e) => s.message = e,
                },
            }
            let focus_terminal = matches!(command.as_str(), "terminal-start" | "terminal-focus")
                && s.editor.io.terminals.focused.is_some();
            if focus_terminal {
                s.bottom = 0;
            }
            s.menu_visible = false;
            s.menu_title = None;
            s.editor.invalidation.mark(
                kernel::render::damage::DirtyMask::SURFACE
                    | kernel::render::damage::DirtyMask::CHROME_TABS
                    | kernel::render::damage::DirtyMask::MINIMAP,
            );
            s.editor.frame_dirty = true;
            refresh(&weak, &mut s);
            if focus_terminal && let Some(app) = weak.upgrade() {
                app.set_terminal_focus_seq(app.get_terminal_focus_seq() + 1);
            }
        });
    }

    // ── Editor pane mouse ────────────────────────────────────────────────
    super::editor_scrollbar::install(app, Rc::clone(&state));
    super::editor_mouse::install(app, state);
}
