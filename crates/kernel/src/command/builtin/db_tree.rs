//! Explorer tree commands: lazy expand/collapse, per-node refresh, full
//! synchronize, and opening a record resource in the data editor.

use std::collections::HashMap;

use crate::command::args::{ArgSpec, ArgType, ArgValue};
use crate::db::DbEvent;
use crate::runtime::BackgroundEvent;
use crate::state::Editor;
use db::model::NodeId;
use db::provider::{Filter, ReadRequest, SortKey};

use super::db_sources::{introspect_dispatch, source_id};

pub(super) fn register(editor: &mut Editor) {
    let cmds = &mut editor.commands;

    cmds.register_fn(
        "db-expand",
        "Expand a tree node, introspecting it on first open",
        vec![ArgSpec::new("path", ArgType::String)],
        |editor, args| {
            let path = path_arg(args)?;
            let id = source_id(editor, args)?;
            let status = editor
                .db
                .tree(id)
                .node(&path)
                .map(|n| n.status.clone())
                .unwrap_or(crate::db::NodeStatus::NotLoaded);
            match status {
                crate::db::NodeStatus::Loading => {}
                crate::db::NodeStatus::Loaded => {
                    editor.db.tree_mut(id).mark_expanded(&path);
                }
                crate::db::NodeStatus::NotLoaded | crate::db::NodeStatus::Failed(_) => {
                    introspect_dispatch(editor, id, &path)?
                }
            }
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-collapse",
        "Collapse a tree node",
        vec![ArgSpec::new("path", ArgType::String)],
        |editor, args| {
            let path = path_arg(args)?;
            let id = source_id(editor, args)?;
            editor.db.tree_mut(id).collapse(&path);
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-refresh-node",
        "Re-introspect one tree node (its cached children drop)",
        vec![ArgSpec::new("path", ArgType::String)],
        |editor, args| {
            let path = path_arg(args)?;
            let id = source_id(editor, args)?;
            introspect_dispatch(editor, id, &path)?;
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-refresh-source",
        "Synchronize a data source: drop the tree cache and reload",
        vec![ArgSpec::optional(
            "source",
            ArgType::Integer,
            ArgValue::Integer(0),
        )],
        |editor, args| {
            let id = source_id(editor, args)?;
            editor.db.tree_mut(id).clear();
            editor.db.tree_mut(id).mark_loading("/");
            introspect_dispatch(editor, id, "/")?;
            crate::db::dispatch_catalog(editor, id);
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-open-table",
        "Open a record resource in the data editor",
        vec![ArgSpec::new("path", ArgType::String)],
        |editor, args| {
            let path = path_arg(args)?;
            let id = source_id(editor, args)?;
            open_record_tab(editor, id, NodeId::new(path), Filter::None, false);
            Ok(())
        },
    );

    cmds.register_fn(
        "db-grid-page",
        "Move the data editor's page by delta pages",
        vec![
            ArgSpec::optional("tab", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("delta", ArgType::Integer, ArgValue::Integer(0)),
        ],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            let delta = args.get("delta").and_then(|a| a.as_integer()).unwrap_or(0) as i64;
            let job = editor.db.take_next_job();
            {
                let Some(tab) = editor.db.tab_mut(tab_id) else {
                    return Err("no such tab".to_string());
                };
                tab.page = (tab.page as i64 + delta).max(0) as usize;
                tab.busy = true;
                tab.job = job;
            }
            fetch_table_page(editor, tab_id);
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-grid-sort",
        "Cycle the data editor's sort column (asc → desc → none)",
        vec![
            ArgSpec::optional("tab", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("column", ArgType::Integer, ArgValue::Integer(0)),
        ],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            let column = args
                .get("column")
                .and_then(|a| a.as_integer())
                .unwrap_or(0)
                .max(0) as usize;
            let job = editor.db.take_next_job();
            {
                let Some(tab) = editor.db.tab_mut(tab_id) else {
                    return Err("no such tab".to_string());
                };
                // Sort by field name — indices shift with column sets.
                let field = tab
                    .detail()
                    .and_then(|d| d.fields.get(column))
                    .map(|f| f.name.clone());
                let Some(field) = field else {
                    return Ok(());
                };
                tab.sort = match tab.sort.clone() {
                    Some((f, true)) if f == field => Some((field, false)),
                    Some((f, false)) if f == field => None,
                    _ => Some((field, true)),
                };
                tab.page = 0;
                tab.busy = true;
                tab.job = job;
            }
            fetch_table_page(editor, tab_id);
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-grid-filter",
        "Set the data editor's provider-language filter and reload page 0",
        vec![
            ArgSpec::optional("tab", ArgType::Integer, ArgValue::Integer(0)),
            ArgSpec::optional("filter", ArgType::String, ArgValue::String(String::new())),
        ],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            let filter = args
                .get("filter")
                .and_then(|a| a.as_string())
                .unwrap_or_default()
                .to_string();
            let job = editor.db.take_next_job();
            {
                let Some(tab) = editor.db.tab_mut(tab_id) else {
                    return Err("no such tab".to_string());
                };
                tab.filter = Filter::Raw(filter);
                tab.page = 0;
                tab.busy = true;
                tab.job = job;
            }
            fetch_table_page(editor, tab_id);
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-grid-refresh",
        "Reload the data editor's current page",
        vec![ArgSpec::optional(
            "tab",
            ArgType::Integer,
            ArgValue::Integer(0),
        )],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            let job = editor.db.take_next_job();
            {
                let Some(tab) = editor.db.tab_mut(tab_id) else {
                    return Err("no such tab".to_string());
                };
                tab.busy = true;
                tab.job = job;
            }
            fetch_table_page(editor, tab_id);
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-close-tab",
        "Close a data tab",
        vec![ArgSpec::optional(
            "tab",
            ArgType::Integer,
            ArgValue::Integer(0),
        )],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            editor.db.close_tab(tab_id);
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-select-tab",
        "Focus a data tab",
        vec![ArgSpec::optional(
            "tab",
            ArgType::Integer,
            ArgValue::Integer(0),
        )],
        |editor, args| {
            let tab_id = tab_id(editor, args)?;
            if editor.db.tab(tab_id).is_some() {
                editor.db.active_tab = Some(tab_id);
            }
            editor.frame_dirty = true;
            Ok(())
        },
    );
}

/// Open (or focus) the record-browser tab for a resource.  The filter is
/// either a provider-language fragment from the filter bar or structured
/// predicates a generic flow (a reference jump) built.
pub(super) fn open_record_tab(
    editor: &mut Editor,
    source_id: u64,
    resource: NodeId,
    filter: Filter,
    structure: bool,
) -> u64 {
    if let Some(existing) =
        editor.db.tabs.iter_mut().find(|t| {
            t.source_id == source_id && t.resource() == Some(&resource) && t.filter == filter
        })
    {
        let tab_id = existing.id;
        existing.structure = structure;
        let needs_fetch =
            !existing.busy && (existing.record_set.is_none() || existing.error.is_some());
        if needs_fetch {
            existing.busy = true;
            existing.error = None;
        }
        editor.db.active_tab = Some(tab_id);
        if needs_fetch {
            let job = editor.db.take_next_job();
            if let Some(t) = editor.db.tab_mut(tab_id) {
                t.job = job;
            }
            fetch_table_page(editor, tab_id);
        }
        editor.ui_requests.push("database".to_string());
        editor.frame_dirty = true;
        return tab_id;
    }

    let tab_id = editor.db.take_next_tab_id();
    let job = editor.db.take_next_job();
    let title = editor
        .db
        .tree(source_id)
        .nodes
        .values()
        .flat_map(|n| n.children.iter())
        .find(|c| c.id.as_str() == resource.as_str())
        .map(|c| c.label.clone())
        .unwrap_or_else(|| "records".to_string());
    editor.db.tabs.push(crate::db::DataTab {
        id: tab_id,
        source_id,
        kind: crate::db::DataTabKind::Table {
            resource: resource.clone(),
            detail: None,
        },
        results: Vec::new(),
        active_result: 0,
        record_set: None,
        title,
        page: 0,
        sort: None,
        filter,
        staged: Default::default(),
        selected: None,
        busy: true,
        job,
        error: None,
        structure,
        view_mode: db::model::ViewMode::Table,
        viewer_open: false,
    });
    editor.db.active_tab = Some(tab_id);
    fetch_table_page(editor, tab_id);
    editor.ui_requests.push("database".to_string());
    editor.frame_dirty = true;
    tab_id
}

/// The one place that (re)fetches a record tab: the resource descriptor
/// always refreshes first, then the page — one background task, two
/// events.
pub(super) fn fetch_table_page(editor: &mut Editor, tab_id: u64) {
    let Some(tab) = editor.db.tab(tab_id) else {
        return;
    };
    let source_id = tab.source_id;
    let job = tab.job;
    let page = tab.page;
    let sort = tab.sort.clone();
    let filter = tab.filter.clone();
    let resource = tab.resource().cloned();
    let Some(session) = editor.db.sessions.get(&source_id).cloned() else {
        if let Some(tab) = editor.db.tab_mut(tab_id) {
            tab.busy = false;
            tab.error = Some("source is not connected".to_string());
        }
        return;
    };
    let reader = session.capabilities().reader.clone();

    match editor.background.as_ref() {
        Some(bg) => {
            let sender = bg.sender.clone();
            bg.spawn_blocking(move || {
                let Some(resource) = resource else {
                    logging::LogErr::log_warn(sender.send(BackgroundEvent::Db(
                        DbEvent::PageDone {
                            job,
                            tab_id,
                            page: Err("not a record tab".to_string()),
                        },
                    )));
                    return;
                };
                if let Some(catalog) = session.capabilities().catalog.as_ref() {
                    let detail = catalog.resource_detail(&resource);
                    logging::LogErr::log_warn(sender.send(BackgroundEvent::Db(
                        DbEvent::ResourceDetail {
                            tab_id,
                            detail: detail.clone(),
                        },
                    )));
                }
                let request = page_request(&resource, &sort, &filter, page, crate::db::FETCH_LIMIT);
                let page = match reader.as_ref() {
                    Some(reader) => reader.read(&request),
                    None => Err("this source cannot read records".to_string()),
                };
                logging::LogErr::log_warn(sender.send(BackgroundEvent::Db(DbEvent::PageDone {
                    job,
                    tab_id,
                    page,
                })));
            });
        }
        None => {
            // Inline path for tests: detail then page, applied directly.
            let Some(resource) = resource else {
                editor
                    .db
                    .apply_page(job, tab_id, Err("not a record tab".into()));
                editor.frame_dirty = true;
                return;
            };
            if let Some(catalog) = session.capabilities().catalog.as_ref() {
                if let Ok(detail) = catalog.resource_detail(&resource)
                    && let Some(tab) = editor.db.tab_mut(tab_id)
                    && let crate::db::DataTabKind::Table { detail: d, .. } = &mut tab.kind
                {
                    *d = Some(detail);
                }
            }
            let request = page_request(&resource, &sort, &filter, page, crate::db::FETCH_LIMIT);
            let page = match reader.as_ref() {
                Some(reader) => reader.read(&request),
                None => Err("this source cannot read records".to_string()),
            };
            editor.db.apply_page(job, tab_id, page);
            editor.frame_dirty = true;
        }
    }
}

fn page_request(
    resource: &NodeId,
    sort: &Option<(String, bool)>,
    filter: &Filter,
    page: usize,
    limit: usize,
) -> ReadRequest {
    let mut request = ReadRequest::new(resource.clone(), limit).with_offset((page * limit) as u64);
    match filter {
        Filter::None => {}
        Filter::Raw(text) => request = request.with_filter(Filter::Raw(text.clone())),
        Filter::Predicates(predicates) => {
            request = request.with_filter(Filter::Predicates(predicates.clone()))
        }
    }
    if let Some((field, ascending)) = sort {
        request = request.with_sort([SortKey {
            field: field.clone(),
            ascending: *ascending,
        }]);
    }
    request
}

fn path_arg(args: &HashMap<String, ArgValue>) -> Result<String, String> {
    args.get("path")
        .and_then(|a| a.as_string())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "a node id is required".to_string())
}

pub(super) fn tab_id(editor: &mut Editor, args: &HashMap<String, ArgValue>) -> Result<u64, String> {
    // 0 is the optional arg's injected default; real tab ids start at 1.
    if let Some(v) = args.get("tab").and_then(|a| a.as_integer())
        && v > 0
    {
        return Ok(v as u64);
    }
    editor
        .db
        .active_tab
        .ok_or_else(|| "no active data tab".to_string())
}
