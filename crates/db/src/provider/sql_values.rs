//! Value translation for the SQL adapter: the legacy six-variant value
//! type to and from [`DataValue`], SQL literal rendering, and output
//! column typing.

use super::request::{OutputColumn, StatementResult};
use crate::model::{DataType, DataValue, TypeCategory};
use crate::{DbValue, Dialect, QueryOutcome};

pub(super) fn typed(v: DbValue) -> DataValue {
    match v {
        DbValue::Null => DataValue::Null,
        DbValue::Bool(b) => DataValue::Bool(b),
        DbValue::Integer(i) => DataValue::Int(i),
        DbValue::UInt(u) => DataValue::UInt(u),
        DbValue::Real(f) => DataValue::Float(f),
        DbValue::Decimal(d) => DataValue::Decimal(d),
        DbValue::Date(d) => DataValue::Date(d),
        DbValue::Time(t) => DataValue::Time(t),
        DbValue::Timestamp(t) => DataValue::NaiveDateTime(t),
        DbValue::DateTime(t) => DataValue::DateTime(t),
        DbValue::Uuid(u) => DataValue::Uuid(u),
        DbValue::Json(j) => DataValue::json(j),
        DbValue::Array(items) => DataValue::array(items.into_iter().map(typed)),
        DbValue::Text(t) => DataValue::from_string(t),
        DbValue::Blob(b) => DataValue::blob(b),
    }
}

fn db_value(v: &DataValue) -> DbValue {
    match v {
        DataValue::Null => DbValue::Null,
        DataValue::Bool(b) => DbValue::Bool(*b),
        DataValue::Int(i) => DbValue::Integer(*i),
        DataValue::UInt(u) => DbValue::UInt(*u),
        DataValue::Float(f) => DbValue::Real(*f),
        DataValue::Decimal(d) => DbValue::Decimal(*d),
        DataValue::Date(d) => DbValue::Date(*d),
        DataValue::Time(t) => DbValue::Time(*t),
        DataValue::NaiveDateTime(t) => DbValue::Timestamp(*t),
        DataValue::DateTime(t) => DbValue::DateTime(*t),
        DataValue::Uuid(u) => DbValue::Uuid(*u),
        DataValue::Json(j) => DbValue::Json((**j).clone()),
        DataValue::Array(items) => DbValue::Array(items.iter().map(db_value).collect()),
        DataValue::Text(t) => DbValue::Text(t.to_string()),
        DataValue::Blob(b) => DbValue::Blob(b.to_vec()),
        other => DbValue::Text(other_text(other)),
    }
}

fn other_text(v: &DataValue) -> String {
    v.full_text()
}

/// SQL literal for a typed value.  Unsigned and decimal values render as
/// bare numeric literals (exactness beats the i64-only path in
/// `Dialect::literal`); structured values fall back to a quoted string.
pub(super) fn literal(dialect: &Dialect, v: &DataValue) -> String {
    match v {
        DataValue::UInt(u) => u.to_string(),
        DataValue::Decimal(d) => d.to_string(),
        DataValue::Array(_) | DataValue::Object(_) | DataValue::Json(_) | DataValue::Custom(_) => {
            dialect.literal(&DbValue::Text(v.full_text()))
        }
        other => dialect.literal(&db_value(other)),
    }
}

/// Best-effort type category from the provider's native type spelling.
/// Fidelity upgrades as drivers learn to report typed schema directly.
pub(super) fn infer_category(native: &str) -> TypeCategory {
    let word = native
        .to_ascii_lowercase()
        .split('(')
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if word.ends_with("[]") || (word.starts_with('_') && word.len() > 1) {
        return TypeCategory::Array;
    }
    // "timestamp"/"datetime" must win over the "time" arm below.
    if word.contains("timestamp") || word.contains("datetime") {
        return TypeCategory::Timestamp;
    }
    match word.as_str() {
        "int" | "int2" | "int4" | "int8" | "integer" | "bigint" | "smallint" | "tinyint"
        | "mediumint" | "serial" | "bigserial" | "smallserial" | "year" => TypeCategory::Integer,
        "float" | "float4" | "float8" | "double" | "real" => TypeCategory::Float,
        "numeric" | "decimal" | "money" => TypeCategory::Decimal,
        "bool" | "boolean" | "bit" => TypeCategory::Boolean,
        "uuid" | "uniqueidentifier" => TypeCategory::Uuid,
        "json" | "jsonb" => TypeCategory::Json,
        "bytea" | "blob" | "binary" | "varbinary" | "tinyblob" | "mediumblob" | "longblob"
        | "image" => TypeCategory::Binary,
        "date" => TypeCategory::Date,
        "time" | "timetz" => TypeCategory::Time,
        "char" | "nchar" | "varchar" | "nvarchar" | "text" | "clob" | "tinytext" | "mediumtext"
        | "longtext" | "string" | "name" | "bpchar" => TypeCategory::Text,
        _ => TypeCategory::Custom,
    }
}

pub(super) fn statement_result(outcome: QueryOutcome) -> StatementResult {
    StatementResult {
        statement: outcome.statement,
        columns: outcome
            .columns
            .iter()
            .map(|c| OutputColumn {
                name: c.name.clone(),
                data_type: DataType::new(infer_category(&c.type_name), c.type_name.clone()),
            })
            .collect(),
        rows: outcome
            .rows
            .into_iter()
            .map(|row| row.into_iter().map(typed).collect())
            .collect(),
        truncated: outcome.truncated,
        rows_affected: outcome.rows_affected,
        is_query: outcome.is_query,
        elapsed_ms: outcome.elapsed_ms,
    }
}
