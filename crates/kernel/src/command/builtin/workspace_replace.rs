//! Workspace-wide search and replace across project files and open buffers.

use std::collections::HashSet;
use std::path::PathBuf;

use crate::command::args::{ArgSpec, ArgType, ArgValue};
use crate::command::builtin::search_query::{SearchOptions, SearchQuery};
use crate::state::{Editor, MessageKind};
use crate::task::QuickfixEntry;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceReplacePreview {
    pub path: String,
    pub match_count: usize,
    pub samples: Vec<(usize, String, String)>,
}

pub(super) fn register(editor: &mut Editor) {
    let cmds = &mut editor.commands;
    let common_args = || {
        vec![
            ArgSpec::new("pattern", ArgType::String),
            ArgSpec::new("replacement", ArgType::String),
            ArgSpec::optional("regex", ArgType::Boolean, ArgValue::Boolean(false)),
            ArgSpec::optional(
                "case_sensitive",
                ArgType::Boolean,
                ArgValue::Boolean(false),
            ),
            ArgSpec::optional("whole_word", ArgType::Boolean, ArgValue::Boolean(false)),
        ]
    };

    cmds.register_fn(
        "workspace-replace-preview",
        "Preview multi-file search-and-replace matches in the Find panel",
        common_args(),
        |editor, args| {
            let (pattern, replacement, opts) = parse_args(args)?;
            let previews = preview_workspace_replace(editor, &pattern, &replacement, opts)?;
            let mut entries = Vec::new();
            let total: usize = previews.iter().map(|p| p.match_count).sum();
            for p in &previews {
                for (line, before, after) in &p.samples {
                    entries.push(QuickfixEntry {
                        filename: p.path.clone(),
                        line: *line,
                        col: 1,
                        message: format!("{before}  →  {after}"),
                        ..QuickfixEntry::default()
                    });
                }
            }
            editor.search.set_results(entries);
            editor.show_message(
                MessageKind::Info,
                format!(
                    "preview: {total} match(es) across {} file(s)",
                    previews.len()
                ),
            );
            Ok(())
        },
    );

    cmds.register_fn(
        "workspace-replace-apply",
        "Apply multi-file search-and-replace across open buffers and project files",
        common_args(),
        |editor, args| {
            let (pattern, replacement, opts) = parse_args(args)?;
            let (files, count) = apply_workspace_replace(editor, &pattern, &replacement, opts)?;
            editor.show_message(
                MessageKind::Info,
                format!("replaced {count} match(es) across {files} file(s)"),
            );
            Ok(())
        },
    );
}

fn parse_args(
    args: &std::collections::HashMap<String, ArgValue>,
) -> Result<(String, String, SearchOptions), String> {
    let pattern = args
        .get("pattern")
        .and_then(|a| a.as_string())
        .ok_or("pattern required")?
        .to_string();
    let replacement = args
        .get("replacement")
        .and_then(|a| a.as_string())
        .unwrap_or_default()
        .to_string();
    let regex = args.get("regex").and_then(|a| a.as_bool()).unwrap_or(false);
    let case_sensitive = args
        .get("case_sensitive")
        .and_then(|a| a.as_bool())
        .filter(|&b| b);
    let whole_word = args
        .get("whole_word")
        .and_then(|a| a.as_bool())
        .unwrap_or(false);
    Ok((
        pattern,
        replacement,
        SearchOptions {
            regex,
            case_sensitive,
            whole_word,
        },
    ))
}

fn candidate_paths(editor: &Editor) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (_, arc) in editor.buffers.iter() {
        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = &buf.path {
            let pb = PathBuf::from(p);
            if seen.insert(pb.clone()) {
                out.push(pb);
            }
        }
    }
    if let Some(root) = &editor.project_manager.project.root {
        for rel in &editor.project_manager.project.files {
            let pb = root.join(rel);
            if seen.insert(pb.clone()) {
                out.push(pb);
            }
        }
    }
    out
}

