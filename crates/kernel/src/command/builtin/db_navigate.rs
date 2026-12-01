//! Visual database navigation commands: structure view, reference jumps
//! (from data cells, structure rows, or explorer tree nodes), and a quick
//! peek at a resource's first rows.

use std::collections::HashMap;

use crate::command::args::{ArgSpec, ArgType, ArgValue};
use crate::state::Editor;
use db::model::NodeId;
use db::provider::{Filter, Predicate, PredicateOp};

use super::db_sources::source_id;
use super::db_tree::{open_record_tab, tab_id};

pub(super) fn register(editor: &mut Editor) {
    let cmds = &mut editor.commands;

    cmds.register_fn(
        "db-open-structure",
        "Open a resource's structure view (fields, identity, relations)",
        vec![
            ArgSpec::optional("path", ArgType::String, ArgValue::String(String::new())),
            ArgSpec::optional("source", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("tab", ArgType::Integer, ArgValue::Integer(0)),
        ],
        |editor, args| {
            let path = args
                .get("path")
                .and_then(|a| a.as_string())
                .unwrap_or_default();
            if !path.is_empty() {
                let id = source_id(editor, args)?;
                open_record_tab(editor, id, NodeId::new(path), Filter::None, true);
                return Ok(());
            }
            let tid = tab_id(editor, args)?;
            let Some(tab) = editor.db.tab_mut(tid) else {
                return Err("no such tab".to_string());
            };
            if tab.resource().is_none() {
                return Err("structure view is only available on record tabs".to_string());
            }
            tab.structure = true;
            tab.selected = None;
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-toggle-structure",
        "Toggle the active record tab between Data and Structure views",
        vec![ArgSpec::optional(
            "tab",
            ArgType::Integer,
            ArgValue::Integer(0),
        )],
        |editor, args| {
            let tid = tab_id(editor, args)?;
            let Some(tab) = editor.db.tab_mut(tid) else {
                return Err("no such tab".to_string());
            };
            if tab.resource().is_none() {
                return Err("structure view is only available on record tabs".to_string());
            }
            tab.structure = !tab.structure;
            tab.selected = None;
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-select-top",
        "Peek the first rows of a record resource",
        vec![
            ArgSpec::new("path", ArgType::String),
            ArgSpec::optional("source", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("limit", ArgType::Integer, ArgValue::Integer(100)),
        ],
        |editor, args| {
            let path = args
                .get("path")
                .and_then(|a| a.as_string())
                .filter(|s| !s.is_empty())
                .ok_or("a node id is required")?;
            let id = source_id(editor, args)?;
            // The read path is bounded anyway; peeking is an open of the
            // resource's first page.
            open_record_tab(editor, id, NodeId::new(path), Filter::None, false);
            Ok(())
        },
    );

    cmds.register_fn(
        "db-follow-fk",
        "Jump to the referenced resource or row for a reference relation",
        vec![
            ArgSpec::optional("tab", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("row", ArgType::Integer, ArgValue::Integer(-1)),
            ArgSpec::optional("column", ArgType::Integer, ArgValue::Integer(-1)),
            ArgSpec::optional("path", ArgType::String, ArgValue::String(String::new())),
            ArgSpec::optional("source", ArgType::Integer, ArgValue::Integer(0)),
        ],
        follow_fk,
    );
}

fn follow_fk(editor: &mut Editor, args: &HashMap<String, ArgValue>) -> Result<(), String> {
    let path = args
        .get("path")
        .and_then(|a| a.as_string())
        .unwrap_or_default();
    if !path.is_empty() {
        return follow_tree_fk(editor, args, path);
    }
    let tid = tab_id(editor, args)?;
    let (source_id, structure, selected, detail, records) = {
        let Some(tab) = editor.db.tab(tid) else {
            return Err("no such tab".to_string());
        };
        let detail = tab
            .detail()
            .cloned()
            .ok_or_else(|| "resource structure is not loaded".to_string())?;
        (
            tab.source_id,
            tab.structure,
            tab.selected,
            detail,
            tab.records().cloned(),
        )
    };
    let row_arg = args.get("row").and_then(|a| a.as_integer()).unwrap_or(-1);
    let col_arg = args
        .get("column")
        .and_then(|a| a.as_integer())
        .unwrap_or(-1);

    if structure {
        // Structure rows are fields first, then relations — a click on a
        // relation row opens the referenced resource's structure.
        let row = if row_arg >= 0 {
            Some(row_arg as usize)
        } else {
            selected.map(|(r, _)| r)
        }
        .ok_or_else(|| "select a reference row first".to_string())?;
        let relation = if row < detail.fields.len() {
            let field = &detail.fields[row].name;
            detail
                .relations
                .iter()
                .find(|rel| rel.fields.iter().any(|f| f == field))
        } else {
            detail.relations.get(row - detail.fields.len())
        }
        .ok_or_else(|| "row is not a reference relation".to_string())?;
        let target = relation
            .target_node
            .clone()
            .ok_or_else(|| "the provider cannot address the referenced resource".to_string())?;
        open_record_tab(editor, source_id, target, Filter::None, false);
        return Ok(());
    }

    let (row, col) = if row_arg >= 0 && col_arg >= 0 {
        (row_arg as usize, col_arg as usize)
    } else {
        selected.ok_or_else(|| "select a reference cell first".to_string())?
    };
    let records = records.ok_or_else(|| "no result set in this tab".to_string())?;
    let col_name = records
        .fields
        .get(col)
        .ok_or_else(|| "column out of range".to_string())?
        .name
        .clone();
    let relation = detail
        .relations
        .iter()
        .find(|rel| rel.fields.iter().any(|f| f == &col_name))
        .ok_or_else(|| format!("column {col_name} is not a reference relation"))?;
    let target = relation
        .target_node
        .clone()
        .ok_or_else(|| "the provider cannot address the referenced resource".to_string())?;
    // One predicate per relation field, values from the clicked row.
    let mut predicates = Vec::with_capacity(relation.fields.len());
    for (local_field, ref_field) in relation.fields.iter().zip(relation.target_fields.iter()) {
        if ref_field.is_empty() {
            return Err("referenced field is unknown".to_string());
        }
        let local_idx = records
            .fields
            .iter()
            .position(|f| f.name == *local_field)
            .ok_or_else(|| format!("field {local_field} is not in the result set"))?;
        let val = records
            .rows
            .get(row)
            .and_then(|r| r.values.get(local_idx))
            .ok_or_else(|| "row out of range".to_string())?;
        if val.is_null() {
            return Err("reference value is NULL".to_string());
        }
        predicates.push(Predicate::new(
            ref_field.clone(),
            PredicateOp::Eq,
            val.clone(),
        ));
    }
    open_record_tab(
        editor,
        source_id,
        target,
        Filter::Predicates(predicates),
        false,
    );
    Ok(())
}

/// Tree-mode reference jump: the relation node carries the minted id of
/// the referenced resource; the jump opens its structure view.
fn follow_tree_fk(
    editor: &mut Editor,
    args: &HashMap<String, ArgValue>,
    path: &str,
) -> Result<(), String> {
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() != 6 || parts[4] != "foreign-keys" {
        return Err("not a reference tree node".to_string());
    }
    let id = source_id(editor, args)?;
    let parent_key = format!("/{}/{}/{}/{}", parts[0], parts[1], parts[2], parts[3]);
    let relation_name = parts[5];
    let target = editor
        .db
        .tree(id)
        .node(&parent_key)
        .and_then(|n| {
            n.children
                .iter()
                .find(|c| c.label == relation_name)
                .and_then(|c| c.metadata.get(db::provider::meta::TARGET_NODE))
        })
        .ok_or_else(|| format!("reference relation {relation_name} not found"))?;
    open_record_tab(editor, id, NodeId::new(target), Filter::None, false);
    Ok(())
}
