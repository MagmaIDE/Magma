//! Drag-and-drop tab splitting: drag any tab from the TabStrip onto a pane's
//! left, right, top, bottom, or center zone to split or place it there.

use std::cell::RefCell;
use std::rc::Rc;

use kernel::render::tabs;
use kernel::render::view_tree::{LayoutConstraint, SplitDirection};
use kernel::state::id::WindowId;
use slint::ComponentHandle;

use crate::{AppState, AppWindow, pane, sync::refresh};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DropZone {
    Left,
    Right,
    Top,
    Bottom,
    Center,
}

fn compute_drop_zone(
    local_x: f32,
    local_y: f32,
    px: f32,
    py: f32,
    pw: f32,
    ph: f32,
) -> (DropZone, f32, f32, f32, f32, &'static str) {
    let pw = pw.max(1.0);
    let ph = ph.max(1.0);
    let rx = ((local_x - px) / pw).clamp(0.0, 1.0);
    let ry = ((local_y - py) / ph).clamp(0.0, 1.0);
    let dl = rx;
    let dr = 1.0 - rx;
    let dt = ry;
    let db = 1.0 - ry;
    let min_edge = dl.min(dr).min(dt).min(db);

    if min_edge > 0.30 {
        return (DropZone::Center, px, py, pw, ph, "Open in Pane");
    }
    if (min_edge - dl).abs() < 1e-6 {
        (DropZone::Left, px, py, pw * 0.5, ph, "Split Left")
    } else if (min_edge - dr).abs() < 1e-6 {
        (
            DropZone::Right,
            px + pw * 0.5,
            py,
            pw * 0.5,
            ph,
            "Split Right",
        )
    } else if (min_edge - dt).abs() < 1e-6 {
        (DropZone::Top, px, py, pw, ph * 0.5, "Split Up")
    } else {
        (
            DropZone::Bottom,
            px,
            py + ph * 0.5,
            pw,
            ph * 0.5,
            "Split Down",
        )
    }
}

