//! Preview pane and Test Explorer callback wiring.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use kernel::command::execute_command;
use kernel::state::preview::PreviewMode;
use slint::ComponentHandle;

use crate::{
    AppState, AppWindow,
    sync::preview::{current_buffer_id, sync_current_buffer_preview},
    sync::refresh,
};

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_preview_close(move || {
            let mut s = state.borrow_mut();
            let closed_buf = current_buffer_id(&s.editor)
                .is_some_and(|id| s.editor.previews.close_for_buffer(id));
            if !closed_buf && let Some(id) = s.editor.previews.active_session {
                s.editor.previews.close_session(id);
            }
            s.editor.frame_dirty = true;
            refresh(&weak, &mut s);
            if let Some(app) = weak.upgrade() {
                app.invoke_focus_editor();
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_preview_set_mode(move |mode| {
            let mut s = state.borrow_mut();
            let Some(parsed) = PreviewMode::parse(mode.as_str()) else {
                return;
            };
            if let Some(buf_id) = current_buffer_id(&s.editor) {
                if parsed == PreviewMode::Editor {
                    s.editor
                        .previews
                        .set_buffer_mode(buf_id, PreviewMode::Editor);
                    if s.editor.previews.standalone_session().is_some() {
                        s.editor.previews.mode = PreviewMode::Editor;
                    }
                } else if !sync_current_buffer_preview(&mut s.editor, parsed)
                    && let Some(id) = s.editor.previews.active_session
                    && let Some(sess) = s.editor.previews.get_mut(id)
                    && sess.buffer_id.is_none()
                {
                    sess.mode = parsed;
                    s.editor.previews.mode = parsed;
                }
            } else if let Some(id) = s.editor.previews.active_session
                && let Some(sess) = s.editor.previews.get_mut(id)
                && sess.buffer_id.is_none()
            {
                sess.mode = parsed;
                s.editor.previews.mode = parsed;
            }
            s.editor.frame_dirty = true;
            refresh(&weak, &mut s);
            if parsed == PreviewMode::Editor
                && let Some(app) = weak.upgrade()
            {
                app.invoke_focus_editor();
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_preview_set_viewport(move |preset| {
            let mut s = state.borrow_mut();
            let session_id = current_buffer_id(&s.editor)
                .and_then(|id| s.editor.previews.session_for_buffer(id))
                .map(|sess| sess.id)
                .or(s.editor.previews.active_session);
            if let Some(id) = session_id {
                s.editor.previews.set_viewport(id, preset.as_str());
            }
            s.editor.frame_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        app.on_preview_open_external(move |url| {
            let target = if url.is_empty() {
                "http://localhost:3000"
            } else {
                url.as_str()
            };
            #[cfg(target_os = "macos")]
            let _ = std::process::Command::new("open").arg(target).spawn();
            #[cfg(target_os = "linux")]
            let _ = std::process::Command::new("xdg-open").arg(target).spawn();
            #[cfg(target_os = "windows")]
            let _ = std::process::Command::new("cmd")
                .args(["/C", "start", target])
                .spawn();
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_preview_resized(move |delta, total_width| {
            if let Some(app) = weak.upgrade() {
                let max_w = (total_width - 220.0).max(220.0);
                let next = (app.get_preview_width() + delta).clamp(220.0, max_w);
                app.set_preview_width(next);
            }
            let mut s = state.borrow_mut();
            s.editor.frame_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        app.on_preview_copy_code(move |code| {
            let mut s = state.borrow_mut();
            s.editor.clipboard.set_text(code.as_str());
            s.editor.show_message(
                kernel::state::MessageKind::Info,
                "Copied code block to clipboard",
            );
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_test_discover(move || {
            let mut s = state.borrow_mut();
            let _ = execute_command(&mut s.editor, "test-discover-current", &HashMap::new());
            s.editor.frame_dirty = true;
            refresh(&weak, &mut s);
        });
    }
}
