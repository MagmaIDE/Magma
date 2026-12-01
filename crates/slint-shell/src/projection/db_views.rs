//! Projections for M8 presentation views (document/tree, KV, JSON, hex) and
//! the lossless value viewer drawer.  Reads `DbState` only; no mutation.

use db::model::{
    DataValue, FieldDescriptor, PageWindow, RecordRow, RecordSet, ViewMode, render_document_tree,
    render_hex_dump, render_kv, render_records_json, render_value_viewer,
};
use kernel::state::Editor;

pub(crate) fn view_mode(ed: &Editor) -> &'static str {
    let Some(tab) = ed.db.active_tab() else {
        return "table";
    };
    if tab.structure {
        return "table";
    }
    tab.view_mode.as_str()
}

pub(crate) fn viewer_open(ed: &Editor) -> bool {
    ed.db
        .active_tab()
        .is_some_and(|t| !t.structure && t.viewer_open)
}

pub(crate) fn viewer_header(ed: &Editor) -> String {
    let Some((name, native, value)) = selected_cell(ed) else {
        return "No cell selected".to_string();
    };
    let size = match value {
        DataValue::Blob(b) => format!("{} bytes", b.len()),
        DataValue::Text(t) => format!("{} chars", t.chars().count()),
        DataValue::Array(a) => format!("{} items", a.len()),
        DataValue::Object(o) => format!("{} fields", o.len()),
        _ => value.kind().to_string(),
    };
    if native.is_empty() {
        format!("{name} · {size}")
    } else {
        format!("{name} ({native}) · {size}")
    }
}

pub(crate) fn viewer_body(ed: &Editor) -> String {
    selected_cell(ed)
        .map(|(_, _, v)| render_value_viewer(v))
        .unwrap_or_default()
}

pub(crate) fn text_view(ed: &Editor) -> String {
    let Some(tab) = ed.db.active_tab() else {
        return String::new();
    };
    if tab.structure || tab.view_mode == ViewMode::Table {
        return String::new();
    }
    let owned: Option<RecordSet> = if tab.records().is_some() {
        None
    } else {
        tab.result().map(|r| {
            let fields: std::sync::Arc<[FieldDescriptor]> = r
                .columns
                .iter()
                .map(|c| FieldDescriptor::new(c.name.clone(), c.data_type.clone()))
                .collect::<Vec<_>>()
                .into();
            let rows = r
                .rows
                .iter()
                .map(|vals| RecordRow::new(vals.clone()))
                .collect();
            RecordSet {
                fields,
                rows,
                window: PageWindow::default(),
                truncated: r.truncated,
                continuation: None,
            }
        })
    };
    let Some(rs) = tab.records().or(owned.as_ref()) else {
        return String::new();
    };
    match tab.view_mode {
        ViewMode::Table => String::new(),
        ViewMode::Document => render_document_tree(rs),
        ViewMode::KeyValue => render_kv(rs, tab.selected.map(|(r, _)| r)),
        ViewMode::Json => render_records_json(rs),
        ViewMode::Hex => selected_cell(ed)
            .map(|(_, _, v)| match v {
                DataValue::Blob(b) => render_hex_dump(b, 4096),
                DataValue::Custom(c) => render_hex_dump(&c.data, 4096),
                other => render_hex_dump(other.full_text().as_bytes(), 4096),
            })
            .unwrap_or_else(|| "Select a cell to inspect its bytes as hex.".to_string()),
    }
}

fn selected_cell(ed: &Editor) -> Option<(String, String, &DataValue)> {
    let tab = ed.db.active_tab()?;
    let (row, col) = tab.selected?;
    if let Some(records) = tab.records() {
        let field = records.fields.get(col)?;
        let staged = tab
            .staged
            .cells
            .iter()
            .find(|(r, c, _)| *r == row && *c == col)
            .map(|(_, _, v)| v);
        let value = staged.or_else(|| records.rows.get(row).and_then(|r| r.values.get(col)))?;
        return Some((field.name.clone(), field.data_type.native.clone(), value));
    }
    let result = tab.result()?;
    let col_meta = result.columns.get(col)?;
    let value = result.rows.get(row)?.get(col)?;
    Some((
        col_meta.name.clone(),
        col_meta.data_type.native.clone(),
        value,
    ))
}
