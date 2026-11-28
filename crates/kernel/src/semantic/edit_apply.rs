//! Apply LSP WorkspaceEdits to open buffers — the shared core of the
//! Janet `(lsp/apply-edit)` fn, inline code actions, and server-driven
//! `workspace/applyEdit` requests.

use crate::state::Editor;
use crate::text_engine::Buffer;

/// An LSP TextEdit range in LSP coordinates: `(line, utf16 character)`.
struct EditRange {
    start: (usize, usize),
    end: (usize, usize),
    new_text: String,
}

/// Summary of pending edits for one file in a multi-file refactor preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceEditSummary {
    pub file_path: String,
    pub edit_count: usize,
    pub preview: String,
}

/// A staged multi-file WorkspaceEdit awaiting user confirmation in the UI.
#[derive(Debug, Clone)]
pub struct PendingRefactor {
    pub title: String,
    pub edit_json: serde_json::Value,
    pub files: Vec<WorkspaceEditSummary>,
}

/// Summarize a WorkspaceEdit JSON into per-file edit counts and preview snippets.
pub fn summarize_workspace_edit(json: &serde_json::Value) -> Vec<WorkspaceEditSummary> {
    let mut by_file: std::collections::BTreeMap<String, Vec<EditRange>> =
        std::collections::BTreeMap::new();

    if let Some(changes) = json.get("changes").and_then(|c| c.as_object()) {
        for (uri, text_edits) in changes {
            let path = super::lsp_proto::uri_to_path(uri);
            if let Some(edits) = text_edits.as_array() {
                for edit in edits {
                    if let Some(range) = parse_text_edit(edit) {
                        by_file.entry(path.clone()).or_default().push(range);
                    }
                }
            }
        }
    }

    if let Some(doc_changes) = json.get("documentChanges").and_then(|d| d.as_array()) {
        for entry in doc_changes {
            if let Some(text_doc) = entry.get("textDocument")
                && let Some(raw_uri) = text_doc.get("uri").and_then(|u| u.as_str())
            {
                let path = super::lsp_proto::uri_to_path(raw_uri);
                if let Some(edits) = entry.get("edits").and_then(|e| e.as_array()) {
                    for e in edits {
                        if let Some(range) = parse_text_edit(e) {
                            by_file.entry(path.clone()).or_default().push(range);
                        }
                    }
                }
            }
        }
    }

    by_file
        .into_iter()
        .map(|(file_path, ranges)| {
            let edit_count = ranges.len();
            let preview = ranges
                .iter()
                .take(3)
                .map(|r| format!("L{}: → {:?}", r.start.0 + 1, r.new_text))
                .collect::<Vec<_>>()
                .join("  ·  ");
            WorkspaceEditSummary {
                file_path,
                edit_count,
                preview,
            }
        })
        .collect()
}

/// Apply a parsed WorkspaceEdit to open buffers.
pub fn apply_workspace_edit(ed: &mut Editor, json: &serde_json::Value) {
    let mut edits_by_uri: std::collections::HashMap<String, Vec<EditRange>> =
        std::collections::HashMap::new();

    if let Some(changes) = json.get("changes").and_then(|c| c.as_object()) {
        for (uri, text_edits) in changes {
            let path = super::lsp_proto::uri_to_path(uri);
            if let Some(edits) = text_edits.as_array() {
                for edit in edits {
                    if let Some(range) = parse_text_edit(edit) {
                        edits_by_uri.entry(path.clone()).or_default().push(range);
                    }
                }
            }
        }
    }

    if let Some(doc_changes) = json.get("documentChanges").and_then(|d| d.as_array()) {
        for entry in doc_changes {
            if let Some(text_doc) = entry.get("textDocument")
                && let Some(raw_uri) = text_doc.get("uri").and_then(|u| u.as_str())
            {
                let path = super::lsp_proto::uri_to_path(raw_uri);
                if let Some(edits) = entry.get("edits").and_then(|e| e.as_array()) {
                    for e in edits {
                        if let Some(range) = parse_text_edit(e) {
                            edits_by_uri.entry(path.clone()).or_default().push(range);
                        }
                    }
                }
            }
        }
    }

    for (path, ranges) in edits_by_uri {
        let key = ed
            .buffers
            .iter()
            .find(|(_, arc)| {
                arc.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .path
                    .as_deref()
                    == Some(&path)
            })
            .map(|(k, _)| k);
        let Some(key) = key else { continue };
        apply_ranges_to_buffer(ed, key, ranges);
    }
}

