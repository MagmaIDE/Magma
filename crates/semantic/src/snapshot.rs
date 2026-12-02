//! Revisioned immutable workspace analysis snapshots, fact provenance,
//! O(1) `Arc`-shared snapshot publishing, and cooperative cancellation.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::provider::{Diagnostic, Symbol};
use crate::symbol_index::SymbolRef;

/// Cooperative cancellation token handed to background analysis passes.
#[derive(Debug, Clone, Default)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

/// Immutable, revision-tagged snapshot of a single file for off-thread analysis.
#[derive(Debug, Clone)]
pub struct FileSnapshot {
    pub path: String,
    pub revision: u64,
    pub language: String,
    pub text: Arc<str>,
}

impl FileSnapshot {
    pub fn new(
        path: impl Into<String>,
        revision: u64,
        language: impl Into<String>,
        text: impl Into<Arc<str>>,
    ) -> Self {
        Self {
            path: path.into(),
            revision,
            language: language.into(),
            text: text.into(),
        }
    }
}

/// Which analysis tier produced a semantic fact.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FactSource {
    TreeSitter,
    Lsp(String),
    Inspection(String),
}

/// Revision-guarded fact entry so stale background results never overwrite newer revisions.
#[derive(Debug, Clone)]
pub struct RevisionedFact<T> {
    pub revision: u64,
    pub source: FactSource,
    pub value: T,
}

/// Read-only, thread-safe view of workspace semantic state.
pub trait AnalysisSnapshot: Send + Sync {
    fn symbols(&self, path: &str) -> Arc<[Symbol]>;
    fn workspace_symbols(&self, query: &str) -> Vec<Symbol>;
    fn references(&self, name: &str) -> Vec<SymbolRef>;
    fn diagnostics(&self, path: &str) -> Arc<[Diagnostic]>;
    fn file_revision(&self, path: &str) -> Option<u64>;
}

/// Concrete `Arc`-backed immutable snapshot with O(1) clone via structural sharing.
#[derive(Debug, Clone, Default)]
pub struct WorkspaceSnapshot {
    revisions: Arc<HashMap<String, u64>>,
    symbols_by_file: Arc<HashMap<String, Arc<[Symbol]>>>,
    references_by_name: Arc<HashMap<String, Vec<SymbolRef>>>,
    diagnostics_by_file: Arc<HashMap<String, Arc<[Diagnostic]>>>,
}

impl AnalysisSnapshot for WorkspaceSnapshot {
    fn symbols(&self, path: &str) -> Arc<[Symbol]> {
        self.symbols_by_file
            .get(path)
            .cloned()
            .unwrap_or_else(|| Arc::from([]))
    }

    fn workspace_symbols(&self, query: &str) -> Vec<Symbol> {
        let q = query.to_ascii_lowercase();
        let mut out = Vec::new();
        for syms in self.symbols_by_file.values() {
            for sym in syms.iter() {
                if q.is_empty() || sym.name.to_ascii_lowercase().contains(&q) {
                    out.push(sym.clone());
                }
            }
        }
        out
    }

    fn references(&self, name: &str) -> Vec<SymbolRef> {
        self.references_by_name
            .get(name)
            .cloned()
            .unwrap_or_default()
    }

    fn diagnostics(&self, path: &str) -> Arc<[Diagnostic]> {
        self.diagnostics_by_file
            .get(path)
            .cloned()
            .unwrap_or_else(|| Arc::from([]))
    }

    fn file_revision(&self, path: &str) -> Option<u64> {
        self.revisions.get(path).copied()
    }
}

type FactMap<T> = HashMap<String, HashMap<FactSource, RevisionedFact<Arc<[T]>>>>;

/// Mutable host that accepts revision-guarded updates from Tree-sitter, LSP,
/// and inspections, incrementally maintains an immutable [`WorkspaceSnapshot`],
/// and cancels stale background tokens on file edits.
#[derive(Debug, Default)]
pub struct AnalysisHost {
    symbols: FactMap<Symbol>,
    diagnostics: FactMap<Diagnostic>,
    cached: WorkspaceSnapshot,
    active_token: CancellationToken,
}

impl AnalysisHost {
    pub fn new() -> Self {
        Self::default()
    }

    /// Return a cancellation token that triggers on the next revision change or clear.
    pub fn cancellation_token(&self) -> CancellationToken {
        self.active_token.clone()
    }

    fn rotate_cancellation_token(&mut self) {
        self.active_token.cancel();
        self.active_token = CancellationToken::new();
    }

    /// Record the latest known revision for `path` and cancel in-flight passes
    /// when the revision advances.
    pub fn set_file_revision(&mut self, path: &str, revision: u64) {
        let current = self.cached.revisions.get(path).copied().unwrap_or(0);
        if revision > current {
            Arc::make_mut(&mut self.cached.revisions).insert(path.to_string(), revision);
            self.rotate_cancellation_token();
        }
    }