pub fn preview_workspace_replace(
    editor: &Editor,
    pattern: &str,
    replacement: &str,
    opts: SearchOptions,
) -> Result<Vec<WorkspaceReplacePreview>, String> {
    let query = SearchQuery::compile_with(pattern, opts)?;
    let mut previews = Vec::new();
    for path in candidate_paths(editor) {
        let path_str = path.to_string_lossy().to_string();
        let text = match open_buffer_text(editor, &path_str) {
            Some(t) => t,
            None => match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(_) => continue,
            },
        };
        let buf = crate::text_engine::Buffer::from_string(
            crate::state::id::BufferId(0),
            &path_str,
            &text,
        );
        let spans = query.find_all(&buf, 0, 10_000);
        if spans.is_empty() {
            continue;
        }
        let mut samples = Vec::new();
        let mut seen_lines = HashSet::new();
        for &(s, e) in &spans {
            let line_idx = text[..s.min(text.len())].bytes().filter(|&b| b == b'\n').count();
            if !seen_lines.insert(line_idx) || samples.len() >= 5 {
                continue;
            }
            let line_start = buf.line_start_offset(line_idx).unwrap_or(0);
            let line_end = buf
                .line_start_offset(line_idx + 1)
                .unwrap_or(buf.len())
                .min(buf.len());
            let before = buf.slice(line_start, line_end).trim_end_matches('\n').to_string();
            let matched = buf.slice(s, e);
            let expanded = query.expand(&matched, replacement);
            let rel_s = s.saturating_sub(line_start).min(before.len());
            let rel_e = e.saturating_sub(line_start).min(before.len());
            let mut after = String::with_capacity(before.len() + expanded.len());
            after.push_str(&before[..rel_s]);
            after.push_str(&expanded);
            after.push_str(&before[rel_e..]);
            samples.push((line_idx + 1, before, after));
        }
        previews.push(WorkspaceReplacePreview {
            path: path_str,
            match_count: spans.len(),
            samples,
        });
    }
    Ok(previews)
}

pub fn apply_workspace_replace(
    editor: &mut Editor,
    pattern: &str,
    replacement: &str,
    opts: SearchOptions,
) -> Result<(usize, usize), String> {
    let query = SearchQuery::compile_with(pattern, opts)?;
    let paths = candidate_paths(editor);
    let mut files_changed = 0usize;
    let mut total_replaced = 0usize;

    for path in paths {
        let path_str = path.to_string_lossy().to_string();
        if let Some(buf_key) = find_open_buffer(editor, &path_str) {
            if let Some(view) = editor.view_of_buffer_mut(buf_key) {
                let (spans, texts) = {
                    let buf = view.buffer.lock().unwrap_or_else(|e| e.into_inner());
                    let spans = query.find_all(&buf, 0, 100_000);
                    let texts: Vec<String> = spans
                        .iter()
                        .map(|(s, e)| query.expand(&buf.slice(*s, *e), replacement))
                        .collect();
                    (spans, texts)
                };
                if !spans.is_empty() {
                    view.open_undo_session();
                    for ((s, e), txt) in spans.iter().zip(texts).rev() {
                        view.replace(*s, *e, &txt);
                    }
                    view.close_undo_session();
                    files_changed += 1;
                    total_replaced += spans.len();
                    editor.frame_dirty = true;
                }
            }
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let buf = crate::text_engine::Buffer::from_string(
            crate::state::id::BufferId(0),
            &path_str,
            &text,
        );
        let spans = query.find_all(&buf, 0, 100_000);
        if spans.is_empty() {
            continue;
        }
        let mut out = String::with_capacity(text.len());
        let mut prev = 0usize;
        for (s, e) in &spans {
            out.push_str(&text[prev..*s]);
            out.push_str(&query.expand(&text[*s..*e], replacement));
            prev = *e;
        }
        out.push_str(&text[prev..]);
        if std::fs::write(&path, out).is_ok() {
            files_changed += 1;
            total_replaced += spans.len();
        }
    }
    Ok((files_changed, total_replaced))
}

fn find_open_buffer(editor: &Editor, path: &str) -> Option<usize> {
    for (k, arc) in editor.buffers.iter() {
        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        if buf.path.as_deref() == Some(path) {
            return Some(k);
        }
    }
    None
}

fn open_buffer_text(editor: &Editor, path: &str) -> Option<String> {
    let key = find_open_buffer(editor, path)?;
    let arc = editor.buffers.get(key)?;
    let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
    Some(buf.slice(0, buf.len()))
}
