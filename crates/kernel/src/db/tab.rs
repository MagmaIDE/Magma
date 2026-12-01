//! Open data tabs: record browsers and query results with staged edits.

use db::model::{DataValue, NodeId, RecordSet, ResourceDescriptor, ViewMode};
use db::provider::{Filter, Predicate, StatementResult};

/// Grid edits staged against the fetched page, addressed by row/column so
/// the UI keeps its addressing while Apply resolves identities from the
/// page itself.  `cells` rows at `row_count()` mark the staged insert.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StagedEdits {
    /// (row, field index, new value).  Rows at or past the fetched count
    /// belong to the staged insert row.
    pub cells: Vec<(usize, usize, DataValue)>,
    /// Rows marked for deletion.
    pub deletes: Vec<usize>,
    /// A new row is being composed.
    pub insert_row: bool,
}

impl StagedEdits {
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty() && self.deletes.is_empty() && !self.insert_row
    }

    pub fn update_count(&self) -> usize {
        self.cells.len()
    }

    pub fn delete_count(&self) -> usize {
        self.deletes.len()
    }

    pub fn insert_count(&self) -> usize {
        usize::from(self.insert_row)
    }

    /// Drop every staged change touching one row (revert row).
    pub fn revert_row(&mut self, row: usize, fetched_rows: usize) {
        self.cells.retain(|(r, _, _)| *r != row);
        self.deletes.retain(|r| *r != row);
        if row >= fetched_rows {
            // The insert row itself: reverting removes it.
            self.cells.retain(|(r, _, _)| *r < fetched_rows);
            self.insert_row = false;
        }
    }

    pub fn clear(&mut self) {
        self.cells.clear();
        self.deletes.clear();
        self.insert_row = false;
    }
}

/// One open tab in the results area: a record browser or a query result.
#[derive(Debug, Clone)]
pub struct DataTab {
    pub id: u64,
    pub source_id: u64,
    pub kind: DataTabKind,
    /// One outcome per executed statement; query tabs show `active_result`.
    pub results: Vec<StatementResult>,
    pub active_result: usize,
    /// The fetched page of a record browser tab.
    pub record_set: Option<RecordSet>,
    pub title: String,
    /// Record-browser paging/sorting/filtering; query tabs ignore these.
    pub page: usize,
    /// Sort as (field name, ascending) — names survive column reordering.
    pub sort: Option<(String, bool)>,
    pub filter: Filter,
    /// Grid edits staged against the fetched page.
    pub staged: StagedEdits,
    /// Grid cell selection for copy: (row, column).
    pub selected: Option<(usize, usize)>,
    /// A script is running against this tab; late results with stale jobs drop.
    pub busy: bool,
    pub job: u64,
    /// Last error surfaced for this tab (query or edit).
    pub error: Option<String>,
    /// True when a record tab displays its structure (fields, identity,
    /// relations) instead of its rows.
    pub structure: bool,
    /// Active presentation mode (table, document, kv, json, hex).
    pub view_mode: ViewMode,
    /// True when the lossless value viewer drawer is open for the selected cell.
    pub viewer_open: bool,
}

#[derive(Debug, Clone)]
pub enum DataTabKind {
    /// A record browser: lazy page fetches plus editable rows when the
    /// resource's descriptor carries identity.
    Table {
        resource: NodeId,
        detail: Option<ResourceDescriptor>,
    },
    /// A query console run: read-only results.
    Query,
}

impl DataTab {
    pub fn detail(&self) -> Option<&ResourceDescriptor> {
        match &self.kind {
            DataTabKind::Table { detail, .. } => detail.as_ref(),
            DataTabKind::Query => None,
        }
    }

    pub fn resource(&self) -> Option<&NodeId> {
        match &self.kind {
            DataTabKind::Table { resource, .. } => Some(resource),
            DataTabKind::Query => None,
        }
    }

    /// The active statement result, if any.
    pub fn result(&self) -> Option<&StatementResult> {
        self.results.get(self.active_result)
    }

    /// The fetched page of a record-browser tab.
    pub fn records(&self) -> Option<&RecordSet> {
        self.record_set.as_ref()
    }

    pub fn is_editable(&self) -> bool {
        match &self.kind {
            DataTabKind::Table { detail, .. } => detail
                .as_ref()
                .is_some_and(|d| !d.identity.is_empty() && d.kind == db::model::NodeKind::Table),
            DataTabKind::Query => false,
        }
    }

    /// Editability is also gated per fetch: without identity on the rows,
    /// staged updates and deletes cannot target anything.
    pub fn row_identity(&self, row: usize) -> Option<db::model::RecordIdentity> {
        self.records()?
            .rows
            .get(row)?
            .identity
            .clone()
            .filter(|i| !i.is_empty())
    }

    /// Structured predicates for this tab's filter, if any.
    pub fn predicates(&self) -> &[Predicate] {
        match &self.filter {
            Filter::Predicates(predicates) => predicates,
            _ => &[],
        }
    }
}
