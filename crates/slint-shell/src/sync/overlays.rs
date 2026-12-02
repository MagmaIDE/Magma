//! Overlay sync for the refresh pass: hover card, completion, quickfix,
//! minimap, breadcrumb option, dialog chrome, and the IME cursor anchor.

use crate::{AppState, AppWindow, pane};

/// Logical (x, y) of the focused pane's caret in editor-view coordinates.
/// The header row and gutter offset the origin, and horizontal scroll pans
/// the column — the same math the kernel render pass uses to stamp the caret.
/// `row_w`/`row_h` are the device-true logical cell units from
/// [`pane::logical_cell`]: the blitted image lays rows out at
/// `round(cell × ppx) / ppx`, so anchoring on the raw integer grid drifts a
/// fraction of a pixel per row until the caret visibly leaves its line.
fn cursor_anchor(ed: &kernel::state::Editor, row_w: f32, row_h: f32) -> (f32, f32, bool) {
    let Some(pane) = ed
        .view_tree
        .focused_window()
        .and_then(|wid| ed.view_tree.window(wid))
    else {
        return (0.0, 0.0, false);
    };
    let buf_id = pane.buffer_id.unwrap_or(0);
    let visible_rows = (pane.height as usize).max(1);
    let st = kernel::render::frame::pane_scroll_state(ed, pane, buf_id, visible_rows);
    let header_rows = usize::from(ed.buffers.get(buf_id).is_some_and(|a| {
        a.lock()
            .unwrap_or_else(|e| e.into_inner())
            .header_line
            .is_some()
    }));
    let total_lines = ed
        .buffers
        .get(buf_id)
        .map(|a| a.lock().unwrap_or_else(|e| e.into_inner()).line_count())
        .unwrap_or(1);
    let gutter = kernel::render::frame::gutter_cols(ed, buf_id, total_lines);
    let scroll_left = kernel::render::frame::pane_scroll_left(pane, buf_id);
    let inline_shift =
        kernel::render::decorations::inline_shift_at(ed, buf_id, st.cursor_line, st.cursor_col);
    let screen_col = st.cursor_col + inline_shift;
    let x = (pane.x as usize + gutter + screen_col.saturating_sub(scroll_left)) as f32 * row_w;
    let y = (pane.y as f32 + header_rows as f32 + st.cursor_vis_row as f32) * row_h;
    let visible = visible_rows.saturating_sub(header_rows);
    (
        x,
        y,
        super::scrollbar::caret_in_view(st.cursor_line, st.scroll_top, visible),
    )
}

