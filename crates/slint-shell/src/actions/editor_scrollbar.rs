//! Scrollbar drag: moves the pane's viewport, never the cursor.

use std::cell::RefCell;
use std::rc::Rc;

use kernel::state::Editor;
use kernel::state::id::WindowId;
use slint::ComponentHandle;

use crate::sync::scrollbar::top_for_fraction;
use crate::{AppState, AppWindow, sync::refresh};

fn scroll_pane(ed: &mut Editor, pane_id: WindowId, fraction: f32) {
    let Some(buf_id) = ed.view_tree.window(pane_id).and_then(|p| p.buffer_id) else {
        return;
    };
    let total = ed
        .buffers
        .get(buf_id)
        .map(|a| a.lock().unwrap_or_else(|e| e.into_inner()).line_count())
        .unwrap_or(1);
    let cursor = ed
        .window_views
        .get(&(pane_id, buf_id))
        .or_else(|| ed.views.get(&buf_id))
        .map(|v| v.cursor.offset);
    if let Some(pane) = ed.view_tree.pane_mut(pane_id) {
        pane.scroll_offset = top_for_fraction(total, fraction);
        pane.scroll_pinned = true;
        pane.scroll_buf = Some(buf_id);
        pane.scroll_cursor = cursor;
    }
    ed.invalidation.mark_pane(
        pane_id,
        kernel::render::damage::DirtyMask::SURFACE | kernel::render::damage::DirtyMask::MINIMAP,
    );
    ed.frame_dirty = true;
}

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_scrollbar_dragged(move |fraction| {
            let mut s = state.borrow_mut();
            if let Some(pane_id) = s.editor.view_tree.focused_window() {
                scroll_pane(&mut s.editor, pane_id, fraction);
                refresh(&weak, &mut s);
            }
        });
    }
    {
        let weak = app.as_weak();
        app.on_pane_scrollbar_dragged(move |pane_id, fraction| {
            let mut s = state.borrow_mut();
            let id = WindowId(pane_id as u64);
            scroll_pane(&mut s.editor, id, fraction);
            refresh(&weak, &mut s);
        });
    }
}
