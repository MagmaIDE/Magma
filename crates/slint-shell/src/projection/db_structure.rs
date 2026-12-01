//! Resource structure projection: renders `ResourceDescriptor` (fields,
//! identity, reference relations, indexes, and provider attributes) into
//! the grid model, with reference cells flagged so clicking `↗` or
//! double-clicking jumps to the referenced resource.

use slint::{ModelRc, VecModel};

use crate::{DbCell, DbGridColumn, DbGridRow};
use db::model::ResourceDescriptor;

const DEFAULTS: [(&str, f32); 4] = [
    ("kind", 90.0),
    ("name", 140.0),
    ("type / target", 180.0),
    ("attributes", 240.0),
];

pub(super) fn columns(widths: &[f32]) -> Vec<DbGridColumn> {
    DEFAULTS
        .iter()
        .enumerate()
        .map(|(i, (name, def))| DbGridColumn {
            name: (*name).into(),
            r#type: "".into(),
            width: widths.get(i).copied().unwrap_or(*def).max(40.0),
            sort: "".into(),
        })
        .collect()
}

pub(super) fn rows(detail: &ResourceDescriptor) -> Vec<DbGridRow> {
    let mut out = Vec::new();
    for (idx, field) in detail.fields.iter().enumerate() {
        let relation = detail
            .relations
            .iter()
            .find(|rel| rel.fields.iter().any(|f| f == &field.name));
        let kind_label = match (field.identity, relation.is_some()) {
            (true, true) => "pk · fk",
            (true, false) => "pk",
            (false, true) => "fk",
            (false, false) => "column",
        };
        let mut attrs = Vec::new();
        if field.identity {
            attrs.push("IDENTITY".to_string());
        }
        attrs.push(
            if field.data_type.nullable {
                "NULL"
            } else {
                "NOT NULL"
            }
            .to_string(),
        );
        if field.generated {
            attrs.push("GENERATED".to_string());
        }
        if let Some(def) = &field.default {
            attrs.push(format!("DEFAULT {def}"));
        }
        if let Some(rel) = relation {
            attrs.push(format!(
                "→ {} ({})",
                rel.target,
                rel.target_fields.join(", ")
            ));
        }
        let kind_style = if field.identity {
            "pk"
        } else if relation.is_some() {
            "fk"
        } else {
            "text"
        };
        let native = field.data_type.native.to_ascii_lowercase();
        let has_target = relation.is_some();
        out.push(row(
            idx + 1,
            [
                cell(kind_label, kind_style, false),
                cell(&field.name, "text", has_target),
                cell(&native, "number", false),
                cell(
                    &attrs.join(" · "),
                    if has_target { "fk" } else { "text" },
                    has_target,
                ),
            ],
        ));
    }
    // Relations without a covering field above still get their own row.
    for rel in detail
        .relations
        .iter()
        .filter(|rel| !rel.fields.iter().any(|f| detail.field(f).is_some()))
    {
        let target = format!("→ {} ({})", rel.target, rel.target_fields.join(", "));
        let attrs = format!("({}) {target}", rel.fields.join(", "));
        let no = out.len() + 1;
        out.push(row(
            no,
            [
                cell("relation", "fk", false),
                cell(&rel.name, "text", true),
                cell(&target, "fk", true),
                cell(&attrs, "text", true),
            ],
        ));
    }
    for index in &detail.indexes {
        let cols = format!("({})", index.fields.join(", "));
        let kind_attr = if index.unique { "UNIQUE" } else { "INDEX" };
        let no = out.len() + 1;
        out.push(row(
            no,
            [
                cell("index", "text", false),
                cell(&index.name, "text", false),
                cell(&cols, "text", false),
                cell(kind_attr, if index.unique { "bool" } else { "text" }, false),
            ],
        ));
    }
    for (key, value) in &detail.attributes {
        let no = out.len() + 1;
        out.push(row(
            no,
            [
                cell("attribute", "text", false),
                cell(key, "text", false),
                cell(value, "text", false),
                cell("", "text", false),
            ],
        ));
    }
    out
}

pub(super) fn status(detail: &ResourceDescriptor) -> (String, bool) {
    (
        format!(
            "structure · {} fields · {} relations · {} indexes",
            detail.fields.len(),
            detail.relations.len(),
            detail.indexes.len()
        ),
        false,
    )
}

fn cell(text: &str, kind: &str, fk: bool) -> DbCell {
    DbCell {
        text: text.into(),
        full_text: text.into(),
        kind: kind.into(),
        edited: false,
        fk,
    }
}

fn row(no: usize, cells: [DbCell; 4]) -> DbGridRow {
    DbGridRow {
        cells: ModelRc::new(VecModel::from(Vec::from(cells))),
        status: "".into(),
        number: no.to_string().into(),
    }
}
