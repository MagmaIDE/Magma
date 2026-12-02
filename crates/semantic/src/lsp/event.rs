//! The LSP client's background-event vocabulary and delivery seam.
//!
//! The reader thread reports through [`EventSink`]; the embedding application
//! decides where those events go.  The client never names the editor's
//! background-event enum, so it can live below the kernel.

use std::sync::Arc;

use super::LspHandle;
use crate::provider::Diagnostic;

/// Destination for events produced by a live language server or its startup
/// path.
pub trait EventSink {
    fn send(&self, event: Event);
}

impl<T: EventSink + ?Sized> EventSink for std::sync::Arc<T> {
    fn send(&self, event: Event) {
        (**self).send(event);
    }
}

/// One flattened entry from `textDocument/documentSymbol` (either a
/// hierarchical `DocumentSymbol` or a flat `SymbolInformation`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentSymbolItem {
    pub name: String,
    pub kind: String,
    pub detail: String,
    /// 0-based line of the symbol's selection range.
    pub line: usize,
    /// 0-based column of the symbol's selection range.
    pub column: usize,
    /// Optional 0-based end line of the symbol's full range (when provided by LSP).
    pub end_line: Option<usize>,
    /// Nesting depth (0 for top-level symbols).
    pub depth: usize,
}

/// An event produced by a live language server or its startup thread.
#[derive(Debug, Clone)]
pub enum Event {
    /// `textDocument/publishDiagnostics`, with the server-side version when
    /// the server provides one and the server/language provenance identifier.
    Diagnostics {
        server: String,
        path: String,
        version: Option<u64>,
        diagnostics: Vec<Diagnostic>,
    },
    /// Legacy completion response carried as plain strings.
    Completion {
        path: String,
        items: Vec<String>,
        request_id: u64,
    },
    /// Generic response for arbitrary methods, revision-tagged.
    Response {
        path: String,
        method: String,
        result: String,
        request_id: u64,
        buf_key: Option<usize>,
        revision: u64,
    },
    /// Parsed hover contents, tagged with the request's buffer and revision.
    Hover {
        path: String,
        contents: String,
        buf_key: Option<usize>,
        revision: u64,
    },
    /// Parsed go-to-definition result, revision-tagged.
    Definition {
        path: String,
        uri: String,
        start_line: usize,
        start_col: usize,
        end_line: usize,
        end_col: usize,
        buf_key: Option<usize>,
        revision: u64,
    },
    /// Parsed code actions (JSON array of `{"title","kind"}`).
    CodeActions {
        path: String,
        actions: String,
        buf_key: Option<usize>,
        revision: u64,
    },
    /// Parsed completion items (JSON array of `{"label","detail","insertText"}`).
    CompletionItems {
        path: String,
        items: String,
        buf_key: Option<usize>,
        revision: u64,
    },
    /// Raw `textDocument/signatureHelp` result JSON, tagged like [`Event::Hover`].
    SignatureHelp {
        path: String,
        json: String,
        buf_key: Option<usize>,
        revision: u64,
    },
    /// Parsed `textDocument/references` locations.
    References {
        path: String,
        locations: Vec<(String, usize, usize, usize, usize)>,
        buf_key: Option<usize>,
        revision: u64,
    },
    /// Parsed rename result (WorkspaceEdit JSON).
    RenameResult {
        path: String,
        edit: String,
        buf_key: Option<usize>,
        revision: u64,
    },
    /// Parsed `textDocument/documentSymbol` outline items.
    DocumentSymbols {
        path: String,
        symbols: Vec<DocumentSymbolItem>,
        buf_key: Option<usize>,
        revision: u64,
    },
    /// Progress notification from `$/progress`.
    Progress {
        token: String,
        message: String,
        percentage: String,
    },
    /// A language server process exited (crash or termination).
    ServerExited { language: String },
    /// A request aged past the deadline: the client dropped its pending
    /// entry and sent `$/cancelRequest`.  A late answer is discarded with
    /// the pending entry.
    /// The server finished loading and indexing its workspace
    /// (`experimental/serverStatus` with `quiescent: true`).
    Quiescent { language: String },
    RequestTimedOut {
        method: String,
        buf_key: Option<usize>,
        revision: u64,
    },
    /// The awaited initialize handshake finished off-thread.
    Started {
        language: String,
        result: Result<Arc<LspHandle>, String>,
    },
    /// The server asked us to apply a workspace edit (applyEdit).
    ApplyEdit {
        language: String,
        request_id: u64,
        edit_json: String,
    },
    /// Decoded `textDocument/semanticTokens/full` result, legend names
    /// resolved.  Positions stay UTF-16; the consumer converts them
    /// against the buffer.
    SemanticTokens {
        path: String,
        tokens: Vec<super::SemanticToken>,
        buf_key: Option<usize>,
        revision: u64,
    },
}
