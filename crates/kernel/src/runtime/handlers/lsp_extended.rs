//! Runtime response handlers for extended LSP methods: documentHighlight,
//! selectionRange, codeLens, call/type hierarchy, linkedEditingRange, and
//! pull diagnostics.

use semantic::lsp::{
    parse_code_lenses, parse_document_highlights, parse_hierarchy_items,
    parse_linked_editing_ranges, parse_selection_ranges,
};
use serde_json::Value;

use crate::state::{Editor, MessageKind};
use crate::task::QuickfixEntry;

/// Handle an extended LSP JSON response. Returns `true` if handled.
pub(super) fn handle_extended_response(
    ed: &mut Editor,
    method: &str,
    result_json: &str,
    buf_key: Option<usize>,
) -> bool {
    let Ok(val) = serde_json::from_str::<Value>(result_json) else {
        return false;
    };
    match method {
        "textDocument/documentHighlight" => {
            let Some(bk) = buf_key else { return true };
            let highlights = parse_document_highlights(&val);
            let ranges = ranges_to_buffer_spans(
                ed,
                bk,
                highlights.iter().map(|h| (h.start_line, h.start_char, h.end_line, h.end_char)),
            );
            if let Some(view) = ed.view_of_buffer_mut(bk) {
                view.set_highlights(
                    ranges
                        .into_iter()
                        .map(|(s, e)| (s, e, "search".to_string()))
                        .collect(),
                );
            }
            ed.frame_dirty = true;
            true
        }
        "textDocument/linkedEditingRange" => {
            let Some(bk) = buf_key else { return true };
            let linked = parse_linked_editing_ranges(&val);
            let ranges = ranges_to_buffer_spans(
                ed,
                bk,
                linked.iter().map(|r| (r.start_line, r.start_char, r.end_line, r.end_char)),
            );
            if let Some(view) = ed.view_of_buffer_mut(bk) {
                view.set_highlights(
                    ranges
                        .into_iter()
                        .map(|(s, e)| (s, e, "search".to_string()))
                        .collect(),
                );
            }
            ed.frame_dirty = true;
            true
        }
        "textDocument/selectionRange" => {
            let Some(bk) = buf_key else { return true };
            let chain = parse_selection_ranges(&val);
            let spans = ranges_to_buffer_spans(
                ed,
                bk,
                chain.iter().map(|r| (r.start_line, r.start_char, r.end_line, r.end_char)),
            );
            let cur_len = ed
                .selection
                .as_ref()
                .map(|v| {
                    let pos = ed
                        .view_of_buffer(bk)
                        .map(|vw| vw.cursor_offset())
                        .unwrap_or(0);
                    pos.abs_diff(v.anchor)
                })
                .unwrap_or(0);
            if let Some((start, end)) = spans.into_iter().find(|(s, e)| e.saturating_sub(*s) > cur_len)
            {
                ed.selection = Some(crate::state::mode::Selection::char(start));
                if let Some(view) = ed.view_of_buffer_mut(bk) {
                    view.set_cursor(end);
                }
                ed.frame_dirty = true;
            }
            true
        }
        "textDocument/codeLens" => {
            let lenses = parse_code_lenses(&val);
            let filename = buf_key
                .and_then(|bk| ed.buffers.get(bk))
                .and_then(|a| a.lock().unwrap_or_else(|e| e.into_inner()).path.clone())
                .unwrap_or_default();
            let count = lenses.len();
            let entries: Vec<QuickfixEntry> = lenses
                .into_iter()
                .map(|l| QuickfixEntry {
                    filename: filename.clone(),
                    line: l.line as usize + 1,
                    col: 1,
                    message: format!("[CodeLens] {} ({})", l.title, l.command),
                    ..QuickfixEntry::default()
                })
                .collect();
            ed.search.set_results(entries);
            ed.show_message(MessageKind::Info, format!("{count} code lens(es) found"));
            ed.frame_dirty = true;
            true
        }
        "textDocument/prepareCallHierarchy" | "textDocument/prepareTypeHierarchy" => {
            let items = parse_hierarchy_items(&val);
            let label = if method.contains("Call") {
                "Call"
            } else {
                "Type"
            };
            let count = items.len();
            let entries: Vec<QuickfixEntry> = items
                .into_iter()
                .map(|it| QuickfixEntry {
                    filename: crate::semantic::lsp_proto::uri_to_path(&it.uri),
                    line: it.line as usize + 1,
                    col: it.character as usize + 1,
                    message: format!("[{label}Hierarchy] {}", it.name),
                    ..QuickfixEntry::default()
                })
                .collect();
            ed.search.set_results(entries);
            ed.show_message(
                MessageKind::Info,
                format!("{label} hierarchy: {count} item(s)"),
            );
            ed.frame_dirty = true;
            true
        }
        "textDocument/diagnostic" => {
            let count = val
                .get("items")
                .and_then(Value::as_array)
                .map(|a| a.len())
                .unwrap_or(0);
            ed.show_message(
                MessageKind::Info,
                format!("pull diagnostics: {count} item(s)"),
            );
            true
        }
        _ => false,
    }
}

fn ranges_to_buffer_spans(
    ed: &Editor,
    buf_key: usize,
    ranges: impl Iterator<Item = (u32, u32, u32, u32)>,
) -> Vec<(usize, usize)> {
    let Some(arc) = ed.buffers.get(buf_key) else {
        return Vec::new();
    };
    let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
    ranges
        .filter_map(|(sl, sc, el, ec)| {
            let s = buf.line_start_offset(sl as usize)? + sc as usize;
            let e = buf.line_start_offset(el as usize)? + ec as usize;
            let len = buf.len();
            Some((s.min(len), e.min(len)))
        })
        .filter(|(s, e)| e > s)
        .collect()
}
