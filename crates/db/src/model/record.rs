//! Records and record sets: tabular results, document results, and
//! partially structured records share one shape.  No assumption that a
//! result has a stable primary key, a rectangular schema, or offset
//! pagination — those are per-provider facts carried in the data.

use std::sync::Arc;

use super::datatype::DataType;
use super::value::DataValue;

/// One field of a record.  `identity` marks identity-bearing fields (PK
/// parts, `_id`, the Redis key); `generated` marks provider-generated
/// values (auto increment, server defaults) so insert flows skip them
/// without SQL vocabulary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldDescriptor {
    pub name: String,
    pub data_type: DataType,
    pub identity: bool,
    pub generated: bool,
    /// Provider-syntax default expression, when the provider reports one.
    pub default: Option<String>,
}

impl FieldDescriptor {
    pub fn new(name: impl Into<String>, data_type: DataType) -> Self {
        FieldDescriptor {
            name: name.into(),
            data_type,
            identity: false,
            generated: false,
            default: None,
        }
    }

    pub fn identity(mut self) -> Self {
        self.identity = true;
        self
    }

    pub fn generated(mut self) -> Self {
        self.generated = true;
        self
    }

    pub fn with_default(mut self, expr: impl Into<String>) -> Self {
        self.default = Some(expr.into());
        self
    }
}

/// Identity of one record: ordered named parts.  Covers single-field ids
/// (`_id`, Redis keys, `_id` in Elasticsearch), composite keys, and — as
/// the empty identity — providers without stable identities.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecordIdentity {
    parts: Vec<(String, DataValue)>,
}

impl RecordIdentity {
    pub fn from_parts<I: IntoIterator<Item = (String, DataValue)>>(parts: I) -> Self {
        RecordIdentity {
            parts: parts.into_iter().collect(),
        }
    }

    pub fn single(field: impl Into<String>, value: DataValue) -> Self {
        RecordIdentity {
            parts: vec![(field.into(), value)],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub fn len(&self) -> usize {
        self.parts.len()
    }

    pub fn get(&self, field: &str) -> Option<&DataValue> {
        self.parts.iter().find(|(k, _)| k == field).map(|(_, v)| v)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &DataValue)> {
        self.parts.iter().map(|(k, v)| (k.as_str(), v))
    }
}

/// Opaque, provider-encoded cursor.  Only the provider that minted a token
/// may interpret it; everyone else passes it back verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuationToken(Arc<str>);

impl ContinuationToken {
    pub fn new(token: impl Into<Arc<str>>) -> Self {
        ContinuationToken(token.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for ContinuationToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Which rows of the full result this set holds: `start` is the index of
/// `rows[0]`, `end(len)` the exclusive end.  Keyset/cursor providers that
/// cannot count rows leave `start` at 0 and say so via the continuation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PageWindow {
    pub start: u64,
}

impl PageWindow {
    pub fn end(&self, len: usize) -> u64 {
        self.start + len as u64
    }
}

#[derive(Debug, Clone)]
pub struct RecordSet {
    pub fields: Arc<[FieldDescriptor]>,
    pub rows: Vec<RecordRow>,
    pub window: PageWindow,
    /// More rows existed beyond the requested limit.
    pub truncated: bool,
    /// Provider cursor to fetch the next page; absent when the provider
    /// pages by offset or the result is complete.
    pub continuation: Option<ContinuationToken>,
}

impl Default for RecordSet {
    fn default() -> Self {
        RecordSet {
            fields: Arc::from(Vec::new()),
            rows: Vec::new(),
            window: PageWindow::default(),
            truncated: false,
            continuation: None,
        }
    }
}

/// One record.  Identity is per-row: rectangular SQL rows carry none
/// (cheap `Option`), document stores carry one each.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordRow {
    pub identity: Option<RecordIdentity>,
    pub values: Vec<DataValue>,
}

impl RecordRow {
    pub fn new(values: Vec<DataValue>) -> Self {
        RecordRow {
            identity: None,
            values,
        }
    }

    pub fn with_identity(identity: RecordIdentity, values: Vec<DataValue>) -> Self {
        RecordRow {
            identity: Some(identity),
            values,
        }
    }
}

impl RecordSet {
    pub fn rectangular(fields: Arc<[FieldDescriptor]>, rows: Vec<Vec<DataValue>>) -> Self {
        RecordSet {
            fields,
            rows: rows.into_iter().map(RecordRow::new).collect(),
            ..RecordSet::default()
        }
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn column_count(&self) -> usize {
        self.fields.len()
    }

    /// Case-insensitive field lookup — providers differ on case and the
    /// grid should not care.
    pub fn field_index(&self, name: &str) -> Option<usize> {
        self.fields
            .iter()
            .position(|f| f.name.eq_ignore_ascii_case(name))
    }
}
