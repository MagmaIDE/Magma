//! Typed wire-format decoding for PostgreSQL columns.
//!
//! Covers scalars, temporal types (preserving naive vs UTC-aware), exact
//! `NUMERIC`, `UUID`, `JSON`/`JSONB`, and common 1-D arrays natively via
//! `FromSql` so queries no longer detour through a `::text` wrapper for
//! standard types.  Truly unknown/custom OIDs still fall back to the
//! wrapper in `postgres.rs`.

use std::error::Error;

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use rust_decimal::Decimal;
use tokio_postgres::Row;
use tokio_postgres::types::{FromSql, Type};
use uuid::Uuid;

use crate::DbValue;
use crate::postgres::err;

pub(crate) fn supports(t: &Type) -> bool {
    matches!(
        *t,
        Type::BOOL
            | Type::INT2
            | Type::INT4
            | Type::INT8
            | Type::OID
            | Type::FLOAT4
            | Type::FLOAT8
            | Type::NUMERIC
            | Type::TEXT
            | Type::VARCHAR
            | Type::BPCHAR
            | Type::NAME
            | Type::BYTEA
            | Type::DATE
            | Type::TIME
            | Type::TIMESTAMP
            | Type::TIMESTAMPTZ
            | Type::UUID
            | Type::JSON
            | Type::JSONB
            | Type::BOOL_ARRAY
            | Type::INT2_ARRAY
            | Type::INT4_ARRAY
            | Type::INT8_ARRAY
            | Type::FLOAT4_ARRAY
            | Type::FLOAT8_ARRAY
            | Type::NUMERIC_ARRAY
            | Type::TEXT_ARRAY
            | Type::VARCHAR_ARRAY
            | Type::BPCHAR_ARRAY
            | Type::NAME_ARRAY
            | Type::UUID_ARRAY
            | Type::JSON_ARRAY
            | Type::JSONB_ARRAY
            | Type::DATE_ARRAY
            | Type::TIME_ARRAY
            | Type::TIMESTAMP_ARRAY
            | Type::TIMESTAMPTZ_ARRAY
    )
}

pub(crate) fn collect_rows(rows: &[Row], max_rows: usize) -> (Vec<Vec<DbValue>>, bool) {
    let mut out = Vec::new();
    let mut truncated = false;
    if rows.is_empty() {
        return (out, false);
    }
    let width = rows[0].columns().len();
    for row in rows {
        if out.len() >= max_rows {
            truncated = true;
            break;
        }
        out.push(
            (0..width)
                .map(|i| typed_value(row, i).unwrap_or(DbValue::Null))
                .collect(),
        );
    }
    (out, truncated)
}

fn typed_value(row: &Row, i: usize) -> Result<DbValue, String> {
    row.try_get::<_, PgCell>(i).map(|c| c.0).map_err(err)
}

struct PgCell(DbValue);

impl<'a> FromSql<'a> for PgCell {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Sync + Send>> {
        decode_raw(ty, raw).map(PgCell)
    }

    fn from_sql_null(_ty: &Type) -> Result<Self, Box<dyn Error + Sync + Send>> {
        Ok(PgCell(DbValue::Null))
    }

    fn accepts(ty: &Type) -> bool {
        supports(ty)
    }
}

fn decode_array<'a, T, F>(
    ty: &Type,
    raw: &'a [u8],
    map: F,
) -> Result<DbValue, Box<dyn Error + Sync + Send>>
where
    T: FromSql<'a>,
    F: Fn(T) -> DbValue,
{
    let items: Vec<Option<T>> = FromSql::from_sql(ty, raw)?;
    Ok(DbValue::Array(
        items
            .into_iter()
            .map(|item| item.map_or(DbValue::Null, &map))
            .collect(),
    ))
}