fn hit_pane(
    app: &AppWindow,
    state: &AppState,
    abs_x: f32,
    abs_y: f32,
) -> Option<(WindowId, DropZone, f32, f32, f32, f32, &'static str)> {
    let ed_x = app.get_editor_abs_x();
    let ed_y = app.get_editor_abs_y();
    let ed_w = app.get_editor_view_width();
    let ed_h = app.get_editor_view_height();
    let local_x = abs_x - ed_x;
    let local_y = abs_y - ed_y;
    if local_x < 0.0 || local_y < 0.0 || local_x > ed_w || local_y > ed_h {
        return None;
    }
    let (row_w, row_h) = pane::logical_cell(state.cell_w, state.cell_h, state.atlas_ppx);
    let panes = kernel::render::frame::frame_panes(&state.editor);
    for (p, area) in panes {
        let px = area.x as f32 * row_w;
        let py = area.y as f32 * row_h;
        let pw = (area.width as f32 * row_w).max(1.0);
        let ph = (area.height as f32 * row_h).max(1.0);
        if local_x >= px && local_x <= px + pw && local_y >= py && local_y <= py + ph {
            let (zone, dx, dy, dw, dh, label) = compute_drop_zone(local_x, local_y, px, py, pw, ph);
            return Some((p.id, zone, dx, dy, dw, dh, label));
        }
    }
    let focused = state.editor.view_tree.focused_window()?;
    let (zone, dx, dy, dw, dh, label) = compute_drop_zone(local_x, local_y, 0.0, 0.0, ed_w, ed_h);
    Some((focused, zone, dx, dy, dw, dh, label))
}

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_tab_drag_moved(move |index, abs_x, abs_y| {
            let Some(app) = weak.upgrade() else {
                return;
            };
            let s = state.borrow();
            let tab_list = tabs::collect_tabs(&s.editor);
            if (index.max(0) as usize) >= tab_list.len() {
                app.set_split_drop_visible(false);
                return;
            }
            if let Some((_, _, dx, dy, dw, dh, label)) = hit_pane(&app, &s, abs_x, abs_y) {
                app.set_split_drop_x(dx);
                app.set_split_drop_y(dy);
                app.set_split_drop_width(dw);
                app.set_split_drop_height(dh);
                app.set_split_drop_label(label.into());
                app.set_split_drop_visible(true);
            } else {
                app.set_split_drop_visible(false);
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_tab_drag_ended(move |index, abs_x, abs_y| {
            let Some(app) = weak.upgrade() else {
                return;
            };
            app.set_split_drop_visible(false);
            let mut s = state.borrow_mut();
            let tab_list = tabs::collect_tabs(&s.editor);
            let Some(tab) = tab_list.get(index.max(0) as usize) else {
                return;
            };
            let dragged_win = tab.window_id;
            let Some(buf_id) = s.editor.view_tree.buffer(dragged_win) else {
                return;
            };
            let Some((target_id, zone, _, _, _, _, _)) = hit_pane(&app, &s, abs_x, abs_y) else {
                return;
            };
            s.editor.db.active_tab = None;

            match zone {
                DropZone::Center => {
                    s.editor.view_tree.set_buffer(target_id, buf_id);
                    s.editor.view_tree.focus(target_id);
                }
                DropZone::Left | DropZone::Right | DropZone::Top | DropZone::Bottom => {
                    let (dir, before) = match zone {
                        DropZone::Left => (SplitDirection::Horizontal, true),
                        DropZone::Right => (SplitDirection::Horizontal, false),
                        DropZone::Top => (SplitDirection::Vertical, true),
                        DropZone::Bottom => (SplitDirection::Vertical, false),
                        DropZone::Center => unreachable!(),
                    };
                    if let Some(new_id) = s.editor.view_tree.split_pane(target_id, dir, before) {
                        s.editor.view_tree.set_buffer(new_id, buf_id);
                        s.editor.fork_view_for_window(new_id, buf_id);
                        s.editor.view_tree.focus(new_id);
                        let was_hidden_tab = s
                            .editor
                            .view_tree
                            .pane(dragged_win)
                            .is_some_and(|p| p.layout == LayoutConstraint::Tab);
                        if was_hidden_tab && dragged_win != target_id && dragged_win != new_id {
                            s.editor.view_tree.close(dragged_win);
                            s.editor.view_tree.focus(new_id);
                        }
                    }
                }
            }
            s.editor.invalidation.mark(
                kernel::render::damage::DirtyMask::SURFACE
                    | kernel::render::damage::DirtyMask::CHROME_TABS
                    | kernel::render::damage::DirtyMask::MINIMAP,
            );
            s.editor.frame_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_split_divider_dragged(move |split_id, ratio| {
            let mut s = state.borrow_mut();
            if split_id > 0 && s.editor.view_tree.set_split_ratio(split_id as u64, ratio) {
                s.editor
                    .invalidation
                    .mark(kernel::render::damage::DirtyMask::ALL);
                s.editor.frame_dirty = true;
                refresh(&weak, &mut s);
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_tree_file_drag_moved(move |path, abs_x, abs_y| {
            let Some(app) = weak.upgrade() else {
                return;
            };
            let s = state.borrow();
            if s.dirs.contains(path.as_str()) {
                app.set_split_drop_visible(false);
                return;
            }
            if let Some((_, _, dx, dy, dw, dh, label)) = hit_pane(&app, &s, abs_x, abs_y) {
                app.set_split_drop_x(dx);
                app.set_split_drop_y(dy);
                app.set_split_drop_width(dw);
                app.set_split_drop_height(dh);
                app.set_split_drop_label(label.into());
                app.set_split_drop_visible(true);
            } else {
                app.set_split_drop_visible(false);
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_tree_file_drag_ended(move |path, abs_x, abs_y| {
            let Some(app) = weak.upgrade() else {
                return;
            };
            app.set_split_drop_visible(false);
            let mut s = state.borrow_mut();
            if s.dirs.contains(path.as_str()) {
                return;
            }
            let Some((target_id, zone, _, _, _, _, _)) = hit_pane(&app, &s, abs_x, abs_y) else {
                return;
            };
            let Some(buf_id) = open_or_find_buffer(&mut s.editor, path.as_str()) else {
                return;
            };
            s.editor.db.active_tab = None;
            match zone {
                DropZone::Center => {
                    s.editor.view_tree.set_buffer(target_id, buf_id);
                    s.editor.view_tree.focus(target_id);
                }
                DropZone::Left | DropZone::Right | DropZone::Top | DropZone::Bottom => {
                    let (dir, before) = match zone {
                        DropZone::Left => (SplitDirection::Horizontal, true),
                        DropZone::Right => (SplitDirection::Horizontal, false),
                        DropZone::Top => (SplitDirection::Vertical, true),
                        DropZone::Bottom => (SplitDirection::Vertical, false),
                        DropZone::Center => unreachable!(),
                    };
                    if let Some(new_id) = s.editor.view_tree.split_pane(target_id, dir, before) {
                        s.editor.view_tree.set_buffer(new_id, buf_id);
                        s.editor.fork_view_for_window(new_id, buf_id);
                        s.editor.view_tree.focus(new_id);
                    }
                }
            }
            s.editor.invalidation.mark(
                kernel::render::damage::DirtyMask::SURFACE
                    | kernel::render::damage::DirtyMask::CHROME_TABS
                    | kernel::render::damage::DirtyMask::MINIMAP,
            );
            s.editor.frame_dirty = true;
            refresh(&weak, &mut s);
        });
    }
}

fn open_or_find_buffer(ed: &mut kernel::state::Editor, raw_path: &str) -> Option<usize> {
    let resolved =
        kernel::project::resolve_path(ed.project_manager.project.root.as_deref(), raw_path);
    for (k, arc) in ed.buffers.iter() {
        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        if buf.path.as_deref() == Some(resolved.as_str()) {
            return Some(k);
        }
    }
    let content = ed.fs.read(&resolved).ok()?;
    let name = std::path::Path::new(&resolved)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| resolved.clone());
    let key = ed.create_buffer_from_str(&name, &content);
    if let Some(arc) = ed.buffers.get(key) {
        arc.lock().unwrap_or_else(|e| e.into_inner()).path = Some(resolved.clone());
    }
    ed.events.emit_typed(
        kernel::event::keys::events::BUFFER_CREATED,
        kernel::event::payload::BufferCreatedPayload {
            buffer_id: key.to_string(),
            name,
            path: resolved,
        },
    );
    ed.events.emit_typed(
        kernel::event::keys::events::BUFFER_FOCUSED,
        kernel::event::payload::BufferFocusedPayload {
            buffer_id: key.to_string(),
        },
    );
    Some(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_zones_classify_edges_and_center() {
        assert_eq!(
            compute_drop_zone(10.0, 50.0, 0.0, 0.0, 100.0, 100.0).0,
            DropZone::Left
        );
        assert_eq!(
            compute_drop_zone(90.0, 50.0, 0.0, 0.0, 100.0, 100.0).0,
            DropZone::Right
        );
        assert_eq!(
            compute_drop_zone(50.0, 10.0, 0.0, 0.0, 100.0, 100.0).0,
            DropZone::Top
        );
        assert_eq!(
            compute_drop_zone(50.0, 90.0, 0.0, 0.0, 100.0, 100.0).0,
            DropZone::Bottom
        );
        assert_eq!(
            compute_drop_zone(50.0, 50.0, 0.0, 0.0, 100.0, 100.0).0,
            DropZone::Center
        );
    }
}
