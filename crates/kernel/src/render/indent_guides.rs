//! Zed-style indentation guides: continuous 1px hairlines across blocks and
//! blank lines, with active-scope highlighting for the block containing the
//! cursor.

use crate::render::editor_view::VisibleRow;
use crate::render::shapes;
use crate::render::surface::{Style, Surface};
use crate::state::Editor;
use crate::text_engine::Buffer;

const MAX_SCAN_LINES: usize = 256;

/// Resolve the glyph painted at each indent-guide column.
///
/// A non-empty, non-whitespace `indent-guide-char` option overrides
/// `indent-guide-style`; otherwise named styles map to preset glyphs,
/// defaulting to Zed-style continuous 1px hairlines (`⎸`).
pub fn resolve_indent_guide_char(editor: &Editor) -> char {
    if let Some(custom) = editor
        .options
        .get("indent-guide-char")
        .and_then(|s| s.chars().find(|c| !c.is_control() && !c.is_whitespace()))
    {
        return custom;
    }
    match editor
        .options
        .get("indent-guide-style")
        .map(String::as_str)
    {
        Some("dashed") => shapes::INDENT_GUIDE_DASHED,
        Some("dot") => '·',
        Some("circle") => '•',
        Some("line") | None | Some(_) => shapes::INDENT_GUIDE_LINE,
    }
}

#[derive(Clone, Copy)]
struct LineIndent {
    cols: usize,
    closes_block: bool,
}

fn measure_line_indent(buf: &Buffer, line: usize, tab_width: usize) -> Option<LineIndent> {
    let text = buf.line(line)?;
    let mut cols = 0usize;
    for ch in text.chars() {
        match ch {
            ' ' => cols += 1,
            '\t' => cols += tab_width - (cols % tab_width),
            '\r' | '\n' => return None,
            other => {
                return Some(LineIndent {
                    cols,
                    closes_block: matches!(other, '}' | ')' | ']'),
                });
            }
        }
    }
    None
}

fn nearest_non_blank(
    buf: &Buffer,
    from: usize,
    step: isize,
    tab_width: usize,
) -> Option<LineIndent> {
    let total = buf.line_count();
    let mut cur = from as isize + step;
    let mut scanned = 0usize;
    while cur >= 0 && (cur as usize) < total && scanned < MAX_SCAN_LINES {
        if let Some(info) = measure_line_indent(buf, cur as usize, tab_width) {
            return Some(info);
        }
        cur += step;
        scanned += 1;
    }
    None
}

/// Effective indentation in display columns for `line`, interpolating blank
/// lines from their enclosing block so guides never break across empty lines.
fn effective_indent(buf: &Buffer, line: usize, tab_width: usize) -> usize {
    if let Some(info) = measure_line_indent(buf, line, tab_width) {
        return info.cols;
    }
    let Some(prev) = nearest_non_blank(buf, line, -1, tab_width) else {
        return 0;
    };
    let Some(next) = nearest_non_blank(buf, line, 1, tab_width) else {
        return 0;
    };
    if prev.cols == 0 || next.cols == 0 {
        return 0;
    }
    if next.cols < prev.cols && next.closes_block {
        prev.cols.min(next.cols + tab_width)
    } else {
        prev.cols.min(next.cols)
    }
}

