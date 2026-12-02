//! DataType-directed cell parsing: fixes the lossy grid round-trip where
//! text cells holding `"null"`, `"true"`, or `"3"` were silently re-typed.

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use rust_decimal::Decimal;
use uuid::Uuid;

use super::datatype::{DataType, TypeCategory};
use super::value::{DataValue, Obj};

impl DataValue {
    /// Parse grid editor input according to the target column's `DataType`.
    ///
    /// Text columns always keep the literal string (`"null"`, `"true"`, `"3"`
    /// stay `DataValue::Text`).  For non-text columns, `"null"` (or empty
    /// input on nullable columns) produces `DataValue::Null`; invalid syntax
    /// returns a clear error instead of silently coercing to text.
    pub fn parse_for_type(text: &str, data_type: &DataType) -> Result<DataValue, String> {
        if data_type.category == TypeCategory::Text {
            return Ok(DataValue::from_string(text.to_string()));
        }
        let trimmed = text.trim();
        if trimmed.eq_ignore_ascii_case("null") || trimmed.is_empty() {
            if data_type.nullable {
                return Ok(DataValue::Null);
            }
            return Err(format!("{} column cannot be NULL", data_type.native));
        }

        match data_type.category {
            TypeCategory::Text => unreachable!(),
            TypeCategory::Boolean => parse_bool(trimmed),
            TypeCategory::Integer => parse_int(trimmed),
            TypeCategory::Float => trimmed
                .parse::<f64>()
                .map(DataValue::Float)
                .map_err(|_| format!("invalid float: {trimmed}")),
            TypeCategory::Decimal => trimmed
                .parse::<Decimal>()
                .map(DataValue::Decimal)
                .map_err(|_| format!("invalid decimal: {trimmed}")),
            TypeCategory::Date => NaiveDate::parse_from_str(trimmed, "%Y-%m-%d")
                .map(DataValue::Date)
                .map_err(|_| format!("invalid date (expected YYYY-MM-DD): {trimmed}")),
            TypeCategory::Time => parse_time(trimmed),
            TypeCategory::Timestamp => parse_timestamp(trimmed),
            TypeCategory::Uuid => Uuid::parse_str(trimmed)
                .map(DataValue::Uuid)
                .map_err(|_| format!("invalid UUID: {trimmed}")),
            TypeCategory::Json => serde_json::from_str::<serde_json::Value>(trimmed)
                .map(DataValue::json)
                .map_err(|e| format!("invalid JSON: {e}")),
            TypeCategory::Binary => parse_hex_blob(trimmed),
            TypeCategory::Array => match serde_json::from_str::<serde_json::Value>(trimmed) {
                Ok(serde_json::Value::Array(items)) => {
                    Ok(DataValue::array(items.iter().map(DataValue::from_json)))
                }
                Ok(_) => Err("expected a JSON array [...]".to_string()),
                Err(e) => Err(format!("invalid array JSON: {e}")),
            },
            TypeCategory::Struct => match serde_json::from_str::<serde_json::Value>(trimmed) {
                Ok(serde_json::Value::Object(map)) => Ok(DataValue::object(Obj::from_pairs(
                    map.iter()
                        .map(|(k, v)| (k.clone(), DataValue::from_json(v))),
                ))),
                Ok(_) => Err("expected a JSON object {...}".to_string()),
                Err(e) => Err(format!("invalid document JSON: {e}")),
            },
            TypeCategory::Custom => Ok(DataValue::parse_guess(text)),
        }
    }
}

fn parse_bool(s: &str) -> Result<DataValue, String> {
    match s.to_ascii_lowercase().as_str() {
        "true" | "t" | "1" | "yes" | "y" => Ok(DataValue::Bool(true)),
        "false" | "f" | "0" | "no" | "n" => Ok(DataValue::Bool(false)),
        _ => Err(format!("invalid boolean: {s}")),
    }
}

fn parse_int(s: &str) -> Result<DataValue, String> {
    if let Ok(i) = s.parse::<i64>() {
        return Ok(DataValue::Int(i));
    }
    if let Ok(u) = s.parse::<u64>() {
        return Ok(DataValue::UInt(u));
    }
    Err(format!("invalid integer: {s}"))
}