/// Apply an LSP `TextEdit[]` JSON array (such as a `textDocument/formatting`
/// response) to `buf_key` in a single undo session.
pub fn apply_text_edits(ed: &mut Editor, buf_key: usize, edits_json: &serde_json::Value) {
    let Some(edits) = edits_json.as_array() else {
        return;
    };
    let ranges: Vec<EditRange> = edits.iter().filter_map(parse_text_edit).collect();
    if ranges.is_empty() {
        return;
    }
    apply_ranges_to_buffer(ed, buf_key, ranges);
}

fn apply_ranges_to_buffer(ed: &mut Editor, key: usize, ranges: Vec<EditRange>) {
    let Some(view) = ed.view_of_buffer_mut(key) else {
        return;
    };

    // Resolve LSP (line, character) positions against THIS buffer's
    // line index before touching anything.
    let buffer = view.buffer.clone();
    let buf = buffer.lock().unwrap_or_else(|e| e.into_inner());
    let mut spans: Vec<(usize, usize, String)> = ranges
        .into_iter()
        .map(|r| {
            (
                offset_of_lsp_position(&buf, r.start.0, r.start.1),
                offset_of_lsp_position(&buf, r.end.0, r.end.1),
                r.new_text,
            )
        })
        .collect();
    drop(buf);

    // Back to front, so earlier ranges stay valid while applying.
    // One undo session per file: a server-driven edit (rename/format) is
    // one undo step, not two per occurrence.
    spans.sort_by_key(|b| std::cmp::Reverse(b.0));
    view.open_undo_session();
    for (start, end, new_text) in spans {
        let buf_len = buffer.lock().unwrap_or_else(|e| e.into_inner()).len();
        if end > buf_len || start > end {
            continue;
        }
        if start < end {
            view.delete(start, end);
        }
        if !new_text.is_empty() {
            view.insert(start, &new_text);
        }
    }
    view.close_undo_session();
}

fn parse_text_edit(edit: &serde_json::Value) -> Option<EditRange> {
    let range = edit.get("range")?;
    let start = range.get("start")?;
    let end = range.get("end")?;
    Some(EditRange {
        start: line_char(start)?,
        end: line_char(end)?,
        new_text: edit
            .get("newText")
            .and_then(|t| t.as_str())
            .unwrap_or("")
            .to_string(),
    })
}

fn line_char(pos: &serde_json::Value) -> Option<(usize, usize)> {
    Some((
        pos.get("line")?.as_u64()? as usize,
        pos.get("character")?.as_u64()? as usize,
    ))
}

/// Byte offset of an LSP (line, utf16-character) position in `buf`.
/// Positions past the end of a line or the document clamp.
pub fn offset_of_lsp_position(buf: &Buffer, line: usize, character: usize) -> usize {
    let len = buf.len();
    let Some(line_start) = buf.line_start_offset(line) else {
        return len; // line beyond the document
    };
    let line_end = buf.line_start_offset(line + 1).unwrap_or(len);
    let text = buf.slice(line_start, line_end);
    let mut utf16 = 0usize;
    for (byte_off, c) in text.char_indices() {
        if utf16 >= character {
            return line_start + byte_off;
        }
        utf16 += c.len_utf16();
    }
    line_end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer_of(text: &str) -> Buffer {
        crate::text_engine::Buffer::from_string(crate::state::id::BufferId(1), "t", text)
    }

    #[test]
    fn offset_of_resolves_lines_and_utf16_columns() {
        let buf = buffer_of("hello\nwörld\nx");
        assert_eq!(offset_of_lsp_position(&buf, 0, 0), 0);
        assert_eq!(offset_of_lsp_position(&buf, 1, 0), 6);
        // LSP character 2 on "wörld" is the start of 'r': ö is 2 UTF-8
        // bytes but 1 UTF-16 unit.
        assert_eq!(offset_of_lsp_position(&buf, 1, 2), 9);
        assert_eq!(offset_of_lsp_position(&buf, 2, 0), 13);
    }

    #[test]
    fn offset_of_clamps_past_line_and_document() {
        let buf = buffer_of("ab\ncd");
        assert_eq!(
            offset_of_lsp_position(&buf, 0, 99),
            3,
            "past end of line clamps to line end"
        );
        assert_eq!(
            offset_of_lsp_position(&buf, 99, 0),
            buf.len(),
            "past document clamps to end"
        );
    }
}
