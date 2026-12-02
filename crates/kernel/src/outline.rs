//! Document Outline state — per-buffer symbol trees populated from
//! `textDocument/documentSymbol` with an automatic fallback to the local
//! `ProjectIndex` when no language server is attached.

use std::collections::HashMap;

use semantic::lsp::DocumentSymbolItem;

use crate::semantic::lsp_proto;
use crate::state::Editor;

#[derive(Debug, Default)]
pub struct OutlineState {
    pub by_buffer: HashMap<usize, Vec<DocumentSymbolItem>>,
    pub epoch: u64,
}

impl OutlineState {
    pub fn set_symbols(&mut self, buf_key: usize, symbols: Vec<DocumentSymbolItem>) {
        self.by_buffer.insert(buf_key, symbols);
        self.epoch += 1;
    }

    pub fn remove_buffer(&mut self, buf_key: usize) {
        if self.by_buffer.remove(&buf_key).is_some() {
            self.epoch += 1;
        }
    }

    pub fn symbols_for(&self, buf_key: usize) -> &[DocumentSymbolItem] {
        static EMPTY: [DocumentSymbolItem; 0] = [];
        self.by_buffer
            .get(&buf_key)
            .map(Vec::as_slice)
            .unwrap_or(&EMPTY)
    }
}

/// Request `textDocument/documentSymbol` for `buf_key` from its attached LSP.
pub fn request(ed: &mut Editor, buf_key: usize) {
    let Some(arc) = ed.buffers.get(buf_key).cloned() else {
        return;
    };
    let (path, revision) = {
        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        (buf.path.clone(), buf.revision())
    };
    let Some(path) = path else {
        return;
    };
    let Some(lang) = ed
        .language_registry
        .language_for_path(&path)
        .map(str::to_string)
    else {
        return;
    };
    let Some(server) = ed.lsp.get(&lang).cloned() else {
        return;
    };
    let params = serde_json::json!({
        "textDocument": { "uri": lsp_proto::path_to_uri(&path) },
    });
    server.request("textDocument/documentSymbol", params, buf_key, revision);
}

/// Effective outline symbols for `buf_key`: LSP symbols when available,
/// otherwise symbols extracted by the local `ProjectIndex` with nesting
/// depth inferred from buffer indentation.
pub fn effective_symbols(ed: &Editor, buf_key: usize) -> Vec<DocumentSymbolItem> {
    let lsp = ed.outline.symbols_for(buf_key);
    if !lsp.is_empty() {
        return lsp.to_vec();
    }
    let Some(arc) = ed.buffers.get(buf_key) else {
        return Vec::new();
    };
    let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
    let Some(path) = buf.path.as_deref() else {
        return Vec::new();
    };
    let rel = ed
        .project_manager
        .project
        .root
        .as_ref()
        .and_then(|root| std::path::Path::new(path).strip_prefix(root).ok())
        .and_then(|p| p.to_str())
        .unwrap_or(path);
    let mut syms = ed.index.symbols_in_file(rel).to_vec();
    syms.sort_by_key(|s| s.line);

    let line_indents: Vec<(usize, usize)> = syms
        .iter()
        .map(|s| {
            buf.line(s.line)
                .map(|l| leading_indent(&l))
                .unwrap_or((0, 0))
        })
        .collect();

    infer_nesting_from_indent(&syms, &line_indents)
}

/// Return `(visual_indent_cols, char_col)` for the first non-whitespace
/// character on `line`.
fn leading_indent(line: &str) -> (usize, usize) {
    let mut cols = 0usize;
    let mut chars = 0usize;
    for ch in line.chars() {
        match ch {
            ' ' => {
                cols += 1;
                chars += 1;
            }
            '\t' => {
                cols += 4;
                chars += 1;
            }
            _ => break,
        }
    }
    (cols, chars)
}

fn normalize_index_kind(kind: &str) -> String {
    match kind {
        "def" | "defn" | "defn-" | "func" | "fun" | "proc" | "defp" => "fn".to_string(),
        "mod" | "defmodule" => "module".to_string(),
        other => other.to_string(),
    }
}

