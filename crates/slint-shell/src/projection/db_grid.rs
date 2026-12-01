//! Data-editor projections: tabs, grid model, and the status line.
//! Everything reads the kernel's `DbState`; nothing here mutates it.

#[path = "db_views.rs"]
pub(crate) mod views;

use slint::{ModelRc, VecModel};

use crate::{DbCell, DbGridColumn, DbGridRow, DbTabInfo};
use db::model::DataValue;
use kernel::db::DataTabKind;
use kernel::state::Editor;

// ── Tabs + grid ──────────────────────────────────────────────────────────────

pub fn db_tabs(ed: &Editor) -> Vec<DbTabInfo> {
    ed.db
        .tabs
        .iter()
        .map(|tab| {
            let title = if tab.structure {
                format!("{} [structure]", tab.title)
            } else {
                tab.title.clone()
            };
            DbTabInfo {
                id: tab.id as i32,
                title: title.into(),
                busy: tab.busy,
                pending: !tab.staged.is_empty(),
                active: ed.db.active_tab == Some(tab.id),
            }
        })
        .collect()
}

pub fn db_grid_title(ed: &Editor) -> String {
    ed.db
        .active_tab()
        .map(|t| t.title.clone())
        .unwrap_or_default()
}

/// Grid columns with widths (shell-owned resize state) and sort arrows.
pub fn db_columns(ed: &Editor, widths: &[f32]) -> Vec<DbGridColumn> {
    let Some(tab) = ed.db.active_tab() else {
        return Vec::new();
    };
    if tab.structure {
        return if tab.detail().is_some() {
            super::db_structure::columns(widths)
        } else {
            Vec::new()
        };
    }
    let column = |name: &str, native: &str, i: usize| DbGridColumn {
        name: name.to_string().into(),
        r#type: native.to_ascii_lowercase().into(),
        width: (widths.get(i).copied().unwrap_or(120.0)).max(40.0),
        sort: match tab.sort.clone() {
            Some((f, true)) if f == name => "asc".into(),
            Some((f, false)) if f == name => "desc".into(),
            _ => "".into(),
        },
    };
    if let Some(records) = tab.records() {
        return records
            .fields
            .iter()
            .enumerate()
            .map(|(i, f)| column(&f.name, &f.data_type.native, i))
            .collect();
    }
    tab.result()
        .map(|result| {
            result
                .columns
                .iter()
                .enumerate()
                .map(|(i, col)| column(&col.name, &col.data_type.native, i))
                .collect()
        })
        .unwrap_or_default()
}

/// Grid rows with the staged-edit overlay applied: edited cells show the
/// new value and a marker; deleted rows render struck; the staged insert
/// row renders appended.
pub fn db_rows(ed: &Editor) -> Vec<DbGridRow> {
    let Some(tab) = ed.db.active_tab() else {
        return Vec::new();
    };
    if tab.structure {
        return tab
            .detail()
            .map(super::db_structure::rows)
            .unwrap_or_default();
    }
    let detail = tab.detail();
    let relation_field = |col: usize| -> bool {
        detail.is_some_and(|d| {
            d.fields.get(col).is_some_and(|f| {
                d.relations
                    .iter()
                    .any(|rel| rel.fields.iter().any(|rf| rf == &f.name))
            })
        })
    };
    let mut rows: Vec<DbGridRow> = Vec::new();
    if let Some(records) = tab.records() {
        let first_page_row = records.window.start as usize;
        for (row_no, row) in records.rows.iter().enumerate() {
            let deleted = tab.staged.deletes.contains(&row_no);
            let cells: Vec<DbCell> = (0..records.fields.len())
                .map(|col| {
                    let staged = tab
                        .staged
                        .cells
                        .iter()
                        .find(|(r, c, _)| *r == row_no && *c == col)
                        .map(|(_, _, v)| v);
                    let effective =
                        staged.unwrap_or_else(|| row.values.get(col).unwrap_or(&DataValue::Null));
                    let fk = relation_field(col);
                    DbCell {
                        text: effective.render().into(),
                        full_text: effective.full_text().into(),
                        kind: effective.kind().into(),
                        edited: staged.is_some(),
                        fk,
                    }
                })
                .collect();
            rows.push(DbGridRow {
                cells: ModelRc::new(VecModel::from(cells)),
                status: if deleted { "deleted".into() } else { "".into() },
                number: (first_page_row + row_no + 1).to_string().into(),
            });
        }
        // The staged insert row renders under the fetched page.
        if tab.staged.insert_row {
            let insert_row_no = records.rows.len();
            let cells: Vec<DbCell> = (0..records.fields.len())
                .map(|col| {
                    let staged = tab
                        .staged
                        .cells
                        .iter()
                        .find(|(r, c, _)| *r == insert_row_no && *c == col)
                        .map(|(_, _, v)| v);
                    match staged {
                        Some(v) => DbCell {
                            text: v.render().into(),
                            full_text: v.full_text().into(),
                            kind: "inserted".into(),
                            edited: false,
                            fk: false,
                        },
                        None => DbCell {
                            text: "".into(),
                            full_text: "".into(),
                            kind: "inserted".into(),
                            edited: false,
                            fk: false,
                        },
                    }
                })
                .collect();
            rows.push(DbGridRow {
                cells: ModelRc::new(VecModel::from(cells)),
                status: "inserted".into(),
                number: "+".into(),
            });
        }
        return rows;
    }

    // Query tabs render their statement results.
    let Some(result) = tab.result() else {
        return rows;
    };
    for (row_no, cells) in result.rows.iter().enumerate() {
        let rendered: Vec<DbCell> = cells
            .iter()
            .enumerate()
            .map(|(col, v)| DbCell {
                text: v.render().into(),
                full_text: v.full_text().into(),
                kind: v.kind().into(),
                edited: false,
                fk: relation_field(col),
            })
            .collect();
        rows.push(DbGridRow {
            cells: ModelRc::new(VecModel::from(rendered)),
            status: "".into(),
            number: (row_no + 1).to_string().into(),
        });
    }
    rows
}

