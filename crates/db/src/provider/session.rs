//! The session handle: one live connection's capability object graph.
//! Kernel and UI hold this — never a concrete provider type, never a
//! god-trait.  Each capability is present only when the provider
//! genuinely implements it.

use std::sync::Arc;

use super::capabilities::{
    CatalogCapability, CompletionSource, QueryExecutor, RecordMutator, RecordReader,
};
use super::language::LanguageDescriptor;

/// The typed capabilities one session exposes.  An `Option` that is
/// `None` means unsupported — callers branch on presence, and every
/// present capability is backed by a real implementation.
#[derive(Clone)]
pub struct CapabilitySet {
    pub catalog: Option<Arc<dyn CatalogCapability>>,
    pub reader: Option<Arc<dyn RecordReader>>,
    pub mutator: Option<Arc<dyn RecordMutator>>,
    pub executor: Option<Arc<dyn QueryExecutor>>,
    pub completion: Option<Arc<dyn CompletionSource>>,
    pub languages: Vec<LanguageDescriptor>,
}

pub struct SessionHandle {
    label: String,
    interrupt: Box<dyn Fn() + Send + Sync>,
    capabilities: CapabilitySet,
}

impl SessionHandle {
    pub fn new(
        label: impl Into<String>,
        interrupt: Box<dyn Fn() + Send + Sync>,
        capabilities: CapabilitySet,
    ) -> Self {
        SessionHandle {
            label: label.into(),
            interrupt,
            capabilities,
        }
    }

    /// "PostgreSQL 16.2" style label for the status line.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Cancel the running statement.  Must never wait behind the query it
    /// is cancelling.
    pub fn interrupt(&self) {
        (self.interrupt)();
    }

    pub fn capabilities(&self) -> &CapabilitySet {
        &self.capabilities
    }
}