pub(crate) fn decode_raw(ty: &Type, raw: &[u8]) -> Result<DbValue, Box<dyn Error + Sync + Send>> {
    match *ty {
        Type::BOOL => Ok(DbValue::Bool(bool::from_sql(ty, raw)?)),
        Type::INT2 => Ok(DbValue::Integer(i16::from_sql(ty, raw)? as i64)),
        Type::INT4 => Ok(DbValue::Integer(i32::from_sql(ty, raw)? as i64)),
        Type::INT8 => Ok(DbValue::Integer(i64::from_sql(ty, raw)?)),
        Type::OID => Ok(DbValue::UInt(u32::from_sql(ty, raw)? as u64)),
        Type::FLOAT4 => Ok(DbValue::Real(f32::from_sql(ty, raw)? as f64)),
        Type::FLOAT8 => Ok(DbValue::Real(f64::from_sql(ty, raw)?)),
        Type::NUMERIC => Ok(DbValue::Decimal(Decimal::from_sql(ty, raw)?)),
        Type::BYTEA => Ok(DbValue::Blob(Vec::<u8>::from_sql(ty, raw)?)),
        Type::DATE => Ok(DbValue::Date(NaiveDate::from_sql(ty, raw)?)),
        Type::TIME => Ok(DbValue::Time(NaiveTime::from_sql(ty, raw)?)),
        Type::TIMESTAMP => Ok(DbValue::Timestamp(NaiveDateTime::from_sql(ty, raw)?)),
        Type::TIMESTAMPTZ => Ok(DbValue::DateTime(DateTime::<Utc>::from_sql(ty, raw)?)),
        Type::UUID => Ok(DbValue::Uuid(Uuid::from_sql(ty, raw)?)),
        Type::JSON | Type::JSONB => Ok(DbValue::Json(serde_json::Value::from_sql(ty, raw)?)),
        Type::BOOL_ARRAY => decode_array::<bool, _>(ty, raw, DbValue::Bool),
        Type::INT2_ARRAY => decode_array::<i16, _>(ty, raw, |v| DbValue::Integer(v as i64)),
        Type::INT4_ARRAY => decode_array::<i32, _>(ty, raw, |v| DbValue::Integer(v as i64)),
        Type::INT8_ARRAY => decode_array::<i64, _>(ty, raw, DbValue::Integer),
        Type::FLOAT4_ARRAY => decode_array::<f32, _>(ty, raw, |v| DbValue::Real(v as f64)),
        Type::FLOAT8_ARRAY => decode_array::<f64, _>(ty, raw, DbValue::Real),
        Type::NUMERIC_ARRAY => decode_array::<Decimal, _>(ty, raw, DbValue::Decimal),
        Type::TEXT_ARRAY | Type::VARCHAR_ARRAY | Type::BPCHAR_ARRAY | Type::NAME_ARRAY => {
            decode_array::<String, _>(ty, raw, DbValue::Text)
        }
        Type::UUID_ARRAY => decode_array::<Uuid, _>(ty, raw, DbValue::Uuid),
        Type::JSON_ARRAY | Type::JSONB_ARRAY => {
            decode_array::<serde_json::Value, _>(ty, raw, DbValue::Json)
        }
        Type::DATE_ARRAY => decode_array::<NaiveDate, _>(ty, raw, DbValue::Date),
        Type::TIME_ARRAY => decode_array::<NaiveTime, _>(ty, raw, DbValue::Time),
        Type::TIMESTAMP_ARRAY => decode_array::<NaiveDateTime, _>(ty, raw, DbValue::Timestamp),
        Type::TIMESTAMPTZ_ARRAY => decode_array::<DateTime<Utc>, _>(ty, raw, DbValue::DateTime),
        _ => Ok(DbValue::Text(String::from_sql(ty, raw)?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio_postgres::types::ToSql;
    use tokio_postgres::types::private::BytesMut;

    fn round_trip<T: ToSql>(ty: Type, value: &T) -> DbValue {
        let mut buf = BytesMut::new();
        value.to_sql(&ty, &mut buf).expect("encode");
        assert!(supports(&ty), "type {ty} should be natively supported");
        decode_raw(&ty, &buf).expect("decode")
    }

    #[test]
    fn decodes_numeric_json_uuid_and_temporals_natively() {
        let dec = Decimal::new(123456789, 4);
        assert_eq!(round_trip(Type::NUMERIC, &dec), DbValue::Decimal(dec));

        let id = Uuid::parse_str("550e8400-e29b-41d4-a716-446655440000").unwrap();
        assert_eq!(round_trip(Type::UUID, &id), DbValue::Uuid(id));

        let payload = serde_json::json!({"ok": true, "n": [1, 2]});
        assert_eq!(
            round_trip(Type::JSON, &payload),
            DbValue::Json(payload.clone())
        );
        assert_eq!(round_trip(Type::JSONB, &payload), DbValue::Json(payload));

        let date = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        assert_eq!(round_trip(Type::DATE, &date), DbValue::Date(date));

        let time = NaiveTime::from_hms_opt(14, 30, 5).unwrap();
        assert_eq!(round_trip(Type::TIME, &time), DbValue::Time(time));

        let naive = date.and_time(time);
        assert_eq!(
            round_trip(Type::TIMESTAMP, &naive),
            DbValue::Timestamp(naive)
        );

        let aware = DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc);
        assert_eq!(
            round_trip(Type::TIMESTAMPTZ, &aware),
            DbValue::DateTime(aware)
        );
    }

    #[test]
    fn decodes_arrays_preserving_null_elements() {
        let ints = vec![Some(1_i32), None, Some(3_i32)];
        assert_eq!(
            round_trip(Type::INT4_ARRAY, &ints),
            DbValue::Array(vec![
                DbValue::Integer(1),
                DbValue::Null,
                DbValue::Integer(3)
            ])
        );

        let texts = vec![Some("a".to_string()), Some("b".to_string())];
        assert_eq!(
            round_trip(Type::TEXT_ARRAY, &texts),
            DbValue::Array(vec![DbValue::Text("a".into()), DbValue::Text("b".into())])
        );

        let decs = vec![Some(Decimal::new(1050, 2)), None];
        assert_eq!(
            round_trip(Type::NUMERIC_ARRAY, &decs),
            DbValue::Array(vec![DbValue::Decimal(Decimal::new(1050, 2)), DbValue::Null])
        );
    }

    #[test]
    fn unknown_oids_remain_on_wrapper_fallback() {
        assert!(!supports(&Type::INTERVAL));
        assert!(!supports(&Type::INET));
    }
}
