//! Viewport extras: soft word-wrap row splitting, sticky scroll headers, and
//! the right-edge minimap overview strip.

use std::collections::HashMap;

use crate::render::editor_view::{VisibleRow, build_visible_rows};
use crate::render::row_layout::RowLayout;
use crate::render::surface::{Style, Surface};
use crate::render::view::Rect;
use crate::state::Editor;

pub const MINIMAP_WIDTH: u16 = 10;
pub const MAX_STICKY_HEADERS: usize = 3;

/// Build visible rows with soft word-wrap applied at `max_cols`.
pub fn build_wrapped_visible_rows(
    buf: &crate::text_engine::Buffer,
    folds: &[(usize, usize)],
    scroll_top: usize,
    visible_lines: usize,
    total_lines: usize,
    max_cols: usize,
    tab_width: usize,
    glyph_widths: &HashMap<char, u8>,
) -> Vec<VisibleRow> {
    let raw = build_visible_rows(buf, folds, scroll_top, visible_lines, total_lines);
    let mut out = Vec::with_capacity(visible_lines);
    for row in raw {
        if out.len() >= visible_lines {
            break;
        }
        let trimmed = row.text.trim_end_matches(['\n', '\r']);
        let layout = RowLayout::build(trimmed, 0, tab_width, glyph_widths);
        if layout.cells() <= max_cols.max(1) {
            out.push(row);
            continue;
        }
        let segs = crate::render::row_layout::wrap::wrap_segments(&layout, max_cols);
        for (idx, seg) in segs.into_iter().enumerate() {
            if out.len() >= visible_lines {
                break;
            }
            let s = seg.start_byte.min(trimmed.len());
            let e = seg.end_byte.min(trimmed.len());
            out.push(VisibleRow {
                start: row.start + s,
                end: row.start + e,
                text: trimmed[s..e].to_string(),
                fold: idx == 0 && row.fold,
                line: row.line,
            });
        }
    }
    out
}

/// Compute up to `max_headers` enclosing scope header lines above `scroll_top`.
/// Uses LSP document symbols when available, falling back to indentation-based
/// enclosing headers otherwise.
pub fn sticky_header_lines(
    buf: &crate::text_engine::Buffer,
    symbols: Option<&[semantic::lsp::DocumentSymbolItem]>,
    scroll_top: usize,
    max_headers: usize,
) -> Vec<(usize, String)> {
    if scroll_top == 0 || max_headers == 0 {
        return Vec::new();
    }
    if let Some(items) = symbols
        && !items.is_empty()
    {
        let mut enclosing: Vec<(usize, usize)> = items
            .iter()
            .filter_map(|s| {
                let end = s.end_line.unwrap_or(s.line);
                (s.line < scroll_top && end >= scroll_top).then_some((s.line, end))
            })
            .collect();
        enclosing.sort_by_key(|(start, _)| *start);
        enclosing.dedup_by_key(|(start, _)| *start);
        if !enclosing.is_empty() {
            let start_idx = enclosing.len().saturating_sub(max_headers);
            return enclosing[start_idx..]
                .iter()
                .filter_map(|(line, _)| line_text(buf, *line).map(|t| (*line, t)))
                .collect();
        }
    }

    // Indentation fallback: walk upward from scroll_top collecting strictly
    // decreasing indent headers that look like scope openers.
    let mut headers = Vec::new();
    let mut target_indent = line_indent(buf, scroll_top);
    let mut line = scroll_top;
    while line > 0 && headers.len() < max_headers {
        line -= 1;
        let Some(text) = line_text(buf, line) else {
            continue;
        };
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('#') {
            continue;
        }
        let indent = text.len() - text.trim_start().len();
        if indent < target_indent && looks_like_scope_header(trimmed) {
            headers.push((line, text));
            target_indent = indent;
            if indent == 0 {
                break;
            }
        }
    }
    headers.reverse();
    headers
}

fn looks_like_scope_header(trimmed: &str) -> bool {
    trimmed.ends_with('{')
        || trimmed.ends_with(':')
        || trimmed.starts_with("fn ")
        || trimmed.starts_with("pub fn ")
        || trimmed.starts_with("impl ")
        || trimmed.starts_with("struct ")
        || trimmed.starts_with("pub struct ")
        || trimmed.starts_with("enum ")
        || trimmed.starts_with("class ")
        || trimmed.starts_with("def ")
        || trimmed.starts_with("function ")
}