fn parse_time(s: &str) -> Result<DataValue, String> {
    for fmt in ["%H:%M:%S%.f", "%H:%M:%S", "%H:%M"] {
        if let Ok(t) = NaiveTime::parse_from_str(s, fmt) {
            return Ok(DataValue::Time(t));
        }
    }
    Err(format!("invalid time (expected HH:MM:SS): {s}"))
}

fn parse_timestamp(s: &str) -> Result<DataValue, String> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Ok(DataValue::DateTime(dt.with_timezone(&Utc)));
    }
    for fmt in [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
    ] {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Ok(DataValue::NaiveDateTime(ndt));
        }
    }
    Err(format!("invalid timestamp: {s}"))
}

fn parse_hex_blob(s: &str) -> Result<DataValue, String> {
    let hex = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .or_else(|| s.strip_prefix("\\x"))
        .unwrap_or(s);
    let compact: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
    if !compact.len().is_multiple_of(2) {
        return Err("hex payload must have an even number of digits".to_string());
    }
    let bytes: Option<Vec<u8>> = (0..compact.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&compact[i..i + 2], 16).ok())
        .collect();
    bytes
        .map(DataValue::blob)
        .ok_or_else(|| format!("invalid hex payload: {s}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_columns_never_retype_keywords_or_numbers() {
        let dt = DataType::new(TypeCategory::Text, "text");
        assert_eq!(
            DataValue::parse_for_type("null", &dt).unwrap(),
            DataValue::text("null")
        );
        assert_eq!(
            DataValue::parse_for_type("true", &dt).unwrap(),
            DataValue::text("true")
        );
        assert_eq!(
            DataValue::parse_for_type("3", &dt).unwrap(),
            DataValue::text("3")
        );
        assert_eq!(
            DataValue::parse_for_type("", &dt).unwrap(),
            DataValue::text("")
        );
    }

    #[test]
    fn typed_columns_parse_and_validate() {
        let int_dt = DataType::new(TypeCategory::Integer, "int8");
        assert_eq!(
            DataValue::parse_for_type("42", &int_dt).unwrap(),
            DataValue::Int(42)
        );
        assert_eq!(
            DataValue::parse_for_type("null", &int_dt).unwrap(),
            DataValue::Null
        );
        assert!(DataValue::parse_for_type("abc", &int_dt).is_err());

        let non_null_int = DataType::new(TypeCategory::Integer, "int8").not_null();
        assert!(DataValue::parse_for_type("null", &non_null_int).is_err());

        let dec_dt = DataType::new(TypeCategory::Decimal, "numeric");
        assert_eq!(
            DataValue::parse_for_type("12.3400", &dec_dt).unwrap(),
            DataValue::Decimal(Decimal::new(123400, 4))
        );

        let ts_dt = DataType::new(TypeCategory::Timestamp, "timestamp");
        assert!(matches!(
            DataValue::parse_for_type("2026-12-01 14:30:00", &ts_dt).unwrap(),
            DataValue::NaiveDateTime(_)
        ));
        assert!(matches!(
            DataValue::parse_for_type("2026-12-01T14:30:00Z", &ts_dt).unwrap(),
            DataValue::DateTime(_)
        ));

        let uuid_dt = DataType::new(TypeCategory::Uuid, "uuid");
        assert!(matches!(
            DataValue::parse_for_type("550e8400-e29b-41d4-a716-446655440000", &uuid_dt).unwrap(),
            DataValue::Uuid(_)
        ));

        let json_dt = DataType::new(TypeCategory::Json, "jsonb");
        assert_eq!(
            DataValue::parse_for_type("{\"a\":1}", &json_dt).unwrap(),
            DataValue::json(serde_json::json!({"a": 1}))
        );

        let bin_dt = DataType::new(TypeCategory::Binary, "bytea");
        assert_eq!(
            DataValue::parse_for_type("0xdeadbeef", &bin_dt).unwrap(),
            DataValue::blob(vec![0xde, 0xad, 0xbe, 0xef])
        );
    }
}