pub fn db_status(ed: &Editor) -> (String, bool) {
    let Some(tab) = ed.db.active_tab() else {
        return (String::new(), false);
    };
    if let Some(e) = &tab.error {
        return (e.clone(), true);
    }
    if tab.structure
        && let Some(detail) = tab.detail()
    {
        return super::db_structure::status(detail);
    }
    if let Some(records) = tab.records() {
        let n = records.rows.len();
        return (
            if records.truncated {
                format!("first {n} rows of the result set")
            } else {
                format!("{n} rows")
            },
            false,
        );
    }
    match tab.result() {
        Some(outcome) if outcome.is_query => {
            let n = outcome.rows.len();
            (
                if outcome.truncated {
                    format!("first {n} rows of the result set")
                } else {
                    format!("{n} rows")
                },
                false,
            )
        }
        Some(outcome) => (format!("{} rows affected", outcome.rows_affected), false),
        None => {
            if tab.busy {
                ("running…".to_string(), false)
            } else {
                (String::new(), false)
            }
        }
    }
}

pub fn db_row_count(ed: &Editor) -> String {
    let Some(tab) = ed.db.active_tab() else {
        return String::new();
    };
    if let Some(records) = tab.records() {
        return format!("{} rows", records.rows.len());
    }
    tab.result()
        .filter(|r| r.is_query)
        .map(|r| format!("{} rows", r.rows.len()))
        .unwrap_or_default()
}

pub fn db_elapsed(ed: &Editor) -> String {
    ed.db
        .active_tab()
        .and_then(|t| t.result())
        .map(|r| format!("{:.1} ms", r.elapsed_ms))
        .unwrap_or_default()
}

pub fn db_truncated(ed: &Editor) -> bool {
    let Some(tab) = ed.db.active_tab() else {
        return false;
    };
    if let Some(records) = tab.records() {
        return records.truncated;
    }
    tab.result().map(|r| r.truncated).unwrap_or(false)
}

pub fn db_page_info(ed: &Editor) -> String {
    let Some(tab) = ed.db.active_tab() else {
        return String::new();
    };
    if tab.structure || !matches!(tab.kind, DataTabKind::Table { .. }) {
        return String::new();
    }
    let Some(records) = tab.records() else {
        return String::new();
    };
    let n = records.rows.len();
    let from = records.window.start as usize + 1;
    if from == 1 && n < kernel::db::FETCH_LIMIT && !tab.busy {
        return format!("rows 1–{n}");
    }
    format!(
        "rows {from}–{} · page {}",
        from + n.saturating_sub(1),
        tab.page + 1
    )
}

pub fn db_can_edit(ed: &Editor) -> bool {
    let Some(tab) = ed.db.active_tab() else {
        return false;
    };
    !tab.structure && tab.is_editable()
}

pub fn db_pending_count(ed: &Editor) -> i32 {
    ed.db
        .active_tab()
        .map(|t| {
            (t.staged.update_count() + t.staged.delete_count() + t.staged.insert_count()) as i32
        })
        .unwrap_or(0)
}

pub fn db_has_tab(ed: &Editor) -> bool {
    ed.db.active_tab.is_some()
}

pub fn db_selected(ed: &Editor) -> (i32, i32) {
    ed.db
        .active_tab()
        .and_then(|t| t.selected)
        .map(|(r, c)| (r as i32, c as i32))
        .unwrap_or((-1, -1))
}

pub fn db_can_prev_page(ed: &Editor) -> bool {
    let Some(tab) = ed.db.active_tab() else {
        return false;
    };
    !tab.structure && matches!(tab.kind, DataTabKind::Table { .. }) && tab.page > 0 && !tab.busy
}

pub fn db_can_next_page(ed: &Editor) -> bool {
    let Some(tab) = ed.db.active_tab() else {
        return false;
    };
    !tab.structure
        && matches!(tab.kind, DataTabKind::Table { .. })
        && !tab.busy
        && (tab.records().is_some_and(|r| r.truncated) || tab.result().is_some_and(|r| r.truncated))
}