fn line_indent(buf: &crate::text_engine::Buffer, line: usize) -> usize {
    line_text(buf, line)
        .map(|t| t.len() - t.trim_start().len())
        .unwrap_or(0)
}

fn line_text(buf: &crate::text_engine::Buffer, line: usize) -> Option<String> {
    let start = buf.line_start_offset(line)?;
    let end = buf.line_start_offset(line + 1).unwrap_or(buf.len());
    Some(buf.slice(start, end).trim_end_matches(['\n', '\r']).to_string())
}

/// Paint sticky scroll header rows at the top of the editor content area.
pub fn paint_sticky_scroll(
    editor: &Editor,
    surface: &mut Surface,
    area: Rect,
    content_x: u16,
    row_offset: u16,
    headers: &[(usize, String)],
) {
    if headers.is_empty() || area.height < 4 {
        return;
    }
    let bg = editor.theme_color("line-num-bg");
    let fg = editor.theme_color("function");
    let num_fg = editor.theme_color("line-num");
    let header_style = Style {
        fg,
        bg,
        bold: true,
        ..Default::default()
    };
    let num_style = Style {
        fg: num_fg,
        bg,
        ..Default::default()
    };
    let max_x = area.x + area.width;
    for (idx, (line_no, text)) in headers.iter().enumerate() {
        let y = row_offset + idx as u16;
        if y >= area.y + area.height {
            break;
        }
        for x in area.x..max_x {
            surface.set_cell(x, y, ' ', Some(header_style));
        }
        let num_str = format!("{:>3} ", line_no + 1);
        for (i, ch) in num_str.chars().enumerate() {
            let x = area.x + i as u16;
            if x < content_x && x < max_x {
                surface.set_cell(x, y, ch, Some(num_style));
            }
        }
        for (i, ch) in text.chars().enumerate() {
            let x = content_x + i as u16;
            if x >= max_x {
                break;
            }
            surface.set_cell(x, y, ch, Some(header_style));
        }
    }
}

/// Paint a compact right-edge minimap overview strip onto `surface`.
pub fn paint_minimap(
    editor: &Editor,
    surface: &mut Surface,
    area: Rect,
    row_offset: u16,
    visible_lines: usize,
    buf: &crate::text_engine::Buffer,
    scroll_top: usize,
    total_lines: usize,
) {
    if area.width <= MINIMAP_WIDTH + 8 || visible_lines == 0 || total_lines == 0 {
        return;
    }
    let map_x = area.x + area.width - MINIMAP_WIDTH;
    let base_bg = editor.theme_color("line-num-bg");
    let vp_bg = editor.theme_color("selection");
    let fg = editor.theme_color("comment");
    let vp_fg = editor.theme_color("default-fg");

    let stride = (total_lines as f32 / visible_lines as f32).max(1.0);
    let vp_end = (scroll_top + visible_lines).min(total_lines);

    for r in 0..visible_lines {
        let y = row_offset + r as u16;
        let sample_line = ((r as f32 * stride) as usize).min(total_lines - 1);
        let in_viewport = sample_line >= scroll_top && sample_line < vp_end;
        let style = Style {
            fg: if in_viewport { vp_fg } else { fg },
            bg: if in_viewport { vp_bg } else { base_bg },
            ..Default::default()
        };
        let text = line_text(buf, sample_line).unwrap_or_default();
        let chars: Vec<char> = text.chars().collect();
        for col in 0..MINIMAP_WIDTH as usize {
            let chunk_start = col * 8;
            let ch = if chunk_start < chars.len() {
                let slice_end = (chunk_start + 8).min(chars.len());
                let non_ws = chars[chunk_start..slice_end]
                    .iter()
                    .filter(|c| !c.is_whitespace())
                    .count();
                match non_ws {
                    0 => ' ',
                    1..=2 => '·',
                    3..=5 => '⣤',
                    _ => '⣿',
                }
            } else {
                ' '
            };
            surface.set_cell(map_x + col as u16, y, ch, Some(style));
        }
    }
}
