//! The SQL-family adapter: the capability traits over the existing
//! relational engines.  Node ids are engine tree keys (`NodeRef::key`
//! format); only this adapter parses them, so nothing outside learns the
//! path syntax.

use std::sync::Arc;

use super::capabilities::{CatalogCapability, QueryExecutor, RecordMutator, RecordReader};
use super::request::{
    MutationBatch, MutationOp, MutationResult, QueryRequest, ReadRequest, SQL, StatementResult,
};
use super::sql_nodes::{child_node, field_descriptor};
use super::sql_read::{build_read_sql, identity_predicates, parse_offset};
use super::sql_values::{literal, statement_result, typed};
use crate::edit::{TableRef, quote_table};
use crate::engine::{DbEngine, NodeRef};
use crate::model::{
    ContinuationToken, DataValue, FieldDescriptor, IndexInfo, NodeId, NodeKind, PageWindow,
    RecordIdentity, RecordRow, RecordSet, RelationMeta, ResourceDescriptor,
};
use crate::{Connection, TableKind};

/// Wrap a live SQL connection in the capability surface.
pub(crate) fn sql_session(conn: Connection) -> SqlSession {
    SqlSession { conn }
}

pub struct SqlSession {
    conn: Connection,
}

impl SqlSession {
    /// The languages this session executes.  The SQL family speaks SQL.
    pub fn languages(&self) -> &'static [super::language::LanguageDescriptor] {
        &[super::language::SQL_LANGUAGE]
    }

    pub(crate) fn server_label(&self) -> String {
        self.conn.server_label()
    }

    fn engine<R>(&self, f: impl FnOnce(&mut dyn DbEngine) -> R) -> R {
        self.conn.with_engine(f)
    }

    fn node_ref(&self, node: Option<&NodeId>) -> Result<NodeRef, String> {
        match node {
            None => Ok(NodeRef::Root),
            Some(id) => NodeRef::parse(id.as_str()).ok_or_else(|| format!("unknown node {id}")),
        }
    }

    fn table_node_ref(&self, resource: &NodeId) -> Result<NodeRef, String> {
        let node = self.node_ref(Some(resource))?;
        if !matches!(node, NodeRef::Table { .. }) {
            return Err(format!("{resource} is not a record resource"));
        }
        Ok(node)
    }
}

impl CatalogCapability for SqlSession {
    fn children(&self, node: Option<&NodeId>) -> Result<Vec<crate::model::CatalogNode>, String> {
        // Column/index/foreign-key ids below a table are minted by the
        // tree translation and have no tree expansion of their own.
        if let Some(id) = node
            && NodeRef::parse(id.as_str()).is_none()
        {
            return Ok(Vec::new());
        }
        let node_ref = self.node_ref(node)?;
        let children = self.engine(|e| e.introspect(&node_ref))?;
        let parent_key = node_ref.key();
        Ok(children
            .into_iter()
            .filter_map(|child| child_node(&parent_key, child))
            .collect())
    }

    fn resource_detail(&self, node: &NodeId) -> Result<ResourceDescriptor, String> {
        let node_ref = self.table_node_ref(node)?;
        let detail = self.engine(|e| e.table_detail(&node_ref))?;
        let kind = match detail.kind {
            TableKind::Table => NodeKind::Table,
            TableKind::View => NodeKind::View,
            TableKind::MaterializedView => NodeKind::MaterializedView,
        };
        let fields: Vec<FieldDescriptor> = detail.columns.iter().map(field_descriptor).collect();
        let mut descriptor = ResourceDescriptor::new(node.clone(), kind)
            .with_fields(fields)
            .with_identity(detail.primary_key.clone());
        let NodeRef::Table { database, .. } = &node_ref else {
            unreachable!("table_node_ref guarantees a table");
        };
        for fk in detail.foreign_keys {
            // The adapter mints the target node in its own id space so
            // generic flows (reference jumps) can read the related
            // records without knowing the id syntax.
            let target_node = NodeId::new(format!(
                "/{database}/{}/tables/{}",
                fk.ref_schema, fk.ref_table
            ));
            descriptor = descriptor.with_relation(RelationMeta {
                name: fk.name,
                fields: fk.columns,
                target: format!("{}.{}", fk.ref_schema, fk.ref_table),
                target_fields: fk.ref_columns,
                target_node: Some(target_node),
            });
        }
        for idx in detail.indexes {
            descriptor = descriptor.with_index(IndexInfo {
                name: idx.name,
                unique: idx.unique,
                fields: idx.columns,
            });
        }
        Ok(descriptor)
    }
}

