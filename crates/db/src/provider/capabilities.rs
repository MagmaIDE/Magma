//! Capability traits: a session implements only what it genuinely
//! supports.  Absence of a capability is the API — there are no boolean
//! stubs and no meaningless defaults.  Per-resource refinement lives in
//! [`NodeCapabilities`](crate::model::NodeCapabilities); per-operation
//! limits are provider-authored errors.

use crate::model::{CatalogNode, NodeId, RecordSet, ResourceDescriptor};

use super::request::{MutationBatch, MutationResult, QueryRequest, ReadRequest, StatementResult};

/// Lazy, node-scoped discovery.  `None` addresses the connection root.
/// Node ids are opaque; only the session that minted them interprets them.
pub trait CatalogCapability: Send {
    fn children(&mut self, node: Option<&NodeId>) -> Result<Vec<CatalogNode>, String>;
    fn resource_detail(&mut self, node: &NodeId) -> Result<ResourceDescriptor, String>;
}

/// Generic record access over any resource the session marks readable.
/// Providers decide how filter, sort, projection, and pagination map to
/// their native mechanics; offset paging and cursor paging are both first
/// class.
pub trait RecordReader: Send {
    fn read(&mut self, request: &ReadRequest) -> Result<RecordSet, String>;
}

/// Capability-driven mutation.  Providers implement it only where they
/// have real write semantics; unsupported operations fail with
/// provider-authored errors instead of pretending to succeed.
pub trait RecordMutator: Send {
    fn apply(&mut self, batch: &MutationBatch) -> Result<MutationResult, String>;
}

/// Provider-language script execution, one result per statement, stopping
/// at the first error.
pub trait QueryExecutor: Send {
    fn execute(&mut self, request: &QueryRequest) -> Result<Vec<StatementResult>, String>;
}
