//! The universal cell value: native types preserved across every provider.
//! Large payloads ride `Arc` so one fetched row can serve the grid, copy,
//! the viewer, and scripting without copying the underlying bytes.

use std::sync::Arc;

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use rust_decimal::Decimal;

const RENDER_LIMIT: usize = 256;

/// Provider-tagged opaque payload for values no neutral variant can carry
/// (BSON Decimal128, vendor geometries, module types).  Providers decode
/// their own customs; the platform treats them as bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomValue {
    pub provider: Arc<str>,
    pub tag: String,
    pub data: Arc<[u8]>,
}

/// Ordered field/value pairs.  Documents keep insertion order, so `{"b": 1,
/// "a": 2}` is not silently reshuffled the way a `HashMap` would.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Obj {
    entries: Vec<(String, DataValue)>,
}

impl Obj {
    pub fn new() -> Self {
        Obj {
            entries: Vec::new(),
        }
    }

    pub fn from_pairs<I: IntoIterator<Item = (String, DataValue)>>(entries: I) -> Self {
        Obj {
            entries: entries.into_iter().collect(),
        }
    }

    pub fn get(&self, key: &str) -> Option<&DataValue> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &DataValue)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DataValue {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    Decimal(Decimal),
    Text(Arc<str>),
    Blob(Arc<[u8]>),
    Date(NaiveDate),
    Time(NaiveTime),
    /// A point in time without an attached offset (SQL `TIMESTAMP WITHOUT
    /// TIME ZONE`).  Display it exactly as stored; never shift zones.
    NaiveDateTime(NaiveDateTime),
    /// A timezone-aware instant; rendering is in UTC.
    DateTime(DateTime<Utc>),
    Uuid(uuid::Uuid),
    Array(Arc<[DataValue]>),
    Object(Arc<Obj>),
    /// Literal JSON with JSON semantics (Postgres `json`/`jsonb`,
    /// Elasticsearch `_source`) — deliberately distinct from [`DataValue::Object`],
    /// whose elements are typed values rather than raw JSON.
    Json(Arc<serde_json::Value>),
    Custom(CustomValue),
}

impl DataValue {
    pub fn text(s: impl AsRef<str>) -> Self {
        DataValue::Text(Arc::from(s.as_ref()))
    }

    pub fn from_string(s: String) -> Self {
        DataValue::Text(Arc::from(s))
    }

    pub fn blob(b: Vec<u8>) -> Self {
        DataValue::Blob(Arc::from(b))
    }

    pub fn array<I: IntoIterator<Item = DataValue>>(items: I) -> Self {
        DataValue::Array(Arc::from(items.into_iter().collect::<Vec<_>>()))
    }

    pub fn object(obj: Obj) -> Self {
        DataValue::Object(Arc::new(obj))
    }

    pub fn json(value: serde_json::Value) -> Self {
        DataValue::Json(Arc::new(value))
    }

    pub fn custom(provider: impl AsRef<str>, tag: impl Into<String>, data: Vec<u8>) -> Self {
        DataValue::Custom(CustomValue {
            provider: Arc::from(provider.as_ref()),
            tag: tag.into(),
            data: Arc::from(data),
        })
    }

    pub fn is_null(&self) -> bool {
        matches!(self, DataValue::Null)
    }

