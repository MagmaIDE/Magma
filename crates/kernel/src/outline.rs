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
    let Some(lang) = ed.language_registry.language_for_path(&path).map(str::to_string) else {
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
/// otherwise symbols extracted by the local `ProjectIndex`.
pub fn effective_symbols(ed: &Editor, buf_key: usize) -> Vec<DocumentSymbolItem> {
    let lsp = ed.outline.symbols_for(buf_key);
    if !lsp.is_empty() {
        return lsp.to_vec();
    }
    let Some(arc) = ed.buffers.get(buf_key) else {
        return Vec::new();
    };
    let path = {
        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        buf.path.clone()
    };
    let Some(path) = path else {
        return Vec::new();
    };
    let rel = ed
        .project_manager
        .project
        .root
        .as_ref()
        .and_then(|root| std::path::Path::new(&path).strip_prefix(root).ok())
        .and_then(|p| p.to_str())
        .unwrap_or(path.as_str());
    ed.index
        .symbols_in_file(rel)
        .iter()
        .map(|s| DocumentSymbolItem {
            name: s.name.clone(),
            kind: s.kind.clone(),
            detail: String::new(),
            line: s.line,
            column: 0,
            depth: 0,
        })
        .collect()
}
