//! Read-SQL generation for the SQL adapter: the SELECT behind one page,
//! structured predicates, and the adapter's own continuation tokens.

use super::request::{Filter, Predicate, PredicateOp, ReadRequest, SortKey};
use crate::Dialect;
use crate::edit::{TableRef, quote_table};
use crate::engine::NodeRef;
use crate::model::ContinuationToken;

use super::sql_values::literal;
use crate::model::RecordIdentity;

pub(super) fn parse_offset(token: &ContinuationToken) -> Option<u64> {
    token.as_str().strip_prefix("offset:")?.parse().ok()
}

pub(super) fn identity_predicates(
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

pub(super) fn build_read_sql(
    dialect: Dialect,
    node: &NodeRef,
    request: &ReadRequest,
    fetch: usize,
) -> String {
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