/// Active scope `(guide_col, start_line, end_line)` for the cursor line.
///
/// Mirrors Zed: highlights the single innermost enclosing indent guide across
/// its contiguous block (including when the cursor rests on a block's opening
/// header or closing delimiter).
fn active_guide_scope(
    buf: &Buffer,
    cursor_line: usize,
    tab_width: usize,
) -> Option<(usize, usize, usize)> {
    let total = buf.line_count();
    if total == 0 || cursor_line >= total {
        return None;
    }
    let line_info = measure_line_indent(buf, cursor_line, tab_width);
    let (active_col, seed_line) = if let Some(info) = line_info {
        let next = nearest_non_blank(buf, cursor_line, 1, tab_width);
        let prev = nearest_non_blank(buf, cursor_line, -1, tab_width);
        if next.is_some_and(|n| n.cols > info.cols) && cursor_line + 1 < total {
            ((info.cols / tab_width) * tab_width, cursor_line + 1)
        } else if info.closes_block
            && prev.is_some_and(|p| p.cols > info.cols)
            && cursor_line > 0
        {
            ((info.cols / tab_width) * tab_width, cursor_line - 1)
        } else if info.cols > 0 {
            (((info.cols - 1) / tab_width) * tab_width, cursor_line)
        } else {
            return None;
        }
    } else {
        let eff = effective_indent(buf, cursor_line, tab_width);
        if eff == 0 {
            return None;
        }
        (((eff - 1) / tab_width) * tab_width, cursor_line)
    };

    if effective_indent(buf, seed_line, tab_width) <= active_col {
        return None;
    }
    let mut start = seed_line;
    let mut scanned = 0usize;
    while start > 0 && scanned < MAX_SCAN_LINES {
        if effective_indent(buf, start - 1, tab_width) <= active_col {
            break;
        }
        start -= 1;
        scanned += 1;
    }
    let mut end = seed_line;
    scanned = 0;
    while end + 1 < total && scanned < MAX_SCAN_LINES {
        if effective_indent(buf, end + 1, tab_width) <= active_col {
            break;
        }
        end += 1;
        scanned += 1;
    }
    Some((active_col, start, end))
}