fn hash_values(values: &[u64]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for v in values {
        h ^= *v;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

pub(super) fn sync(app: &AppWindow, state: &mut AppState) {
    super::hover::sync(app, state);
    let ed = &mut state.editor;
    // ── Completion popup sync ───────────────────────────────────────────────
    {
        let show = ed.completion.visible && !ed.completion.items.is_empty();
        app.set_completion_visible(show);
        if show {
            let (row_w, row_h) = pane::logical_cell(state.cell_w, state.cell_h, state.atlas_ppx);
            let (cx, cy, _) = cursor_anchor(ed, row_w, row_h);
            app.set_completion_x(cx);
            app.set_completion_y(cy + row_h);
            // The overlay shows a scrolling window of the item list so
            // keyboard navigation stays visible past the first page.  Each
            // row carries its kind and signature; the info pane shows the
            // selected entry's signature plus documentation.
            let (start, window) =
                kernel::completion::popup_window(&ed.completion.items, ed.completion.idx);
            let entries: Vec<crate::CompletionEntry> = window
                .iter()
                .map(|i| crate::CompletionEntry {
                    label: i.label.as_str().into(),
                    kind: i.kind.as_str().into(),
                    detail: i.detail.as_str().into(),
                })
                .collect();
            state
                .m_completion_entries
                .set(entries, |m| app.set_completion_entries(m));
            app.set_completion_selected((ed.completion.idx - start) as i32);
            let selected = ed.completion.items.get(ed.completion.idx);
            let signature = selected.map(|i| i.detail.clone()).unwrap_or_default();
            // Docs arrive as Markdown; the pane shows clean paragraphs.
            let docs = selected
                .map(|i| {
                    kernel::state::hover_markdown::parse_hover_markdown(&i.docs)
                        .into_iter()
                        .filter(|l| l.kind != "rule")
                        .map(|l| match l.kind.as_str() {
                            "gap" => String::new(),
                            "bullet" => format!("•  {}", l.text),
                            _ => l.text,
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default();
            app.set_completion_info(signature.as_str().into());
            app.set_completion_docs(docs.as_str().into());
            app.set_completion_total(ed.completion.items.len() as i32);
        }
    }

    // ── Quickfix menu sync ──────────────────────────────────────────────────
    {
        let show = ed
            .chrome.quickfix_menu
            .as_ref()
            .map(|m| !m.items.is_empty())
            .unwrap_or(false);
        app.set_quickfix_visible(show);
        if show {
            let menu = ed.chrome.quickfix_menu.as_ref().unwrap();
            let items: Vec<slint::SharedString> = menu
                .items
                .iter()
                .take(12)
                .map(|a| a.title.as_str().into())
                .collect();
            state
                .m_quickfix_items
                .set(items, |m| app.set_quickfix_items(m));
            app.set_quickfix_selected(menu.idx as i32);
            let (row_w, row_h) = pane::logical_cell(state.cell_w, state.cell_h, state.atlas_ppx);
            let (qx, qy, _) = cursor_anchor(ed, row_w, row_h);
            app.set_quickfix_x(qx);
            app.set_quickfix_y(qy + row_h);
        }
    }

    // ── Minimap + breadcrumb sync ──────────────────────────────────────────
    let breadcrumb_enabled =
        ed.options.get("breadcrumb-enabled").map(|v| v.as_str()) != Some("false");
    app.set_breadcrumb_enabled(breadcrumb_enabled);
    let has_buffer =
        crate::projection::focused_key(ed).is_some_and(|k| ed.buffers.get(k).is_some());
    {
        let enabled = ed.options.get("minimap-enabled").map(|v| v.as_str()) == Some("true");
        app.set_minimap_visible(enabled && has_buffer);
        if enabled
            && let Some(pane) = ed
                .view_tree
                .focused_window()
                .and_then(|wid| ed.view_tree.window(wid))
            && let Some(buf_id) = pane.buffer_id
        {
            let visible_rows = pane.height as usize;
            let scroll_top =
                kernel::render::frame::pane_scroll_top(ed, pane, buf_id, visible_rows.max(1));
            let revision = ed
                .buffers
                .get(buf_id)
                .map(|a| a.lock().unwrap_or_else(|e| e.into_inner()).revision())
                .unwrap_or(0);
            // The Image element is logical; blit at device resolution so the
            // map is not resampled on high-DPI displays.
            let ppx = state.atlas_ppx.max(1.0);
            let width = (pane::MINIMAP_W as f32 * ppx).round() as u32;
            let height = ((pane.height as u32 * state.cell_h) as f32 * ppx).round() as u32;
            let sig = hash_values(&[
                buf_id as u64,
                revision,
                scroll_top as u64,
                visible_rows as u64,
                width as u64,
                height as u64,
            ]);
            if sig != state.minimap_sig {
                let img = pane::blit_minimap(ed, buf_id, width, height, scroll_top, visible_rows);
                app.set_minimap(img);
                state.minimap_sig = sig;
            }
        }
    }
    // ── Cursor position for IME overlay + thin caret overlay ──────────────
    {
        let focused = ed.view_tree.focused_window().is_some();
        let (row_w, row_h) = pane::logical_cell(state.cell_w, state.cell_h, state.atlas_ppx);
        let (cx, cy, in_view) = cursor_anchor(ed, row_w, row_h);
        app.set_cursor_x(cx);
        app.set_cursor_y(cy);
        app.set_cursor_height(row_h.max(1.0));
        app.set_caret_visible(has_buffer && focused && in_view && state.caret_blink_on);
        let (cr, cg, cb) = ed.theme_color("cursor");
        app.set_caret_color(slint::Color::from_rgb_u8(cr, cg, cb));

        // ── Split pane dividers & focus chrome ───────────────────────────
        let panes = kernel::render::frame::frame_panes(ed);
        let focused_win = ed.view_tree.focused_window();
        if panes.len() > 1 {
            let max_right = panes.iter().map(|(_, a)| a.x + a.width).max().unwrap_or(0);
            let max_bottom = panes.iter().map(|(_, a)| a.y + a.height).max().unwrap_or(0);
            let view_w = app.get_editor_view_width();
            let view_h = app.get_editor_view_height();
            let overlays: Vec<crate::SplitPaneOverlay> = panes
                .iter()
                .map(|(p, area)| {
                    let (title, total) = p
                        .buffer_id
                        .and_then(|bid| ed.buffers.get(bid))
                        .map(|a| {
                            let buf = a.lock().unwrap_or_else(|e| e.into_inner());
                            (buf.name.clone(), buf.line_count())
                        })
                        .unwrap_or_else(|| (String::new(), 1));
                    let visible = (p.height as usize).max(1);
                    let top = p
                        .buffer_id
                        .map(|bid| kernel::render::frame::pane_scroll_top(ed, p, bid, visible))
                        .unwrap_or(0);
                    let (sb_size, sb_pos) = super::scrollbar::thumb(total, visible, top);
                    let px = area.x as f32 * row_w;
                    let py = area.y as f32 * row_h;
                    let pw = if area.x + area.width >= max_right && view_w > px {
                        view_w - px
                    } else {
                        area.width as f32 * row_w
                    };
                    let ph = if area.y + area.height >= max_bottom && view_h > py {
                        view_h - py
                    } else {
                        area.height as f32 * row_h
                    };
                    crate::SplitPaneOverlay {
                        pane_id: p.id.0 as i32,
                        x: px,
                        y: py,
                        width: pw,
                        height: ph,
                        focused: focused_win == Some(p.id),
                        title: title.into(),
                        has_left_divider: area.x > 0,
                        has_top_divider: area.y > 0,
                        scrollbar_visible: p.buffer_id.is_some() && total > visible,
                        scrollbar_size: sb_size,
                        scrollbar_pos: sb_pos,
                    }
                })
                .collect();
            if let Some(foc) = overlays.iter().find(|o| o.focused) {
                app.set_focused_pane_x(foc.x);
                app.set_focused_pane_width(foc.width);
            } else {
                app.set_focused_pane_x(0.0);
                app.set_focused_pane_width(0.0);
            }
            app.set_split_panes(slint::ModelRc::new(slint::VecModel::from(overlays)));
            let dividers: Vec<crate::SplitDividerOverlay> = ed
                .view_tree
                .split_dividers()
                .into_iter()
                .map(|d| {
                    let horizontal =
                        d.direction == kernel::render::view_tree::SplitDirection::Horizontal;
                    crate::SplitDividerOverlay {
                        split_id: d.split_id as i32,
                        horizontal,
                        x: d.x as f32 * row_w,
                        y: d.y as f32 * row_h,
                        length: if horizontal {
                            d.length as f32 * row_h
                        } else {
                            d.length as f32 * row_w
                        },
                        container_start: if horizontal {
                            d.container_start as f32 * row_w
                        } else {
                            d.container_start as f32 * row_h
                        },
                        container_size: if horizontal {
                            (d.container_size as f32 * row_w).max(1.0)
                        } else {
                            (d.container_size as f32 * row_h).max(1.0)
                        },
                    }
                })
                .collect();
            app.set_split_dividers(slint::ModelRc::new(slint::VecModel::from(dividers)));
        } else {
            app.set_split_panes(slint::ModelRc::new(slint::VecModel::from(Vec::<
                crate::SplitPaneOverlay,
            >::new(
            ))));
            app.set_split_dividers(slint::ModelRc::new(slint::VecModel::from(Vec::<
                crate::SplitDividerOverlay,
            >::new(
            ))));
            app.set_focused_pane_x(0.0);
            app.set_focused_pane_width(0.0);
        }
    }
    super::scrollbar::sync(app, state);
}