fn infer_nesting_from_indent(
    syms: &[index::IndexedSymbol],
    indents: &[(usize, usize)],
) -> Vec<DocumentSymbolItem> {
    let mut stack: Vec<usize> = Vec::new();
    let mut out = Vec::with_capacity(syms.len());

    for (sym, &(indent_cols, char_col)) in syms.iter().zip(indents.iter()) {
        while let Some(&top) = stack.last() {
            if top >= indent_cols {
                stack.pop();
            } else {
                break;
            }
        }
        let depth = stack.len();
        stack.push(indent_cols);

        let kind = if depth > 0 && matches!(sym.kind.as_str(), "fn" | "def" | "func" | "fun") {
            "method".to_string()
        } else {
            normalize_index_kind(&sym.kind)
        };

        out.push(DocumentSymbolItem {
            name: sym.name.clone(),
            kind,
            detail: String::new(),
            line: sym.line,
            column: char_col,
            end_line: None,
            depth,
        });
    }
    out
}

/// Compute the nested enclosing symbol chain at 0-based `cursor_line`.
pub fn symbol_breadcrumb_chain(
    ed: &Editor,
    buf_key: usize,
    cursor_line: usize,
) -> Vec<DocumentSymbolItem> {
    let symbols = effective_symbols(ed, buf_key);
    enclosing_chain(&symbols, cursor_line)
}

pub fn enclosing_chain(
    symbols: &[DocumentSymbolItem],
    cursor_line: usize,
) -> Vec<DocumentSymbolItem> {
    let mut stack: Vec<DocumentSymbolItem> = Vec::new();
    for sym in symbols {
        if sym.line > cursor_line {
            break;
        }
        while let Some(top) = stack.last() {
            if top.depth >= sym.depth {
                stack.pop();
            } else {
                break;
            }
        }
        stack.push(sym.clone());
    }
    stack.retain(|sym| sym.end_line.is_none_or(|end| cursor_line <= end));
    stack
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infers_nested_depths_from_source_indentation() {
        let syms = vec![
            index::IndexedSymbol {
                name: "Editor".into(),
                kind: "impl".into(),
                line: 1,
            },
            index::IndexedSymbol {
                name: "open".into(),
                kind: "fn".into(),
                line: 3,
            },
            index::IndexedSymbol {
                name: "inner".into(),
                kind: "fn".into(),
                line: 5,
            },
            index::IndexedSymbol {
                name: "close".into(),
                kind: "fn".into(),
                line: 10,
            },
            index::IndexedSymbol {
                name: "main".into(),
                kind: "fn".into(),
                line: 20,
            },
        ];
        let indents = vec![(0, 0), (4, 4), (8, 8), (4, 4), (0, 0)];
        let items = infer_nesting_from_indent(&syms, &indents);

        let depths: Vec<usize> = items.iter().map(|i| i.depth).collect();
        assert_eq!(depths, vec![0, 1, 2, 1, 0]);
        assert_eq!(items[1].kind, "method");
        assert_eq!(items[4].kind, "fn");
    }

    #[test]
    fn enclosing_chain_respects_depth_and_end_line() {
        let syms = vec![
            DocumentSymbolItem {
                name: "Editor".into(),
                kind: "impl".into(),
                detail: String::new(),
                line: 1,
                column: 0,
                end_line: Some(20),
                depth: 0,
            },
            DocumentSymbolItem {
                name: "open".into(),
                kind: "method".into(),
                detail: String::new(),
                line: 3,
                column: 4,
                end_line: Some(8),
                depth: 1,
            },
            DocumentSymbolItem {
                name: "close".into(),
                kind: "method".into(),
                detail: String::new(),
                line: 12,
                column: 4,
                end_line: Some(18),
                depth: 1,
            },
        ];

        let inside_open: Vec<String> = enclosing_chain(&syms, 5)
            .into_iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(inside_open, vec!["Editor", "open"]);

        // Between open (ends 8) and close (starts 12): only Editor encloses line 10.
        let between: Vec<String> = enclosing_chain(&syms, 10)
            .into_iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(between, vec!["Editor"]);

        // After Editor ends (line 25): no enclosing symbol.
        assert!(enclosing_chain(&syms, 25).is_empty());
    }
}
