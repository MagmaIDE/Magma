//! Data-editor grid commands: selection, copy, cell edits, row
//! insert/delete, Apply (one transaction through the mutator), and
//! revert.  Edits stay staged until Apply, which resolves each row's
//! identity from the fetched page — providers without identity refuse.

use std::collections::HashMap;

use crate::command::args::{ArgSpec, ArgType, ArgValue};
use crate::db::DbEvent;
use crate::runtime::BackgroundEvent;
use crate::state::Editor;
use db::model::{DataValue, RecordIdentity};
use db::provider::{MutationBatch, MutationOp};

use super::db_tree::{fetch_table_page, tab_id};

pub(super) fn register(editor: &mut Editor) {
    let cmds = &mut editor.commands;

    cmds.register_fn(
        "db-grid-select",
        "Select a grid cell",
        vec![
            ArgSpec::optional("tab", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("row", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("column", ArgType::Integer, ArgValue::Integer(0)),
        ],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            let (row, col) = row_col(args)?;
            if let Some(tab) = editor.db.tab_mut(tab_id) {
                tab.selected = Some((row, col));
            }
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-grid-copy",
        "Copy the selected cell (or its whole row with 'row')",
        vec![
            ArgSpec::optional("tab", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("scope", ArgType::String, ArgValue::String("cell".into())),
        ],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            let scope = args
                .get("scope")
                .and_then(|a| a.as_string())
                .unwrap_or("cell");
            let Some(tab) = editor.db.tab(tab_id) else {
                return Err("no such tab".to_string());
            };
            let Some(records) = tab.records() else {
                return Err("no result set in this tab".to_string());
            };
            let Some((row, col)) = tab.selected else {
                return Err("no cell selected".to_string());
            };
            let staged_val = |r: usize, c: usize| {
                tab.staged
                    .cells
                    .iter()
                    .find(|(sr, sc, _)| *sr == r && *sc == c)
                    .map(|(_, _, v)| v)
            };
            let row_values = |r: usize| -> Option<Vec<&DataValue>> {
                let row = records.rows.get(r)?;
                Some(
                    (0..records.fields.len())
                        .map(|c| {
                            staged_val(r, c)
                                .unwrap_or_else(|| row.values.get(c).unwrap_or(&DataValue::Null))
                        })
                        .collect(),
                )
            };
            let text = if scope == "row" {
                row_values(row)
                    .map(|values| {
                        values
                            .iter()
                            .map(|v| v.render())
                            .collect::<Vec<_>>()
                            .join("\t")
                    })
                    .unwrap_or_default()
            } else {
                staged_val(row, col)
                    .map(|v| v.full_text())
                    .or_else(|| {
                        records
                            .rows
                            .get(row)
                            .and_then(|r| r.values.get(col))
                            .map(|v| v.full_text())
                    })
                    .unwrap_or_default()
            };
            if text.is_empty() {
                return Ok(());
            }
            editor.clipboard.set_text(&text);
            editor.show_message(crate::state::MessageKind::Info, "Copied to clipboard");
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-grid-edit-cell",
        "Stage a cell edit against the fetched page (staged until Apply)",
        vec![
            ArgSpec::optional("tab", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("row", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("column", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("value", ArgType::String, ArgValue::String(String::new())),
        ],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            let (row, col) = row_col(args)?;
            let value = args
                .get("value")
                .and_then(|a| a.as_string())
                .unwrap_or_default()
                .to_string();
            let Some(tab) = editor.db.tab(tab_id) else {
                return Err("no such tab".to_string());
            };
            if !tab.is_editable() {
                return Err(
                    "this resource is read-only or has no identity; rows cannot be edited"
                        .to_string(),
                );
            }
            let Some(records) = tab.records() else {
                return Err("no result set in this tab".to_string());
            };
            if col >= records.fields.len() || row >= records.rows.len() {
                return Err("cell out of range".to_string());
            }
            if tab.row_identity(row).is_none() {
                return Err("row has no identity; it cannot be edited".to_string());
            }
            let parsed = DataValue::parse_for_type(&value, &records.fields[col].data_type)?;
            let Some(tab) = editor.db.tab_mut(tab_id) else {
                return Ok(());
            };
            // One staged edit per cell: a second edit replaces the first.
            tab.staged
                .cells
                .retain(|(r, c, _)| !(*r == row && *c == col));
            tab.staged.cells.push((row, col, parsed));
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-grid-new-row",
        "Stage an empty insert row (staged until Apply)",
        vec![ArgSpec::optional(
            "tab",
            ArgType::Integer,
            ArgValue::Integer(0),
        )],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            let field_count = {
                let Some(tab) = editor.db.tab(tab_id) else {
                    return Err("no such tab".to_string());
                };
                if !tab.is_editable() {
                    return Err(
                        "this resource is read-only or has no identity; rows cannot be inserted"
                            .to_string(),
                    );
                }
                tab.detail().map(|d| d.fields.len()).unwrap_or(0)
            };
            let Some(tab) = editor.db.tab_mut(tab_id) else {
                return Ok(());
            };
            let insert_row_idx = tab.records().map(|r| r.rows.len()).unwrap_or(0);
            tab.staged.insert_row = true;
            tab.selected = Some((insert_row_idx.min(field_count.saturating_sub(1)), 0));
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-grid-new-cell",
        "Set a field of the staged insert row (staged until Apply)",
        vec![
            ArgSpec::optional("tab", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("column", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("value", ArgType::String, ArgValue::String(String::new())),
        ],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            let col = args
                .get("column")
                .and_then(|a| a.as_integer())
                .unwrap_or(0)
                .max(0) as usize;
            let value = args
                .get("value")
                .and_then(|a| a.as_string())
                .unwrap_or_default()
                .to_string();
            let Some(tab) = editor.db.tab_mut(tab_id) else {
                return Err("no such tab".to_string());
            };
            if !tab.staged.insert_row {
                return Err("no staged insert row; run db-grid-new-row first".to_string());
            }
            let Some(records) = tab.records() else {
                return Err("no result set in this tab".to_string());
            };
            if col >= records.fields.len() {
                return Err("column out of range".to_string());
            }
            let parsed = DataValue::parse_for_type(&value, &records.fields[col].data_type)?;
            let insert_row_idx = records.rows.len();
            // One staged cell per field of the insert row.
            tab.staged
                .cells
                .retain(|(r, c, _)| !(*r == insert_row_idx && *c == col));
            tab.staged.cells.push((insert_row_idx, col, parsed));
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-grid-delete-row",
        "Stage a row delete (staged until Apply)",
        vec![
            ArgSpec::optional("tab", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("row", ArgType::Integer, ArgValue::Integer(0)),
        ],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            let (row, _) = row_col(args)?;
            {
                let Some(tab) = editor.db.tab(tab_id) else {
                    return Err("no such tab".to_string());
                };
                if !tab.is_editable() {
                    return Err(
                        "this resource is read-only or has no identity; rows cannot be deleted"
                            .to_string(),
                    );
                }
                let Some(records) = tab.records() else {
                    return Err("no result set in this tab".to_string());
                };
                let rows_len = records.rows.len();
                // Deleting the staged insert row just removes it.
                if row >= rows_len {
                    if tab.staged.insert_row {
                        let Some(tab) = editor.db.tab_mut(tab_id) else {
                            return Ok(());
                        };
                        tab.staged.insert_row = false;
                        tab.staged.cells.retain(|(r, _, _)| *r < rows_len);
                        tab.selected = rows_len.checked_sub(1).map(|r| (r, 0));
                        editor.frame_dirty = true;
                    }
                    return Ok(());
                }
                if tab.row_identity(row).is_none() {
                    return Err("row has no identity; it cannot be deleted".to_string());
                }
            }
            let Some(tab) = editor.db.tab_mut(tab_id) else {
                return Ok(());
            };
            // Editing and deleting the same row collapse to the delete.
            tab.staged.cells.retain(|(r, _, _)| *r != row);
            if !tab.staged.deletes.contains(&row) {
                tab.staged.deletes.push(row);
            }
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-grid-revert",
        "Drop staged edits (one row, or everything without a row)",
        vec![
            ArgSpec::optional("tab", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("row", ArgType::Integer, ArgValue::Integer(-1)),
        ],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            let Some(tab) = editor.db.tab_mut(tab_id) else {
                return Err("no such tab".to_string());
            };
            let fetched = tab.records().map(|r| r.rows.len()).unwrap_or(0);
            match args.get("row").and_then(|a| a.as_integer()) {
                Some(row) if row >= 0 => tab.staged.revert_row(row as usize, fetched),
                _ => tab.staged.clear(),
            }
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-grid-apply",
        "Apply staged edits in one transaction through the mutator, then refetch the page",
        vec![ArgSpec::optional(
            "tab",
            ArgType::Integer,
            ArgValue::Integer(0),
        )],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            let batch = {
                let Some(tab) = editor.db.tab(tab_id) else {
                    return Err("no such tab".to_string());
                };
                if tab.staged.is_empty() {
                    return Ok(());
                }
                let Some(resource) = tab.resource().cloned() else {
                    return Err("not a record tab".to_string());
                };
                let Some(records) = tab.records() else {
                    return Err("no result set in this tab".to_string());
                };
                build_batch(
                    &resource,
                    records,
                    tab.detail().map(|d| d.fields.as_ref()),
                    &tab.staged,
                )?
            };
            let mutator = editor
                .db
                .sessions
                .get(&tab_source(editor, tab_id)?)
                .and_then(|s| s.capabilities().mutator.clone())
                .ok_or_else(|| "source is not connected".to_string())?;
            match editor.background.as_ref() {
                Some(bg) => {
                    let sender = bg.sender.clone();
                    bg.spawn_blocking(move || {
                        let result = mutator.apply(&batch);
                        logging::LogErr::log_warn(sender.send(BackgroundEvent::Db(
                            DbEvent::EditsApplied { tab_id, result },
                        )));
                    });
                }
                None => {
                    let result = mutator.apply(&batch);
                    let failed = result.as_ref().err().cloned();
                    editor.db.apply_edits(tab_id, result);
                    let job = editor.db.take_next_job();
                    if let Some(tab) = editor.db.tab_mut(tab_id) {
                        tab.busy = true;
                        tab.job = job;
                    }
                    fetch_table_page(editor, tab_id);
                    if let Some(e) = failed {
                        return Err(e);
                    }
                }
            }
            editor.frame_dirty = true;
            Ok(())
        },
    );
}

fn tab_source(editor: &Editor, tab_id: u64) -> Result<u64, String> {
    editor
        .db
        .tab(tab_id)
        .map(|t| t.source_id)
        .ok_or_else(|| "no such tab".to_string())
}

/// Resolve staged page-addressed edits into provider-addressed operations:
/// each fetched row's identity targets it, the cell's fetched value backs
/// the optimistic-concurrency compare, and the insert row becomes field
/// values.  Generated fields stay out of inserts.
fn build_batch(
    resource: &db::model::NodeId,
    records: &db::model::RecordSet,
    fields: Option<&[db::model::FieldDescriptor]>,
    staged: &crate::db::StagedEdits,
) -> Result<MutationBatch, String> {
    let mut batch = MutationBatch::new(resource.clone());
    let fetched_rows = records.rows.len();
    let fields: &[db::model::FieldDescriptor] = fields.unwrap_or(&records.fields);

    // Inserts first so their row indices resolve consistently.
    if staged.insert_row {
        let mut values = Vec::new();
        for (row, col, value) in &staged.cells {
            if *row >= fetched_rows {
                if let Some(field) = fields.get(*col) {
                    values.push((field.name.clone(), value.clone()));
                }
            }
        }
        batch.push(MutationOp::Insert { values });
    }
    for (row, col, value) in &staged.cells {
        if *row >= fetched_rows {
            continue;
        }
        let Some(field) = fields.get(*col) else {
            return Err("column out of range".to_string());
        };
        let identity = row_identity(records, *row)?;
        let compare = records
            .rows
            .get(*row)
            .and_then(|r| r.values.get(*col))
            .cloned();
        batch.push(MutationOp::Update {
            identity,
            field: field.name.clone(),
            value: value.clone(),
            compare,
        });
    }
    for &row in &staged.deletes {
        let identity = row_identity(records, row)?;
        batch.push(MutationOp::Delete { identity });
    }
    Ok(batch)
}

fn row_identity(records: &db::model::RecordSet, row: usize) -> Result<RecordIdentity, String> {
    records
        .rows
        .get(row)
        .and_then(|r| r.identity.clone())
        .filter(|i| !i.is_empty())
        .ok_or_else(|| "row has no identity; it cannot be targeted".to_string())
}

fn row_col(args: &HashMap<String, ArgValue>) -> Result<(usize, usize), String> {
    let row = args
        .get("row")
        .and_then(|a| a.as_integer())
        .unwrap_or(0)
        .max(0) as usize;
    let col = args
        .get("column")
        .and_then(|a| a.as_integer())
        .unwrap_or(0)
        .max(0) as usize;
    Ok((row, col))
}
