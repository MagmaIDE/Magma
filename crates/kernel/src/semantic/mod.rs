//! Semantic Engine — language intelligence for Magma.
//!
//! The provider/engine core (language providers, symbol index, project graph,
//! tree-sitter registry, LSP wire protocol, and the live LSP client) lives in
//! the `semantic` workspace crate.  The client reports through
//! `semantic::lsp::EventSink`; this module only adapts those events to the
//! kernel's background channel.
//!
//! The editor-coupled remainder stays here:
//!
//!   edit_apply.rs    — applying an LSP `WorkspaceEdit` to `Editor` buffers
//!   fallback_scan.rs — the native fallback's byte scans over buffer text
//!   fallback_syntax.rs — fallback ownership of the "syntax" layer
//!   ts_schedule.rs   — scheduling incremental parses onto the background pool
//!
//! The re-exports below keep every existing `kernel::semantic::<module>::…`
//! path resolving.

pub use semantic::{
    engine, inspection, language_registry, lsp, lsp_proto, lsp_provider, project_graph, provider,
    snapshot, symbol_index, treesitter_provider, ts_injections, ts_registry,
};

pub use semantic::{
    AnalysisHost, AnalysisSnapshot, CompletionItem, CompletionKind, Diagnostic, DiagnosticSeverity,
    FactSource, FileNode, FileSnapshot, Inspection, InspectionFinding, InspectionProfile,
    InspectionRegistry, InspectionSeverity, LanguageInfo, LanguageProvider, LanguageRegistry,
    LspLanguageProvider, ParseResult, ProjectGraph, RevisionedFact, SemanticEngine, Symbol,
    SymbolIndex, SymbolKind, SymbolRef, TreesitterLanguageProvider, WorkspaceSnapshot,
};

pub use semantic::{Event, LspRegistry};

pub mod analysis_service;
pub mod edit_apply;
pub mod fallback_scan;
pub mod fallback_syntax;
pub mod ts_schedule;

pub use edit_apply::{apply_text_edits, apply_workspace_edit, offset_of_lsp_position};
