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
    /// Revision snapshot of every open target buffer at staging time.
    /// Revalidated before applying so edits made while the preview was open
    /// abort cleanly instead of corrupting text.
    pub expected_revisions: std::collections::HashMap<String, u64>,
}

impl PendingRefactor {
    /// Stage a WorkspaceEdit, capturing current revisions of all open target buffers.
    pub fn stage(
        ed: &Editor,
        title: impl Into<String>,
        edit_json: serde_json::Value,
    ) -> Option<Self> {
        let files = summarize_workspace_edit(&edit_json);
        if files.is_empty() {
            return None;
        }
        let mut expected_revisions = std::collections::HashMap::new();
        for summary in &files {
            if let Some((_, arc)) = ed.buffers.iter().find(|(_, arc)| {
                arc.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .path
                    .as_deref()
                    == Some(summary.file_path.as_str())
            }) {
                let rev = arc.lock().unwrap_or_else(|e| e.into_inner()).revision();
                expected_revisions.insert(summary.file_path.clone(), rev);
            }
        }
        Some(PendingRefactor {
            title: title.into(),
            edit_json,
            files,
            expected_revisions,
        })
    }
}

/// Revalidate staged buffer revisions and apply a [`PendingRefactor`].
/// Returns an error without touching any file if an open buffer changed since staging.
pub fn apply_pending_refactor(ed: &mut Editor, pending: &PendingRefactor) -> Result<usize, String> {
    for (path, expected_rev) in &pending.expected_revisions {
        if let Some((_, arc)) = ed.buffers.iter().find(|(_, arc)| {
            arc.lock()
                .unwrap_or_else(|e| e.into_inner())
                .path
                .as_deref()
                == Some(path.as_str())
        }) {
            let current = arc.lock().unwrap_or_else(|e| e.into_inner()).revision();
            if current != *expected_rev {
                return Err(format!(
                    "{} aborted: {} changed since preview was staged",
                    pending.title, path
                ));
            }
        }
    }
    apply_workspace_edit(ed, &pending.edit_json);
    Ok(pending.files.len())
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

/// Apply a parsed WorkspaceEdit to open buffers, unopened files on disk,
/// and resource operations (`create` / `rename` / `delete`).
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

    let mut resource_ops: Vec<serde_json::Value> = Vec::new();
    if let Some(doc_changes) = json.get("documentChanges").and_then(|d| d.as_array()) {
        for entry in doc_changes {
            if entry.get("kind").and_then(|k| k.as_str()).is_some() {
                resource_ops.push(entry.clone());
                continue;
            }
            if let Some(text_doc) = entry.get("textDocument")
                && let Some(raw_uri) = text_doc.get("uri").and_then(|u| u.as_str())
            {
                let path = super::lsp_proto::uri_to_path(raw_uri);
                // Respect optional LSP textDocument.version on open buffers.
                if let Some(ver) = text_doc.get("version").and_then(|v| v.as_u64()) {
                    let stale = ed.buffers.iter().any(|(_, arc)| {
                        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
                        buf.path.as_deref() == Some(path.as_str()) && buf.revision() > ver
                    });
                    if stale {
                        continue;
                    }
                }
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
        if let Some(key) = key {
            apply_ranges_to_buffer(ed, key, ranges);
        } else {
            apply_ranges_to_disk_file(&path, ranges);
        }
    }

    for op in resource_ops {
        apply_resource_op(ed, &op);
    }
}

/// Apply LSP text edits to an unopened file on disk atomically.
fn apply_ranges_to_disk_file(path: &str, ranges: Vec<EditRange>) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };
    let mut buf = Buffer::from_string(crate::state::id::BufferId(0), path, &content);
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
    spans.sort_by_key(|b| std::cmp::Reverse(b.0));
    for (start, end, new_text) in spans {
        let len = buf.len();
        if end > len || start > end {
            continue;
        }
        if start < end {
            buf.delete(start, end);
        }
        if !new_text.is_empty() {
            buf.insert(start, &new_text);
        }
    }
    let updated = buf.slice(0, buf.len());
    logging::LogErr::log_err(fs::atomic_write(path, &updated));
}

fn apply_resource_op(ed: &mut Editor, op: &serde_json::Value) {
    match op.get("kind").and_then(|k| k.as_str()) {
        Some("create") => {
            if let Some(uri) = op.get("uri").and_then(|u| u.as_str()) {
                let path = super::lsp_proto::uri_to_path(uri);
                let overwrite = op
                    .pointer("/options/overwrite")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let p = std::path::Path::new(&path);
                if overwrite || !p.exists() {
                    if let Some(parent) = p.parent() {
                        logging::LogErr::log_err(std::fs::create_dir_all(parent));
                    }
                    logging::LogErr::log_err(fs::atomic_write(&path, ""));
                }
            }
        }
        Some("rename") => {
            if let (Some(old_uri), Some(new_uri)) = (
                op.get("oldUri").and_then(|u| u.as_str()),
                op.get("newUri").and_then(|u| u.as_str()),
            ) {
                let old_path = super::lsp_proto::uri_to_path(old_uri);
                let new_path = super::lsp_proto::uri_to_path(new_uri);
                if let Some(parent) = std::path::Path::new(&new_path).parent() {
                    logging::LogErr::log_err(std::fs::create_dir_all(parent));
                }
                if std::fs::rename(&old_path, &new_path).is_ok() {
                    for (_, arc) in ed.buffers.iter_mut() {
                        let mut buf = arc.lock().unwrap_or_else(|e| e.into_inner());
                        if buf.path.as_deref() == Some(old_path.as_str()) {
                            buf.path = Some(new_path.clone());
                        }
                    }
                }
            }
        }
        Some("delete") => {
            if let Some(uri) = op.get("uri").and_then(|u| u.as_str()) {
                let path = super::lsp_proto::uri_to_path(uri);
                let recursive = op
                    .pointer("/options/recursive")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let p = std::path::Path::new(&path);
                if p.is_dir() && recursive {
                    logging::LogErr::log_err(std::fs::remove_dir_all(p));
                } else if p.exists() {
                    logging::LogErr::log_err(std::fs::remove_file(p));
                }
            }
        }
        _ => {}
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
