//! Operational requests and results for the capability traits.

use std::sync::Arc;

use crate::model::{ContinuationToken, DataType, DataValue, NodeId, RecordIdentity};

/// What a read matches on.  `Raw` is the provider-language fragment the
/// user typed — the filter bar is a power tool.  `Predicates` is for
/// generic flows (identity lookups, reference jumps) so they never
/// hand-assemble provider syntax.
#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    None,
    Raw(String),
    Predicates(Vec<Predicate>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Predicate {
    pub field: String,
    pub op: PredicateOp,
    pub value: DataValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PredicateOp {
    Eq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
}

impl Predicate {
    pub fn new(field: impl Into<String>, op: PredicateOp, value: DataValue) -> Self {
        Predicate {
            field: field.into(),
            op,
            value,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortKey {
    pub field: String,
    pub ascending: bool,
}

/// One structured read.  Offset paging (`offset`) and cursor paging
/// (`cursor`) are alternatives; providers honor whichever they support.
#[derive(Debug, Clone)]
pub struct ReadRequest {
    pub resource: NodeId,
    pub filter: Filter,
    pub sort: Vec<SortKey>,
    /// Field names to fetch; empty means all fields.
    pub projection: Vec<String>,
    pub limit: usize,
    pub offset: Option<u64>,
    pub cursor: Option<ContinuationToken>,
}

impl ReadRequest {
    pub fn new(resource: impl Into<NodeId>, limit: usize) -> Self {
        ReadRequest {
            resource: resource.into(),
            filter: Filter::None,
            sort: Vec::new(),
            projection: Vec::new(),
            limit,
            offset: None,
            cursor: None,
        }
    }

    pub fn with_filter(mut self, filter: Filter) -> Self {
        self.filter = filter;
        self
    }

    pub fn with_sort(mut self, sort: impl IntoIterator<Item = SortKey>) -> Self {
        self.sort = sort.into_iter().collect();
        self
    }

    pub fn with_projection(
        mut self,
        projection: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.projection = projection.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_offset(mut self, offset: u64) -> Self {
        self.offset = Some(offset);
        self
    }

    pub fn with_cursor(mut self, token: ContinuationToken) -> Self {
        self.cursor = Some(token);
        self
    }
}

/// One pending write against one resource.  `compare` carries the value
/// the caller last saw, for optimistic concurrency where the provider has
/// a mechanism for it.
#[derive(Debug, Clone, PartialEq)]
pub enum MutationOp {
    Insert {
        values: Vec<(String, DataValue)>,
    },
    Update {
        identity: RecordIdentity,
        field: String,
        value: DataValue,
        compare: Option<DataValue>,
    },
    Delete {
        identity: RecordIdentity,
    },
}

#[derive(Debug, Clone)]
pub struct MutationBatch {
    pub resource: NodeId,
    pub ops: Vec<MutationOp>,
}

impl MutationBatch {
    pub fn new(resource: impl Into<NodeId>) -> Self {
        MutationBatch {
            resource: resource.into(),
            ops: Vec::new(),
        }
    }

    pub fn push(&mut self, op: MutationOp) {
        self.ops.push(op);
    }

    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MutationResult {
    pub applied: usize,
    pub rows_affected: i64,
}

/// Language ids are session-declared; `sql` is the SQL family's.
pub const SQL: &str = "sql";

#[derive(Debug, Clone)]
pub struct QueryRequest {
    /// Must be a language the session declares; executing in any other is
    /// an error, not a fallback.
    pub language: Arc<str>,
    pub text: String,
    pub max_rows: usize,
}

impl QueryRequest {
    pub fn sql(text: impl Into<String>, max_rows: usize) -> Self {
        QueryRequest {
            language: Arc::from(SQL),
            text: text.into(),
            max_rows,
        }
    }

    pub fn in_language(
        language: impl Into<Arc<str>>,
        text: impl Into<String>,
        max_rows: usize,
    ) -> Self {
        QueryRequest {
            language: language.into(),
            text: text.into(),
            max_rows,
        }
    }
}

/// One output column of a statement result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputColumn {
    pub name: String,
    pub data_type: DataType,
}

/// Result of executing one statement.  Rows are bounded by the request's
/// `max_rows`; `truncated` says whether more existed.
#[derive(Debug, Clone, Default)]
pub struct StatementResult {
    pub statement: String,
    pub columns: Vec<OutputColumn>,
    pub rows: Vec<Vec<DataValue>>,
    pub truncated: bool,
    pub rows_affected: i64,
    pub is_query: bool,
    pub elapsed_ms: u64,
}
