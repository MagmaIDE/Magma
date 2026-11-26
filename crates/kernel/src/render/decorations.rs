//! Buffer decoration render pass.
//!
//! Called from `render_frame` after all text and highlights have been drawn.

use crate::render::editor_view::VisibleRow;
use crate::render::host::RenderHost;
use crate::render::row_layout::RowLayout;
use crate::render::surface::{Style, Surface};
use crate::state::Editor;
use crate::text_engine::Decoration;

/// Collect sorted `(col, cell_width)` pairs for every `InlineText` decoration
/// on `line` across all layers of `buf_id`.
fn inline_spans_on_line(host: &dyn RenderHost, buf_id: usize, line: usize) -> Vec<(usize, usize)> {
    let Some(view) = host.view_of_buffer(buf_id) else {
        return Vec::new();
    };
    let mut spans: Vec<(usize, usize)> = view
        .decoration_layers
        .values()
        .flat_map(|v| v.iter())
        .filter_map(|d| match d {
            Decoration::InlineText { line: l, col, text, .. } if *l == line => {
                let w = text.chars().count();
                (w > 0).then_some((*col, w))
            }
            _ => None,
        })
        .collect();
    spans.sort_by_key(|(col, _)| *col);
    spans
}

/// Total screen-column shift introduced by `InlineText` decorations at or
/// before `buffer_col` on `line`.  Used to place the caret after inline hints.
pub fn inline_shift_at(host: &dyn RenderHost, buf_id: usize, line: usize, buffer_col: usize) -> usize {
    inline_spans_on_line(host, buf_id, line)
        .into_iter()
        .filter(|(col, _)| *col <= buffer_col)
        .map(|(_, w)| w)
        .sum()
}

/// Map a rendered screen column (relative to line start, including inline
/// hints) back to the underlying buffer display column.  Clicks landing inside
/// a hint snap to the hint's anchor column.
pub fn screen_col_to_buffer_col(
    host: &dyn RenderHost,
    buf_id: usize,
    line: usize,
    screen_col: usize,
) -> usize {
    let mut shift = 0usize;
    for (col, width) in inline_spans_on_line(host, buf_id, line) {
        let start = col + shift;
        if screen_col < start {
            break;
        }
        if screen_col < start + width {
            return col;
        }
        shift += width;
    }
    screen_col.saturating_sub(shift)
}

/// Compute the width of the widest `LinePrefix` decoration across all layers
/// for the given buffer view.  Returns 0 when no prefix decorations exist.
pub fn prefix_margin_width(editor: &dyn RenderHost, buf_id: usize) -> usize {
    let view = match editor.view_of_buffer(buf_id) {
        Some(v) => v,
        None => return 0,
    };
    view.decoration_layers
        .values()
        .flat_map(|v| v.iter())
        .filter_map(|d| match d {
            Decoration::LinePrefix { text, .. } => Some(text.chars().count()),
            _ => None,
        })
        .max()
        .unwrap_or(0)
}

/// Display row holding buffer `line`, or `None` when the line is scrolled
/// out or collapsed inside a fold (only a fold's first line keeps its
/// decorations).  Rows are viewport-bounded, so the scan is bounded by the
/// viewport height, never the document.
fn locate_row(rows: &[VisibleRow], line: usize) -> Option<usize> {
    rows.iter().position(|r| r.line == line)
}