/// Paint Zed-style indent guides in leading whitespace for all visible rows.
#[allow(clippy::too_many_arguments)]
pub fn render_indent_guides(
    editor: &Editor,
    buf: &Buffer,
    surface: &mut Surface,
    rows: &[VisibleRow],
    cursor_offset: usize,
    is_focused: bool,
    scroll_left: usize,
    content_x: u16,
    row_offset: u16,
    content_cols: usize,
    tab_width: usize,
) {
    if tab_width == 0 || content_cols == 0 {
        return;
    }
    let guide_char = resolve_indent_guide_char(editor);
    let inactive_fg = editor.theme_color("indent-guide");
    let active_fg = editor.theme_color("indent-guide-active");
    let active_scope = if is_focused {
        let cursor_line = buf.position_of(cursor_offset.min(buf.len())).line;
        active_guide_scope(buf, cursor_line, tab_width)
    } else {
        None
    };
    let max_sx = content_x.saturating_add(content_cols as u16);

    for (i, r) in rows.iter().enumerate() {
        if r.fold {
            continue;
        }
        let indent = effective_indent(buf, r.line, tab_width);
        if indent == 0 {
            continue;
        }
        let sy = row_offset + i as u16;
        let mut guide = 0usize;
        while guide < indent {
            if guide >= scroll_left {
                let sx = content_x + (guide - scroll_left) as u16;
                if sx >= max_sx {
                    break;
                }
                if let Some(cell) = surface.cell(sx, sy)
                    && cell.ch == ' '
                {
                    let is_active = active_scope.is_some_and(|(col, start, end)| {
                        guide == col && r.line >= start && r.line <= end
                    });
                    let style = Style {
                        fg: if is_active { active_fg } else { inactive_fg },
                        bg: cell.style.bg,
                        ..Default::default()
                    };
                    surface.set_cell(sx, sy, guide_char, Some(style));
                }
            }
            guide += tab_width;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::builtin;
    use crate::render::editor_view::build_visible_rows;
    use crate::storage::disk::DiskFileSystem;

    fn render_sample(ed: &Editor, text: &str, cursor_line: usize) -> Surface {
        let mut ed_buf = Buffer::from_string(id::BufferId(1), "ig", text);
        let rows = build_visible_rows(&ed_buf, &[], 0, ed_buf.line_count(), ed_buf.line_count());
        let mut surface = Surface::new(40, (rows.len() + 2) as u16);
        for (i, r) in rows.iter().enumerate() {
            let sy = (1 + i) as u16;
            for (ci, ch) in r.text.trim_end_matches(['\r', '\n']).chars().enumerate() {
                surface.set_cell(4 + ci as u16, sy, ch, None);
            }
        }
        let cursor_offset = ed_buf.line_start_offset(cursor_line).unwrap_or(0);
        let _ = &mut ed_buf;
        render_indent_guides(
            ed,
            &ed_buf,
            &mut surface,
            &rows,
            cursor_offset,
            true,
            0,
            4,
            1,
            36,
            4,
        );
        surface
    }

    #[test]
    fn zed_guides_start_at_col_zero_span_blank_lines_and_highlight_active_scope() {
        let mut ed = Editor::new(Box::new(DiskFileSystem::new()));
        builtin::register_builtin_commands(&mut ed);
        let src = concat!(
            "fn f() {\n",        // line 0
            "    if a {\n",      // line 1: guide at 0
            "        x();\n",    // line 2: guides at 0, 4 (active = 4)
            "\n",                // line 3: blank inside `if`, inherits guides 0, 4 (active = 4)
            "        y();\n",    // line 4: guides at 0, 4 (active = 4)
            "    }\n",           // line 5: guide at 0
            "}\n",               // line 6: none
            "\n",                // line 7: blank between top-level fns -> none
            "fn g() {}\n",       // line 8: none
        );
        let surface = render_sample(&ed, src, 2);
        let guide_ch = shapes::INDENT_GUIDE_LINE;
        let active_fg = ed.theme_color("indent-guide-active");
        let inactive_fg = ed.theme_color("indent-guide");

        // Line 1 ("    if a {") has guide at column 0 (inactive).
        let c1_0 = surface.cell(4, 2).unwrap();
        assert_eq!(c1_0.ch, guide_ch);
        assert_eq!(c1_0.style.fg, inactive_fg);

        // Lines 2, 3 (blank), 4 have inactive guide at col 0 and active guide at col 4.
        for row in [3u16, 4, 5] {
            let outer = surface.cell(4, row).unwrap();
            let inner = surface.cell(8, row).unwrap();
            assert_eq!(outer.ch, guide_ch);
            assert_eq!(outer.style.fg, inactive_fg);
            assert_eq!(inner.ch, guide_ch);
            assert_eq!(inner.style.fg, active_fg);
        }

        // Code glyph at column 8 on line 2 ('x') is untouched.
        assert_eq!(surface.cell(12, 3).unwrap().ch, 'x');

        // Blank line 7 between top-level functions has no stray guide.
        assert_eq!(surface.cell(4, 8).unwrap().ch, ' ');
    }

    #[test]
    fn cursor_on_block_opener_or_closer_highlights_its_body() {
        let mut ed = Editor::new(Box::new(DiskFileSystem::new()));
        builtin::register_builtin_commands(&mut ed);
        let src = "fn f() {\n    a();\n    b();\n}\n";
        let active_fg = ed.theme_color("indent-guide-active");

        for cursor_line in [0usize, 3] {
            let surface = render_sample(&ed, src, cursor_line);
            assert_eq!(surface.cell(4, 2).unwrap().style.fg, active_fg);
            assert_eq!(surface.cell(4, 3).unwrap().style.fg, active_fg);
        }
    }

    #[test]
    fn indent_guide_glyph_defaults_to_zed_hairline_and_honors_customization() {
        let mut ed = Editor::new(Box::new(DiskFileSystem::new()));
        assert_eq!(resolve_indent_guide_char(&ed), shapes::INDENT_GUIDE_LINE);
        ed.options.insert("indent-guide-style".into(), "dashed".into());
        assert_eq!(resolve_indent_guide_char(&ed), shapes::INDENT_GUIDE_DASHED);
        ed.options.insert("indent-guide-style".into(), "circle".into());
        assert_eq!(resolve_indent_guide_char(&ed), '•');
        ed.options.insert("indent-guide-char".into(), "›".into());
        assert_eq!(resolve_indent_guide_char(&ed), '›');
    }
}
