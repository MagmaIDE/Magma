//! Presentation projections over `RecordSet` and `DataValue`:
//! tabular, document/tree, key-value, JSON, and binary/hex views plus the
//! lossless value viewer.  Selection is driven by data shape, never by
//! provider id.

use std::fmt::Write;

use super::datatype::TypeCategory;
use super::record::{FieldDescriptor, RecordSet};
use super::value::DataValue;

/// How a data tab renders its current page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    #[default]
    Table,
    Document,
    KeyValue,
    Json,
    Hex,
}

impl ViewMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ViewMode::Table => "table",
            ViewMode::Document => "document",
            ViewMode::KeyValue => "kv",
            ViewMode::Json => "json",
            ViewMode::Hex => "hex",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "table" | "grid" => Some(ViewMode::Table),
            "document" | "doc" | "tree" => Some(ViewMode::Document),
            "kv" | "keyvalue" | "key-value" => Some(ViewMode::KeyValue),
            "json" => Some(ViewMode::Json),
            "hex" | "binary" => Some(ViewMode::Hex),
            _ => None,
        }
    }

    /// Pick the natural default view from data shape alone.
    pub fn default_for(records: &RecordSet) -> Self {
        if is_kv_shape(&records.fields) {
            return ViewMode::KeyValue;
        }
        if records.fields.len() == 1
            && matches!(
                records.fields[0].data_type.category,
                TypeCategory::Struct | TypeCategory::Json
            )
        {
            return ViewMode::Document;
        }
        ViewMode::Table
    }
}

fn is_kv_shape(fields: &[FieldDescriptor]) -> bool {
    if fields.len() != 2 {
        return false;
    }
    let a = fields[0].name.to_ascii_lowercase();
    let b = fields[1].name.to_ascii_lowercase();
    (a == "key" || a == "k") && (b == "value" || b == "v")
}

/// One line in a flattened document/tree view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentTreeRow {
    pub depth: usize,
    pub key: String,
    pub value: String,
    pub kind: &'static str,
}