impl RecordReader for SqlSession {
    fn read(&self, request: &ReadRequest) -> Result<RecordSet, String> {
        let node_ref = self.table_node_ref(&request.resource)?;
        let dialect = self.engine(|e| e.dialect());
        // Fetch one row beyond the page so the adapter can mint an honest
        // continuation: a bare LIMIT hides whether more rows exist.
        let fetch = request.limit.saturating_add(1);
        let sql = build_read_sql(dialect, &node_ref, request, fetch);
        let outcome = self
            .engine(|e| e.execute_script(&sql, fetch))?
            .into_iter()
            .next()
            .ok_or_else(|| "the read produced no result".to_string())?;
        let detail = self.engine(|e| e.table_detail(&node_ref))?;
        let fields: Arc<[FieldDescriptor]> = Arc::from(
            detail
                .columns
                .iter()
                .map(field_descriptor)
                .collect::<Vec<_>>(),
        );
        // A projection must describe the rows it returns: reorder and
        // narrow the field list to exactly what was fetched.
        let fields: Arc<[FieldDescriptor]> = if request.projection.is_empty() {
            fields
        } else {
            Arc::from(
                request
                    .projection
                    .iter()
                    .map(|name| {
                        fields
                            .iter()
                            .find(|f| f.name.eq_ignore_ascii_case(name))
                            .cloned()
                            .ok_or_else(|| format!("no such field: {name}"))
                    })
                    .collect::<Result<Vec<_>, String>>()?,
            )
        };
        let offset = request
            .offset
            .or_else(|| request.cursor.as_ref().and_then(parse_offset))
            .unwrap_or(0);
        let mut rows = outcome.rows;
        let has_more = rows.len() > request.limit;
        rows.truncate(request.limit);
        let continuation = has_more
            .then(|| ContinuationToken::new(format!("offset:{}", offset + rows.len() as u64)));
        // Identity-bearing rows carry their identity so generic flows can
        // address them; identity-less resources (views, keyless tables)
        // stay readable but not editable.
        let identity_indices: Vec<usize> = fields
            .iter()
            .enumerate()
            .filter(|(_, f)| f.identity)
            .map(|(i, _)| i)
            .collect();
        Ok(RecordSet {
            fields: fields.clone(),
            rows: rows
                .into_iter()
                .map(|row| {
                    let values: Vec<DataValue> = row.into_iter().map(typed).collect();
                    let identity = (!identity_indices.is_empty())
                        .then(|| {
                            RecordIdentity::from_parts(identity_indices.iter().filter_map(|&i| {
                                values.get(i).cloned().map(|v| (fields[i].name.clone(), v))
                            }))
                        })
                        .filter(|i| !i.is_empty());
                    RecordRow { identity, values }
                })
                .collect(),
            window: PageWindow { start: offset },
            truncated: has_more,
            continuation,
        })
    }
}

