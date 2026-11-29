//! The SQL-family adapter: the capability traits over the existing
//! relational engines.  Node ids are engine tree keys (`NodeRef::key`
//! format); only this adapter parses them, so nothing outside learns the
//! path syntax.

use std::sync::Arc;

use super::capabilities::{CatalogCapability, QueryExecutor, RecordMutator, RecordReader};
use super::request::{
    Filter, MutationBatch, MutationOp, MutationResult, Predicate, PredicateOp, QueryRequest,
    ReadRequest, SQL, SortKey, StatementResult,
};
use super::sql_nodes::{child_node, field_descriptor};
use super::sql_values::{literal, statement_result, typed};
use crate::edit::{TableRef, quote_table};
use crate::engine::{DbEngine, NodeRef};
use crate::model::{
    ContinuationToken, FieldDescriptor, IndexInfo, NodeId, NodeKind, PageWindow, RecordIdentity,
    RecordRow, RecordSet, RelationMeta, ResourceDescriptor,
};
use crate::{Connection, Dialect, TableKind};

/// Wrap a live SQL connection in the capability surface.
pub fn sql_session(conn: Connection) -> SqlSession {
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

    pub fn dialect(&self) -> Dialect {
        self.conn.dialect()
    }

    pub fn server_label(&self) -> String {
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
    fn children(
        &mut self,
        node: Option<&NodeId>,
    ) -> Result<Vec<crate::model::CatalogNode>, String> {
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

    fn resource_detail(&mut self, node: &NodeId) -> Result<ResourceDescriptor, String> {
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
        for fk in detail.foreign_keys {
            descriptor = descriptor.with_relation(RelationMeta {
                name: fk.name,
                fields: fk.columns,
                target: format!("{}.{}", fk.ref_schema, fk.ref_table),
                target_fields: fk.ref_columns,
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
    fn read(&mut self, request: &ReadRequest) -> Result<RecordSet, String> {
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
        Ok(RecordSet {
            fields,
            rows: rows
                .into_iter()
                .map(|row| RecordRow::new(row.into_iter().map(typed).collect()))
                .collect(),
            window: PageWindow { start: offset },
            truncated: has_more,
            continuation,
        })
    }
}

impl RecordMutator for SqlSession {
    fn apply(&mut self, batch: &MutationBatch) -> Result<MutationResult, String> {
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
    fn execute(&mut self, request: &QueryRequest) -> Result<Vec<StatementResult>, String> {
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

fn parse_offset(token: &ContinuationToken) -> Option<u64> {
    token.as_str().strip_prefix("offset:")?.parse().ok()
}

fn identity_predicates(
    dialect: &Dialect,
    identity: &RecordIdentity,
) -> Result<Vec<String>, String> {
    if identity.is_empty() {
        return Err("record has no identity; rows cannot be targeted safely".to_string());
    }
    Ok(identity
        .iter()
        .map(|(field, value)| dialect.null_safe_eq(field, &literal(dialect, value)))
        .collect())
}

/// The SELECT behind one read page: projection, target, filter, sort,
/// positional window.  `fetch` is the row cap placed in the LIMIT clause —
/// callers fetch one beyond the requested page.
fn build_read_sql(dialect: Dialect, node: &NodeRef, request: &ReadRequest, fetch: usize) -> String {
    let NodeRef::Table {
        database,
        schema,
        name,
        is_view: _,
    } = node
    else {
        unreachable!("callers verify the node is a table");
    };
    let target = quote_table(
        &TableRef {
            database: database.clone(),
            schema: schema.clone(),
            name: name.clone(),
        },
        dialect,
    );
    let projection = if request.projection.is_empty() {
        "*".to_string()
    } else {
        request
            .projection
            .iter()
            .map(|f| dialect.quote_ident(f))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut sql = format!("SELECT {projection} FROM {target}");
    match &request.filter {
        Filter::None => {}
        Filter::Raw(text) => {
            let t = text.trim();
            if !t.is_empty() {
                sql.push_str(&format!(" WHERE ({t})"));
            }
        }
        Filter::Predicates(preds) if !preds.is_empty() => {
            let parts: Vec<String> = preds.iter().map(|p| predicate_sql(dialect, p)).collect();
            sql.push_str(&format!(" WHERE {}", parts.join(" AND ")));
        }
        Filter::Predicates(_) => {}
    }
    if !request.sort.is_empty() {
        let keys: Vec<String> = request
            .sort
            .iter()
            .map(|SortKey { field, ascending }| {
                format!(
                    "{} {}",
                    dialect.quote_ident(field),
                    if *ascending { "ASC" } else { "DESC" }
                )
            })
            .collect();
        sql.push_str(&format!(" ORDER BY {}", keys.join(", ")));
    }
    let offset = request
        .offset
        .or_else(|| request.cursor.as_ref().and_then(parse_offset))
        .unwrap_or(0);
    sql.push_str(&format!(" LIMIT {fetch} OFFSET {}", offset));
    sql
}

fn predicate_sql(dialect: Dialect, p: &Predicate) -> String {
    let quoted = dialect.quote_ident(&p.field);
    if p.value.is_null() {
        return match p.op {
            PredicateOp::Eq => format!("{quoted} IS NULL"),
            PredicateOp::NotEq => format!("{quoted} IS NOT NULL"),
            _ => format!("{quoted} = NULL"),
        };
    }
    let lit = literal(&dialect, &p.value);
    match p.op {
        PredicateOp::Eq => format!("{quoted} = {lit}"),
        PredicateOp::NotEq => format!("{quoted} <> {lit}"),
        PredicateOp::Lt => format!("{quoted} < {lit}"),
        PredicateOp::LtEq => format!("{quoted} <= {lit}"),
        PredicateOp::Gt => format!("{quoted} > {lit}"),
        PredicateOp::GtEq => format!("{quoted} >= {lit}"),
    }
}