/// Flatten a `RecordSet` into an indented document/tree outline.
pub fn flatten_document_tree(records: &RecordSet) -> Vec<DocumentTreeRow> {
    let mut out = Vec::new();
    for (idx, row) in records.rows.iter().enumerate() {
        let label = row
            .identity
            .as_ref()
            .filter(|id| !id.is_empty())
            .map(|id| {
                id.iter()
                    .map(|(k, v)| format!("{k}={}", v.render()))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_else(|| format!("#{}", records.window.start as usize + idx + 1));
        out.push(DocumentTreeRow {
            depth: 0,
            key: label,
            value: String::new(),
            kind: "object",
        });
        for (col, val) in row.values.iter().enumerate() {
            let name = records
                .fields
                .get(col)
                .map(|f| f.name.as_str())
                .unwrap_or("?");
            push_value(&mut out, 1, name, val);
        }
    }
    out
}

fn push_value(out: &mut Vec<DocumentTreeRow>, depth: usize, key: &str, val: &DataValue) {
    match val {
        DataValue::Object(obj) => {
            out.push(DocumentTreeRow {
                depth,
                key: key.to_string(),
                value: format!("{{{} fields}}", obj.len()),
                kind: "object",
            });
            for (k, v) in obj.iter() {
                push_value(out, depth + 1, k, v);
            }
        }
        DataValue::Array(items) => {
            out.push(DocumentTreeRow {
                depth,
                key: key.to_string(),
                value: format!("[{} items]", items.len()),
                kind: "array",
            });
            for (i, item) in items.iter().enumerate() {
                push_value(out, depth + 1, &format!("[{i}]"), item);
            }
        }
        DataValue::Json(j) => push_json(out, depth, key, j),
        other => out.push(DocumentTreeRow {
            depth,
            key: key.to_string(),
            value: other.full_text(),
            kind: other.kind(),
        }),
    }
}

fn push_json(out: &mut Vec<DocumentTreeRow>, depth: usize, key: &str, v: &serde_json::Value) {
    match v {
        serde_json::Value::Object(map) => {
            out.push(DocumentTreeRow {
                depth,
                key: key.to_string(),
                value: format!("{{{} keys}}", map.len()),
                kind: "json",
            });
            for (k, child) in map {
                push_json(out, depth + 1, k, child);
            }
        }
        serde_json::Value::Array(items) => {
            out.push(DocumentTreeRow {
                depth,
                key: key.to_string(),
                value: format!("[{} items]", items.len()),
                kind: "array",
            });
            for (i, child) in items.iter().enumerate() {
                push_json(out, depth + 1, &format!("[{i}]"), child);
            }
        }
        serde_json::Value::Null => out.push(DocumentTreeRow {
            depth,
            key: key.to_string(),
            value: "null".to_string(),
            kind: "null",
        }),
        serde_json::Value::Bool(b) => out.push(DocumentTreeRow {
            depth,
            key: key.to_string(),
            value: b.to_string(),
            kind: "bool",
        }),
        serde_json::Value::Number(n) => out.push(DocumentTreeRow {
            depth,
            key: key.to_string(),
            value: n.to_string(),
            kind: "number",
        }),
        serde_json::Value::String(s) => out.push(DocumentTreeRow {
            depth,
            key: key.to_string(),
            value: s.clone(),
            kind: "text",
        }),
    }
}

/// Render a document/tree outline as readable indented text.
pub fn render_document_tree(records: &RecordSet) -> String {
    let mut out = String::new();
    for row in flatten_document_tree(records) {
        for _ in 0..row.depth {
            out.push_str("  ");
        }
        if row.value.is_empty() {
            let _ = writeln!(out, "{}", row.key);
        } else {
            let _ = writeln!(out, "{}: {}", row.key, row.value);
        }
    }
    out
}

/// Render a key-value view of a `RecordSet` (for 2-column KV data or for
/// inspecting one selected row's field/value pairs).
pub fn render_kv(records: &RecordSet, selected_row: Option<usize>) -> String {
    let mut out = String::new();
    if is_kv_shape(&records.fields) {
        for row in &records.rows {
            let k = row
                .values
                .first()
                .map(DataValue::full_text)
                .unwrap_or_default();
            let v = row
                .values
                .get(1)
                .map(DataValue::full_text)
                .unwrap_or_default();
            let _ = writeln!(out, "{k} = {v}");
        }
        return out;
    }
    let idx = selected_row.unwrap_or(0);
    if let Some(row) = records.rows.get(idx) {
        for (i, field) in records.fields.iter().enumerate() {
            let v = row
                .values
                .get(i)
                .map(DataValue::full_text)
                .unwrap_or_else(|| "NULL".to_string());
            let _ = writeln!(out, "{}: {}", field.name, v);
        }
    }
    out
}

/// Render a `RecordSet` as a pretty-printed JSON array of objects.
pub fn render_records_json(records: &RecordSet) -> String {
    let list: Vec<serde_json::Value> = records
        .rows
        .iter()
        .map(|row| {
            let mut map = serde_json::Map::new();
            for (i, field) in records.fields.iter().enumerate() {
                let val = row.values.get(i).unwrap_or(&DataValue::Null);
                map.insert(field.name.clone(), val.to_json());
            }
            serde_json::Value::Object(map)
        })
        .collect();
    serde_json::to_string_pretty(&list).unwrap_or_else(|_| "[]".to_string())
}

/// Render a binary buffer as a canonical 16-byte-per-line hex + ASCII dump.
pub fn render_hex_dump(bytes: &[u8], max_bytes: usize) -> String {
    let shown = bytes.len().min(max_bytes);
    let mut out = String::new();
    for (offset, chunk) in bytes[..shown].chunks(16).enumerate() {
        let _ = write!(out, "{:08x}  ", offset * 16);
        for i in 0..16 {
            if let Some(b) = chunk.get(i) {
                let _ = write!(out, "{b:02x} ");
            } else {
                out.push_str("   ");
            }
            if i == 7 {
                out.push(' ');
            }
        }
        out.push_str(" |");
        for &b in chunk {
            let ch = if b.is_ascii_graphic() || b == b' ' {
                b as char
            } else {
                '.'
            };
            out.push(ch);
        }
        out.push_str("|\n");
    }
    if bytes.len() > shown {
        let _ = writeln!(out, "… ({} more bytes)", bytes.len() - shown);
    }
    out
}

/// Lossless value viewer body for one cell: pretty JSON for structured
/// values, hex dump for binary/custom bytes, full untruncated text for text.
pub fn render_value_viewer(value: &DataValue) -> String {
    match value {
        DataValue::Blob(bytes) => render_hex_dump(bytes, 4096),
        DataValue::Custom(c) => {
            format!(
                "provider: {}\ntag: {}\n\n{}",
                c.provider,
                c.tag,
                render_hex_dump(&c.data, 4096)
            )
        }
        DataValue::Json(j) => {
            serde_json::to_string_pretty(j.as_ref()).unwrap_or_else(|_| j.to_string())
        }
        DataValue::Object(_) | DataValue::Array(_) => {
            serde_json::to_string_pretty(&value.to_json()).unwrap_or_else(|_| value.full_text())
        }
        other => other.full_text(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DataType, Obj, PageWindow, RecordIdentity, RecordRow};

    #[test]
    fn default_view_selects_from_shape() {
        let kv = RecordSet {
            fields: vec![
                FieldDescriptor::new("key", DataType::new(TypeCategory::Text, "text")),
                FieldDescriptor::new("value", DataType::new(TypeCategory::Text, "text")),
            ]
            .into(),
            ..RecordSet::default()
        };
        assert_eq!(ViewMode::default_for(&kv), ViewMode::KeyValue);

        let doc = RecordSet {
            fields: vec![FieldDescriptor::new(
                "doc",
                DataType::new(TypeCategory::Struct, "bson"),
            )]
            .into(),
            ..RecordSet::default()
        };
        assert_eq!(ViewMode::default_for(&doc), ViewMode::Document);
    }

    #[test]
    fn hex_dump_and_value_viewer_preserve_full_payload() {
        let dump = render_hex_dump(b"Hello\x00World!", 64);
        assert!(dump.contains("48 65 6c 6c 6f 00 57 6f"));
        assert!(dump.contains("|Hello.World!|"));

        let long = "x".repeat(400);
        assert_eq!(render_value_viewer(&DataValue::text(&long)).len(), 400);
    }

    #[test]
    fn document_tree_and_json_render_nested_values() {
        let mut row = RecordRow::new(vec![DataValue::object(Obj::from_pairs([
            ("a".into(), DataValue::Int(1)),
            ("nested".into(), DataValue::array([DataValue::text("hi")])),
        ]))]);
        row.identity = Some(RecordIdentity::single("_id", DataValue::text("doc1")));
        let rs = RecordSet {
            fields: vec![FieldDescriptor::new(
                "body",
                DataType::new(TypeCategory::Struct, "document"),
            )]
            .into(),
            rows: vec![row],
            window: PageWindow::default(),
            ..RecordSet::default()
        };
        let tree = render_document_tree(&rs);
        assert!(tree.contains("_id=doc1"));
        assert!(tree.contains("a: 1"));
        assert!(tree.contains("[0]: hi"));

        let json = render_records_json(&rs);
        assert!(json.contains("\"a\": 1"));
    }
}