impl RecordMutator for SqlSession {
    fn apply(&self, batch: &MutationBatch) -> Result<MutationResult, String> {
        let node_ref = self.table_node_ref(&batch.resource)?;
        let NodeRef::Table {
            database,
            schema,
            name,
            is_view,
        } = &node_ref
        else {
            unreachable!("table_node_ref guarantees a table");
        };
        if *is_view {
            return Err(format!("{} is read-only", batch.resource));
        }
        let dialect = self.engine(|e| e.dialect());
        let target = quote_table(
            &TableRef {
                database: database.clone(),
                schema: schema.clone(),
                name: name.clone(),
            },
            dialect,
        );
        let mut statements = Vec::with_capacity(batch.ops.len());
        let mut zero_ok = Vec::with_capacity(batch.ops.len());
        for op in &batch.ops {
            match op {
                MutationOp::Insert { values } => {
                    if values.is_empty() {
                        statements.push(format!("INSERT INTO {target} DEFAULT VALUES"));
                    } else {
                        let cols: Vec<String> =
                            values.iter().map(|(f, _)| dialect.quote_ident(f)).collect();
                        let lits: Vec<String> =
                            values.iter().map(|(_, v)| literal(&dialect, v)).collect();
                        statements.push(format!(
                            "INSERT INTO {target} ({}) VALUES ({})",
                            cols.join(", "),
                            lits.join(", ")
                        ));
                    }
                    zero_ok.push(true);
                }
                MutationOp::Update {
                    identity,
                    field,
                    value,
                    compare,
                } => {
                    let mut predicate = identity_predicates(&dialect, identity)?;
                    if let Some(original) = compare {
                        predicate.push(dialect.null_safe_eq(field, &literal(&dialect, original)));
                    }
                    statements.push(format!(
                        "UPDATE {target} SET {} = {} WHERE {}",
                        dialect.quote_ident(field),
                        literal(&dialect, value),
                        predicate.join(" AND "),
                    ));
                    zero_ok.push(false);
                }
                MutationOp::Delete { identity } => {
                    let predicate = identity_predicates(&dialect, identity)?;
                    statements.push(format!(
                        "DELETE FROM {target} WHERE {}",
                        predicate.join(" AND ")
                    ));
                    zero_ok.push(false);
                }
            }
        }
        let result = self.engine(|e| e.run_edit_batch(&statements, &zero_ok))?;
        Ok(MutationResult {
            applied: result.statements_run,
            rows_affected: result.rows_affected,
        })
    }
}

impl QueryExecutor for SqlSession {
    fn execute(&self, request: &QueryRequest) -> Result<Vec<StatementResult>, String> {
        if request.language.as_ref() != SQL {
            return Err(format!(
                "this session executes {SQL}, not {}",
                request.language
            ));
        }
        let outcomes = self.engine(|e| e.execute_script(&request.text, request.max_rows))?;
        Ok(outcomes.into_iter().map(statement_result).collect())
    }
}

impl SqlSession {
    /// Promote the session to the shareable handle kernel and UI hold:
    /// one label, one lock-free interrupt, and the capability object
    /// graph, all behind `Arc`s.
    pub fn into_handle(self) -> super::session::SessionHandle {
        let session = Arc::new(self);
        let label = session.server_label();
        let interrupt_session = Arc::clone(&session);
        super::session::SessionHandle::new(
            label,
            Box::new(move || interrupt_session.conn.interrupt()),
            super::session::CapabilitySet {
                catalog: Some(Arc::new(CatalogCap(Arc::clone(&session)))),
                reader: Some(Arc::new(ReaderCap(Arc::clone(&session)))),
                mutator: Some(Arc::new(MutatorCap(Arc::clone(&session)))),
                executor: Some(Arc::new(ExecutorCap(Arc::clone(&session)))),
                completion: Some(Arc::new(CompletionCap(Arc::clone(&session)))),
                languages: session.languages().to_vec(),
            },
        )
    }
}

/// Each capability object is a thin delegator over the shared session —
/// dynamic dispatch only at this provider boundary.
struct CatalogCap(Arc<SqlSession>);
impl CatalogCapability for CatalogCap {
    fn children(&self, node: Option<&NodeId>) -> Result<Vec<crate::model::CatalogNode>, String> {
        self.0.children(node)
    }
    fn resource_detail(&self, node: &NodeId) -> Result<ResourceDescriptor, String> {
        self.0.resource_detail(node)
    }
}

struct ReaderCap(Arc<SqlSession>);
impl RecordReader for ReaderCap {
    fn read(&self, request: &ReadRequest) -> Result<RecordSet, String> {
        self.0.read(request)
    }
}

struct MutatorCap(Arc<SqlSession>);
impl RecordMutator for MutatorCap {
    fn apply(&self, batch: &MutationBatch) -> Result<MutationResult, String> {
        self.0.apply(batch)
    }
}

struct ExecutorCap(Arc<SqlSession>);
impl QueryExecutor for ExecutorCap {
    fn execute(&self, request: &QueryRequest) -> Result<Vec<StatementResult>, String> {
        self.0.execute(request)
    }
}

struct CompletionCap(Arc<SqlSession>);
impl super::capabilities::CompletionSource for CompletionCap {
    fn catalog(&self) -> Result<crate::catalog::Catalog, String> {
        self.0.engine(|e| e.catalog())
    }
}