/// Render all decoration layers for the focused buffer.
#[allow(clippy::too_many_arguments)]
pub fn render_decorations(
    editor: &Editor,
    buf_id: usize,
    surface: &mut Surface,
    rows: &[VisibleRow],
    row_layouts: &[std::sync::Arc<RowLayout>],
    prefix_margin: usize,
    gutter_width: usize,
    content_x: u16,
    row_offset: u16,
    scroll_left: usize,
) {
    let view = match editor.view_of_buffer(buf_id) {
        Some(v) => v,
        None => return,
    };
    if view.decoration_layers.is_empty() {
        return;
    }

    // The prefix margin occupies surface columns [area.x, area.x +
    // prefix_cols), i.e. everything left of the gutter providers.
    let prefix_x = content_x.saturating_sub(gutter_width as u16);

    // Collect sorted layer names for deterministic render order.
    let mut layer_names: Vec<&str> = view.decoration_layers.keys().map(|s| s.as_str()).collect();
    layer_names.sort_unstable();

    // Inline-text decorations are collected first so they can be rendered in
    // column order with cumulative shifting: an inlay hint is *inserted* into
    // the line, pushing the following text right instead of painting over it.
    let mut inline_items: Vec<(usize, usize, String, String)> = Vec::new();

    for layer_name in &layer_names {
        let layer = match view.decoration_layers.get(*layer_name) {
            Some(v) => v,
            None => continue,
        };
        for decor in layer {
            match decor {
                Decoration::LinePrefix { line, text, face } => {
                    let Some(row_idx) = locate_row(rows, *line) else {
                        continue;
                    };
                    let surf_row = row_offset + row_idx as u16;
                    let style = editor.resolve_face_style(face);
                    let max_len = prefix_margin.min(text.chars().count());
                    let drawn: String = text.chars().take(max_len).collect();
                    surface.set_text(prefix_x, surf_row, &drawn, style);
                }
                Decoration::InlineText {
                    line,
                    col,
                    text,
                    face,
                } => {
                    inline_items.push((*line, *col, text.clone(), face.clone()));
                }
                Decoration::EndOfLine { line, text, face } => {
                    let Some(row_idx) = locate_row(rows, *line) else {
                        continue;
                    };
                    let surf_row = row_offset + row_idx as u16;
                    // End column in display cells from the row layout — a
                    // char count misplaces the annotation under tabs and
                    // wide glyphs.
                    let end_col = row_layouts
                        .get(row_idx)
                        .map(|l| l.cells())
                        .unwrap_or_default();
                    if end_col < scroll_left {
                        continue;
                    }
                    let sx = content_x + (end_col - scroll_left + 1) as u16;
                    if sx >= surface.width {
                        continue;
                    }
                    let cell_bg = surface.cell(sx, surf_row).map(|c| c.style.bg);
                    let style = editor.resolve_face_style(face).map(|s| {
                        crate::render::surface::Style {
                            bg: cell_bg.unwrap_or(s.bg),
                            ..s
                        }
                    });
                    let max_cols = (surface.width - sx) as usize;
                    let drawn: String = text.chars().take(max_cols).collect();
                    surface.set_text(sx, surf_row, &drawn, style);
                }
            }
        }
    }

    inline_items.sort_by_key(|(line, col, _, _)| (*line, *col));

    // Cumulative horizontal shift per rendered row, so multiple hints on one
    // line each push the text that follows them.
    let mut row_shift: std::collections::HashMap<u16, usize> =
        std::collections::HashMap::new();

    for (line, col, text, face) in inline_items {
        let Some(row_idx) = locate_row(rows, line) else {
            continue;
        };
        if col < scroll_left {
            continue;
        }
        let surf_row = row_offset + row_idx as u16;
        let base_sx = content_x + (col - scroll_left) as u16;
        let shift = *row_shift.get(&surf_row).unwrap_or(&0);
        let sx = base_sx.saturating_add(shift as u16);
        if sx >= surface.width {
            continue;
        }
        let mut style = editor.resolve_face_style(&face);
        // Preserve continuous selection background when a visual selection
        // spans across an inline hint.
        let sel_bg = editor.theme_color("selection-bg");
        let left_sel = sx > content_x
            && surface
                .cell(sx - 1, surf_row)
                .is_some_and(|c| c.style.bg == sel_bg);
        let at_sel = surface
            .cell(sx, surf_row)
            .is_some_and(|c| c.style.bg == sel_bg);
        if left_sel && at_sel {
            let mut s = style.unwrap_or_default();
            s.bg = sel_bg;
            style = Some(s);
        }
        let max_cols = (surface.width - sx) as usize;
        let drawn: String = text.chars().take(max_cols).collect();
        let hint_width = drawn.chars().count();
        if hint_width > 0 {
            let right = surface.width as usize;
            // Shift the existing row content right by hint_width to make room.
            for x in (sx as usize..right).rev() {
                if x + hint_width < right
                    && let Some(cell) = surface.cell(x as u16, surf_row).cloned()
                {
                    surface.set_cell(
                        (x + hint_width) as u16,
                        surf_row,
                        cell.ch,
                        Some(cell.style),
                    );
                }
            }
        }
        surface.set_text(sx, surf_row, &drawn, style);
        row_shift.insert(surf_row, shift + hint_width);
    }
}

