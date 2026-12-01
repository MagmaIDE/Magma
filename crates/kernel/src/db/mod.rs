//! Database tool state: the introspection cache, open data tabs, and the
//! event vocabulary the background pool delivers.  Slow work (connect,
//! node introspection, scripts, edits) runs on the background pool and
//! lands here through [`DbEvent`].

mod catalog_load;
mod events;
mod source;
mod state;
mod tab;
mod tree;

pub(crate) use catalog_load::dispatch as dispatch_catalog;
pub use events::DbEvent;
pub use source::SourceEntry;
pub use state::{DbState, StagedEdits};
pub use tab::{DataTab, DataTabKind};
pub use tree::{IntrospectTree, NodeState, NodeStatus};

/// Rows fetched per record page before the result is flagged truncated.
pub const FETCH_LIMIT: usize = 200;

/// The provider registry kernel commands and the UI read.  One static
/// instance; providers register at startup.
pub fn registry() -> &'static db::provider::ProviderRegistry {
    db::provider::sql_registry()
}