    /// Publish symbols for `path` from `source`; rejects stale revisions.
    pub fn publish_symbols(
        &mut self,
        path: &str,
        revision: u64,
        source: FactSource,
        symbols: Vec<Symbol>,
    ) -> bool {
        if let Some(&current) = self.cached.revisions.get(path)
            && revision < current
        {
            return false;
        }
        if self.cached.revisions.get(path).copied().unwrap_or(0) < revision {
            Arc::make_mut(&mut self.cached.revisions).insert(path.to_string(), revision);
        }
        let by_source = self.symbols.entry(path.to_string()).or_default();
        by_source.insert(
            source.clone(),
            RevisionedFact {
                revision,
                source,
                value: Arc::from(symbols),
            },
        );
        let merged: Vec<Symbol> = by_source
            .values()
            .flat_map(|fact| fact.value.iter().cloned())
            .collect();
        Arc::make_mut(&mut self.cached.symbols_by_file).insert(path.to_string(), Arc::from(merged));
        true
    }

    /// Publish diagnostics for `path` from `source`; rejects stale revisions.
    pub fn publish_diagnostics(
        &mut self,
        path: &str,
        revision: u64,
        source: FactSource,
        diagnostics: Vec<Diagnostic>,
    ) -> bool {
        if let Some(&current) = self.cached.revisions.get(path)
            && revision < current
        {
            return false;
        }
        if self.cached.revisions.get(path).copied().unwrap_or(0) < revision {
            Arc::make_mut(&mut self.cached.revisions).insert(path.to_string(), revision);
        }
        let by_source = self.diagnostics.entry(path.to_string()).or_default();
        if diagnostics.is_empty() {
            by_source.remove(&source);
        } else {
            by_source.insert(
                source.clone(),
                RevisionedFact {
                    revision,
                    source,
                    value: Arc::from(diagnostics),
                },
            );
        }
        if by_source.is_empty() {
            self.diagnostics.remove(path);
            Arc::make_mut(&mut self.cached.diagnostics_by_file).remove(path);
        } else {
            let merged: Vec<Diagnostic> = by_source
                .values()
                .flat_map(|fact| fact.value.iter().cloned())
                .collect();
            Arc::make_mut(&mut self.cached.diagnostics_by_file)
                .insert(path.to_string(), Arc::from(merged));
        }
        true
    }

    pub fn set_references(&mut self, name: impl Into<String>, refs: Vec<SymbolRef>) {
        Arc::make_mut(&mut self.cached.references_by_name).insert(name.into(), refs);
    }

    pub fn remove_file(&mut self, path: &str) {
        self.symbols.remove(path);
        self.diagnostics.remove(path);
        Arc::make_mut(&mut self.cached.revisions).remove(path);
        Arc::make_mut(&mut self.cached.symbols_by_file).remove(path);
        Arc::make_mut(&mut self.cached.diagnostics_by_file).remove(path);
        self.rotate_cancellation_token();
    }

    pub fn clear(&mut self) {
        self.symbols.clear();
        self.diagnostics.clear();
        self.cached = WorkspaceSnapshot::default();
        self.rotate_cancellation_token();
    }

    /// O(1) snapshot via `Arc` structural sharing.
    pub fn snapshot(&self) -> WorkspaceSnapshot {
        self.cached.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::SymbolKind;

    #[test]
    fn analysis_host_rejects_stale_revisions_and_merges_tiers() {
        let mut host = AnalysisHost::new();
        host.set_file_revision("src/lib.rs", 5);

        let stale = host.publish_symbols(
            "src/lib.rs",
            4,
            FactSource::TreeSitter,
            vec![Symbol {
                name: "old_fn".into(),
                kind: SymbolKind::Function,
                file: "src/lib.rs".into(),
                line: 1,
                column: 0,
                documentation: None,
            }],
        );
        assert!(!stale);

        assert!(host.publish_symbols(
            "src/lib.rs",
            5,
            FactSource::TreeSitter,
            vec![Symbol {
                name: "fresh_fn".into(),
                kind: SymbolKind::Function,
                file: "src/lib.rs".into(),
                line: 2,
                column: 0,
                documentation: None,
            }],
        ));
        assert!(host.publish_symbols(
            "src/lib.rs",
            5,
            FactSource::Lsp("rust-analyzer".into()),
            vec![Symbol {
                name: "LspType".into(),
                kind: SymbolKind::Struct,
                file: "src/lib.rs".into(),
                line: 10,
                column: 0,
                documentation: None,
            }],
        ));

        let snap = host.snapshot();
        assert_eq!(snap.file_revision("src/lib.rs"), Some(5));
        assert_eq!(snap.symbols("src/lib.rs").len(), 2);
        assert_eq!(snap.workspace_symbols("fresh").len(), 1);
    }

    #[test]
    fn snapshot_is_arc_shared_and_revision_bump_cancels_token() {
        let mut host = AnalysisHost::new();
        host.set_file_revision("a.rs", 1);
        let tok1 = host.cancellation_token();
        assert!(!tok1.is_cancelled());

        let snap_a = host.snapshot();
        let snap_b = host.snapshot();
        assert!(Arc::ptr_eq(&snap_a.revisions, &snap_b.revisions));

        host.set_file_revision("a.rs", 2);
        assert!(tok1.is_cancelled());
        assert!(!host.cancellation_token().is_cancelled());
        assert_eq!(snap_a.file_revision("a.rs"), Some(1));
        assert_eq!(host.snapshot().file_revision("a.rs"), Some(2));
    }
}