    /// Grid styling hint.  Naive and aware timestamps share one style.
    pub fn kind(&self) -> &'static str {
        match self {
            DataValue::Null => "null",
            DataValue::Bool(_) => "bool",
            DataValue::Int(_)
            | DataValue::UInt(_)
            | DataValue::Float(_)
            | DataValue::Decimal(_) => "number",
            DataValue::Text(_) => "text",
            DataValue::Blob(_) => "blob",
            DataValue::Date(_) => "date",
            DataValue::Time(_) => "time",
            DataValue::NaiveDateTime(_) | DataValue::DateTime(_) => "datetime",
            DataValue::Uuid(_) => "uuid",
            DataValue::Array(_) => "array",
            DataValue::Object(_) => "object",
            DataValue::Json(_) => "json",
            DataValue::Custom(_) => "custom",
        }
    }

    /// Display form for the results grid: capped, so a ten-megabyte cell
    /// cannot stall a row render.  The full value stays reachable through
    /// [`DataValue::full_text`] and queries.
    pub fn render(&self) -> String {
        match self {
            DataValue::Null => "NULL".to_string(),
            DataValue::Bool(b) => b.to_string(),
            DataValue::Int(i) => i.to_string(),
            DataValue::UInt(u) => u.to_string(),
            DataValue::Float(f) => f.to_string(),
            DataValue::Decimal(d) => d.to_string(),
            DataValue::Text(t) => capped(t.to_string()),
            DataValue::Blob(b) => format!("<blob {} bytes>", b.len()),
            DataValue::Date(d) => d.format("%Y-%m-%d").to_string(),
            DataValue::Time(t) => t.format("%H:%M:%S").to_string(),
            DataValue::NaiveDateTime(t) => t.format("%Y-%m-%d %H:%M:%S").to_string(),
            DataValue::DateTime(t) => t.format("%Y-%m-%d %H:%M:%S").to_string(),
            DataValue::Uuid(u) => u.to_string(),
            DataValue::Array(_) | DataValue::Object(_) | DataValue::Json(_) => {
                capped(self.json_text())
            }
            DataValue::Custom(c) => format!("<{} {} ({} bytes)>", c.provider, c.tag, c.data.len()),
        }
    }

    /// Lossless text for the value viewer and copy.  Structured values
    /// serialize as compact JSON; aware timestamps keep their instant.
    pub fn full_text(&self) -> String {
        match self {
            DataValue::Text(t) => t.to_string(),
            DataValue::DateTime(t) => t.to_rfc3339(),
            DataValue::Array(_) | DataValue::Object(_) | DataValue::Json(_) => self.json_text(),
            other => other.render(),
        }
    }

    /// Compact JSON text that preserves document field order at every
    /// nesting level — unlike [`DataValue::to_json`], whose map keys
    /// canonicalize.  This is the display contract; export is not.
    fn json_text(&self) -> String {
        match self {
            DataValue::Array(items) => {
                let inner: Vec<String> = items.iter().map(DataValue::json_text).collect();
                format!("[{}]", inner.join(","))
            }
            DataValue::Object(obj) => {
                let mut out = String::from("{");
                for (i, (k, v)) in obj.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&serde_json::Value::String(k.to_string()).to_string());
                    out.push(':');
                    out.push_str(&v.json_text());
                }
                out.push('}');
                out
            }
            DataValue::Json(v) => v.to_string(),
            other => other.to_json().to_string(),
        }
    }

    /// JSON export mapping.  Lossless except where JSON has no carrier:
    /// decimals stay exact as strings, non-finite floats become null, and
    /// binary goes out as hex under `"$binary"`.  Object keys canonicalize
    /// to serde_json map order here — [`DataValue::json_text`] is the
    /// order-preserving text form.  [`DataValue::from_json`] is the inverse
    /// for `"$binary"`/`"$custom"` only — plain strings stay strings
    /// because typed parsing is a DataType-directed decision, not a guess.
    pub fn to_json(&self) -> serde_json::Value {
        match self {
            DataValue::Null => serde_json::Value::Null,
            DataValue::Bool(b) => (*b).into(),
            DataValue::Int(i) => (*i).into(),
            DataValue::UInt(u) => (*u).into(),
            DataValue::Float(f) => serde_json::Number::from_f64(*f)
                .map_or(serde_json::Value::Null, serde_json::Value::Number),
            DataValue::Decimal(d) => DataValue::text(d.to_string()).to_json(),
            DataValue::Text(t) => t.to_string().into(),
            DataValue::Blob(b) => serde_json::json!({ "$binary": hex_encode(b) }),
            DataValue::Date(d) => d.format("%Y-%m-%d").to_string().into(),
            DataValue::Time(t) => t.format("%H:%M:%S").to_string().into(),
            DataValue::NaiveDateTime(t) => t.format("%Y-%m-%dT%H:%M:%S").to_string().into(),
            DataValue::DateTime(t) => t.to_rfc3339().into(),
            DataValue::Uuid(u) => u.to_string().into(),
            DataValue::Array(items) => {
                serde_json::Value::Array(items.iter().map(DataValue::to_json).collect())
            }
            DataValue::Object(obj) => {
                let mut map = serde_json::Map::new();
                for (k, v) in obj.iter() {
                    map.insert(k.to_string(), v.to_json());
                }
                serde_json::Value::Object(map)
            }
            DataValue::Json(v) => (**v).clone(),
            DataValue::Custom(c) => serde_json::json!({
                "$custom": { "provider": c.provider.as_ref(), "tag": c.tag, "hex": hex_encode(&c.data) }
            }),
        }
    }

    /// Raw JSON → value mapping.  Recognizes the `"$binary"` and `"$custom"`
    /// carriers emitted by [`DataValue::to_json`]; everything else maps by
    /// JSON type alone.
    pub fn from_json(value: &serde_json::Value) -> DataValue {
        match value {
            serde_json::Value::Null => DataValue::Null,
            serde_json::Value::Bool(b) => DataValue::Bool(*b),
            serde_json::Value::Number(n) => n
                .as_i64()
                .map(DataValue::Int)
                .or_else(|| n.as_u64().map(DataValue::UInt))
                .unwrap_or_else(|| DataValue::Float(n.as_f64().unwrap_or_default())),
            serde_json::Value::String(s) => DataValue::from_string(s.clone()),
            serde_json::Value::Array(items) => {
                DataValue::array(items.iter().map(DataValue::from_json))
            }
            serde_json::Value::Object(map) => {
                if let Some(v) = map.get("$binary").and_then(|v| v.as_str())
                    && let Some(bytes) = hex_decode(v)
                {
                    return DataValue::blob(bytes);
                }
                if let Some(c) = map.get("$custom").and_then(|v| v.as_object())
                    && let (Some(provider), Some(tag), Some(hex)) = (
                        c.get("provider").and_then(|v| v.as_str()),
                        c.get("tag").and_then(|v| v.as_str()),
                        c.get("hex").and_then(|v| v.as_str()),
                    )
                    && let Some(bytes) = hex_decode(hex)
                {
                    return DataValue::custom(provider, tag, bytes);
                }
                let obj = Obj::from_pairs(
                    map.iter()
                        .map(|(k, v)| (k.clone(), DataValue::from_json(v))),
                );
                DataValue::object(obj)
            }
        }
    }

    /// Human-parseable value from grid text — the current lenient editing
    /// behavior (typed NULL, bool, number, otherwise text).  DataType-
    /// directed parsing replaces this when cell editing learns types.
    pub fn parse_guess(text: &str) -> DataValue {
        let t = text.trim();
        if t.eq_ignore_ascii_case("null") {
            return DataValue::Null;
        }
        if t.eq_ignore_ascii_case("true") {
            return DataValue::Bool(true);
        }
        if t.eq_ignore_ascii_case("false") {
            return DataValue::Bool(false);
        }
        if let Ok(i) = t.parse::<i64>() {
            return DataValue::Int(i);
        }
        if let Ok(u) = t.parse::<u64>() {
            return DataValue::UInt(u);
        }
        if let Ok(f) = t.parse::<f64>() {
            return DataValue::Float(f);
        }
        DataValue::from_string(text.to_string())
    }
}

fn capped(s: String) -> String {
    if s.chars().count() <= RENDER_LIMIT {
        s
    } else {
        let cut: String = s.chars().take(RENDER_LIMIT).collect();
        format!("{cut}…")
    }
}

fn hex_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len() * 2);
    for b in data {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}
