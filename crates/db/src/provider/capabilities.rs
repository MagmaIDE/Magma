//! Capability traits: a session implements only what it genuinely
//! supports.  Absence of a capability is the API — there are no boolean
//! stubs and no meaningless defaults.  Per-resource refinement lives in
//! [`NodeCapabilities`](crate::model::NodeCapabilities); per-operation
//! limits are provider-authored errors.
//!
//! All methods take `&self`: sessions own their synchronization, so a
//! live session is shareable (`Arc`) across threads and commands.

use crate::model::{CatalogNode, NodeId, RecordSet, ResourceDescriptor};

use super::request::{MutationBatch, MutationResult, QueryRequest, ReadRequest, StatementResult};
use crate::catalog::Catalog;

/// Lazy, node-scoped discovery.  `None` addresses the connection root.
/// Node ids are opaque; only the session that minted them interprets them.
pub trait CatalogCapability: Send + Sync {
    fn children(&self, node: Option<&NodeId>) -> Result<Vec<CatalogNode>, String>;
    fn resource_detail(&self, node: &NodeId) -> Result<ResourceDescriptor, String>;
}

/// Generic record access over any resource the session marks readable.
/// Providers decide how filter, sort, projection, and pagination map to
/// their native mechanics; offset paging and cursor paging are both first
/// class.
pub trait RecordReader: Send + Sync {
    fn read(&self, request: &ReadRequest) -> Result<RecordSet, String>;
}

/// Capability-driven mutation.  Providers implement it only where they
/// have real write semantics; unsupported operations fail with
/// provider-authored errors instead of pretending to succeed.
pub trait RecordMutator: Send + Sync {
    fn apply(&self, batch: &MutationBatch) -> Result<MutationResult, String>;
}

/// Provider-language script execution, one result per statement, stopping
/// at the first error.
pub trait QueryExecutor: Send + Sync {
    fn execute(&self, request: &QueryRequest) -> Result<Vec<StatementResult>, String>;
}

/// A whole-schema identifier snapshot for completion: loaded once per
/// session so keystrokes never hit the wire.  The SQL family's snapshot
/// is schemas/tables/columns; other providers supply their own shape or
/// leave the capability absent.
pub trait CompletionSource: Send + Sync {
    fn catalog(&self) -> Result<Catalog, String>;
}