/// Render overlays drawn above buffer content in z_order.
pub fn render_overlays(
    host: &dyn RenderHost,
    overlays: &[crate::state::Overlay],
    overlay_bg: (u8, u8, u8),
    overlay_fg: (u8, u8, u8),
    surface: &mut Surface,
) {
    if overlays.is_empty() {
        return;
    }

    let mut sorted: Vec<&crate::state::Overlay> = overlays.iter().collect();
    sorted.sort_by_key(|o| o.z_order);

    for ov in sorted {
        let bg_style = Style {
            fg: overlay_fg,
            bg: overlay_bg,
            ..Default::default()
        };
        for dy in 0..ov.height {
            let sy = ov.y + dy;
            if sy >= surface.height {
                break;
            }
            for dx in 0..ov.width {
                let sx = ov.x + dx;
                if sx >= surface.width {
                    break;
                }
                surface.set_cell(sx, sy, ' ', Some(bg_style));
            }
        }

        if let Some(buf_id) = ov.buffer_id
            && let Some(arc) = host.buffer(buf_id)
        {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            // Only the rows the overlay can show are extracted.
            let max_rows = ov.height as usize;
            let max_cols = ov.width as usize;
            for (row, line) in (0..max_rows).filter_map(|r| buf.line(r)).enumerate() {
                let sy = ov.y + row as u16;
                if sy >= surface.height {
                    break;
                }
                for (col, ch) in line.chars().enumerate().take(max_cols) {
                    let sx = ov.x + col as u16;
                    if sx >= surface.width {
                        break;
                    }
                    surface.set_cell(sx, sy, ch, Some(bg_style));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::DiskFileSystem;

    #[test]
    fn inline_shift_and_screen_col_round_trip() {
        let mut ed = Editor::new(Box::new(DiskFileSystem::new()));
        let buf_id = ed.create_buffer_from_str("a.rs", "let x = foo(1, 2);\n");
        let view = ed.view_of_buffer_mut(buf_id).unwrap();
        // ": i32" (len 5) at col 5, "a: " (len 3) at col 12.
        view.decor_set_inline("lsp-inlay", 0, 5, ": i32".into(), "comment".into());
        view.decor_set_inline("lsp-inlay", 0, 12, "a: ".into(), "comment".into());

        // Before first hint
        assert_eq!(inline_shift_at(&ed, buf_id, 0, 4), 0);
        assert_eq!(screen_col_to_buffer_col(&ed, buf_id, 0, 4), 4);
        // At/after first hint, before second
        assert_eq!(inline_shift_at(&ed, buf_id, 0, 5), 5);
        assert_eq!(screen_col_to_buffer_col(&ed, buf_id, 0, 10), 5);
        // Clicking inside the first hint snaps to col 5
        assert_eq!(screen_col_to_buffer_col(&ed, buf_id, 0, 7), 5);
        // After second hint (rendered col = 12 + 5 + 3 = 20)
        assert_eq!(inline_shift_at(&ed, buf_id, 0, 12), 8);
        assert_eq!(screen_col_to_buffer_col(&ed, buf_id, 0, 20), 12);
        // Clicking inside second hint (rendered cols 17..20) snaps to col 12
        assert_eq!(screen_col_to_buffer_col(&ed, buf_id, 0, 18), 12);
    }
}
