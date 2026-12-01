//! Revisioned immutable workspace analysis snapshots and fact provenance.

use std::collections::HashMap;
use std::sync::Arc;

use crate::provider::{Diagnostic, Symbol};
use crate::symbol_index::SymbolRef;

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

/// Concrete `Arc`-backed immutable snapshot built from revision-tagged facts.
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
/// and inspections, and publishes cheap immutable [`WorkspaceSnapshot`]s.
#[derive(Debug, Default)]
pub struct AnalysisHost {
    revisions: HashMap<String, u64>,
    symbols: FactMap<Symbol>,
    diagnostics: FactMap<Diagnostic>,
    references: HashMap<String, Vec<SymbolRef>>,
}

impl AnalysisHost {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record the latest known revision for `path`.
    pub fn set_file_revision(&mut self, path: &str, revision: u64) {
        let entry = self.revisions.entry(path.to_string()).or_insert(0);
        if revision > *entry {
            *entry = revision;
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
        if let Some(&current) = self.revisions.get(path)
            && revision < current
        {
            return false;
        }
        self.set_file_revision(path, revision);
        self.symbols.entry(path.to_string()).or_default().insert(
            source.clone(),
            RevisionedFact {
                revision,
                source,
                value: Arc::from(symbols),
            },
        );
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
        if let Some(&current) = self.revisions.get(path)
            && revision < current
        {
            return false;
        }
        self.set_file_revision(path, revision);
        self.diagnostics
            .entry(path.to_string())
            .or_default()
            .insert(
                source.clone(),
                RevisionedFact {
                    revision,
                    source,
                    value: Arc::from(diagnostics),
                },
            );
        true
    }

    pub fn set_references(&mut self, name: impl Into<String>, refs: Vec<SymbolRef>) {
        self.references.insert(name.into(), refs);
    }

    pub fn snapshot(&self) -> WorkspaceSnapshot {
        let symbols_by_file = self
            .symbols
            .iter()
            .map(|(path, by_source)| {
                let merged: Vec<Symbol> = by_source
                    .values()
                    .flat_map(|fact| fact.value.iter().cloned())
                    .collect();
                (path.clone(), Arc::from(merged))
            })
            .collect();

        let diagnostics_by_file = self
            .diagnostics
            .iter()
            .map(|(path, by_source)| {
                let merged: Vec<Diagnostic> = by_source
                    .values()
                    .flat_map(|fact| fact.value.iter().cloned())
                    .collect();
                (path.clone(), Arc::from(merged))
            })
            .collect();

        WorkspaceSnapshot {
            revisions: Arc::new(self.revisions.clone()),
            symbols_by_file: Arc::new(symbols_by_file),
            references_by_name: Arc::new(self.references.clone()),
            diagnostics_by_file: Arc::new(diagnostics_by_file),
        }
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
}
