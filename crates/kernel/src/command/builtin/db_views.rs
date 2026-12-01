//! Presentation commands for database tabs: view mode switching
//! (table/document/kv/json/hex), value viewer toggle, and explicit NULL
//! staging for nullable text columns.

use crate::command::args::{ArgSpec, ArgType, ArgValue};
use crate::state::Editor;
use db::model::{DataValue, ViewMode};

use super::db_tree::tab_id;

pub(super) fn register(editor: &mut Editor) {
    let cmds = &mut editor.commands;

    cmds.register_fn(
        "db-set-view-mode",
        "Set the active data tab's presentation mode (table, document, kv, json, hex)",
        vec![
            ArgSpec::optional("tab", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("mode", ArgType::String, ArgValue::String("table".into())),
        ],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            let mode_str = args
                .get("mode")
                .and_then(|a| a.as_string())
                .unwrap_or("table");
            let mode = ViewMode::parse(mode_str)
                .ok_or_else(|| format!("unknown view mode: {mode_str}"))?;
            let Some(tab) = editor.db.tab_mut(tab_id) else {
                return Err("no such tab".to_string());
            };
            tab.structure = false;
            tab.view_mode = mode;
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-toggle-viewer",
        "Toggle the lossless value viewer for the selected cell",
        vec![ArgSpec::optional(
            "tab",
            ArgType::Integer,
            ArgValue::Integer(0),
        )],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            let Some(tab) = editor.db.tab_mut(tab_id) else {
                return Err("no such tab".to_string());
            };
            tab.viewer_open = !tab.viewer_open;
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-grid-set-null",
        "Stage NULL for a nullable cell (avoids ambiguity with the literal text \"null\")",
        vec![
            ArgSpec::optional("tab", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("row", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("column", ArgType::Integer, ArgValue::Integer(0)),
        ],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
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
            let Some(tab) = editor.db.tab(tab_id) else {
                return Err("no such tab".to_string());
            };
            if !tab.is_editable() {
                return Err("this resource is read-only or has no identity".to_string());
            }
            let Some(records) = tab.records() else {
                return Err("no result set in this tab".to_string());
            };
            let Some(field) = records.fields.get(col) else {
                return Err("column out of range".to_string());
            };
            if !field.data_type.nullable {
                return Err(format!("column {} is NOT NULL", field.name));
            }
            if row >= records.rows.len() || tab.row_identity(row).is_none() {
                return Err("row out of range or has no identity".to_string());
            }
            let Some(tab) = editor.db.tab_mut(tab_id) else {
                return Ok(());
            };
            tab.staged
                .cells
                .retain(|(r, c, _)| !(*r == row && *c == col));
            tab.staged.cells.push((row, col, DataValue::Null));
            editor.frame_dirty = true;
            Ok(())
        },
    );
}
