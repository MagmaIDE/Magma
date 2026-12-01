//! Background work landing on the foreground.

use std::sync::Arc;

use db::model::{CatalogNode, RecordSet, ResourceDescriptor};
use db::provider::{MutationResult, SessionHandle, StatementResult};

/// Slow database work finishing off the foreground thread.  Every variant
/// carries the identity the foreground needs to apply it safely (stale
/// results for removed sources or superseded jobs drop on the floor).
/// Manual Clone: session handles are shared by Arc.
#[derive(Clone)]
pub enum DbEvent {
    /// A connect attempt finished; `error` carries the failure.
    Connected {
        source_id: u64,
        session: Option<Arc<SessionHandle>>,
        error: Option<String>,
    },
    /// One tree node's children finished loading.
    Introspected {
        source_id: u64,
        path: String,
        children: Result<Vec<CatalogNode>, String>,
    },
    /// A resource's structure finished loading for its record tab.
    ResourceDetail {
        tab_id: u64,
        detail: Result<ResourceDescriptor, String>,
    },
    /// A fetched record page landed for its tab.
    PageDone {
        job: u64,
        tab_id: u64,
        page: Result<RecordSet, String>,
    },
    /// A script finished against a tab; several outcomes, one per statement.
    QueryDone {
        job: u64,
        tab_id: u64,
        results: Result<Vec<StatementResult>, String>,
    },
    /// Staged grid mutations applied (or refused).
    EditsApplied {
        tab_id: u64,
        result: Result<MutationResult, String>,
    },
    /// A connection-form probe finished; `token` matches the open form.
    TestDone {
        token: u64,
        result: Result<String, String>,
    },
    /// A source's completion catalog finished loading.
    Catalog {
        source_id: u64,
        catalog: Result<db::Catalog, String>,
    },
}

impl std::fmt::Debug for DbEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DbEvent::Connected {
                source_id, error, ..
            } => {
                write!(f, "DbEvent::Connected({source_id}, error={error:?})")
            }
            DbEvent::Introspected {
                source_id, path, ..
            } => {
                write!(f, "DbEvent::Introspected({source_id}, {path})")
            }
            DbEvent::ResourceDetail { tab_id, .. } => {
                write!(f, "DbEvent::ResourceDetail(tab={tab_id})")
            }
            DbEvent::PageDone { job, tab_id, .. } => {
                write!(f, "DbEvent::PageDone(job={job}, tab={tab_id})")
            }
            DbEvent::QueryDone { job, tab_id, .. } => {
                write!(f, "DbEvent::QueryDone(job={job}, tab={tab_id})")
            }
            DbEvent::EditsApplied { tab_id, .. } => {
                write!(f, "DbEvent::EditsApplied(tab={tab_id})")
            }
            DbEvent::TestDone { token, .. } => write!(f, "DbEvent::TestDone({token})"),
            DbEvent::Catalog { source_id, .. } => write!(f, "DbEvent::Catalog({source_id})"),
        }
    }
}
