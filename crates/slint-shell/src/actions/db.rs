//! Database tool-window wiring: toolbar, explorer tree, data tabs, the
//! grid, and the connection dialog.  All state changes run through kernel
//! commands; this layer only translates UI events into them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use kernel::command::args::ArgValue;
use kernel::command::execute_command;
use slint::ComponentHandle;
use std::sync::LazyLock;

use crate::actions::context_menu;
use crate::app_state::DbDialog;
use crate::{AppState, AppWindow, context, sync::refresh};

/// The registered providers, in picker order.  Defaults and form shape
/// come from each descriptor — no driver checks here.
pub(crate) fn providers() -> &'static [db::provider::ProviderDescriptor] {
    static P: LazyLock<Vec<db::provider::ProviderDescriptor>> = LazyLock::new(|| {
        db::provider::sql_registry()
            .providers()
            .into_iter()
            .cloned()
            .collect()
    });
    &P
}

fn provider(index: usize) -> Option<&'static db::provider::ProviderDescriptor> {
    providers().get(index)
}

fn provider_by_id(id: &str) -> Option<(usize, &'static db::provider::ProviderDescriptor)> {
    providers()
        .iter()
        .position(|p| p.id.as_str() == id)
        .map(|i| (i, &providers()[i]))
}

/// Declared default of one schema field, parsed where callers need it.
fn schema_default(descriptor: &db::provider::ProviderDescriptor, field: &str) -> Option<String> {
    descriptor
        .schema
        .iter()
        .find(|f| f.id == field)
        .and_then(|f| f.default.clone())
}

fn schema_choice_values(descriptor: &db::provider::ProviderDescriptor, field: &str) -> Vec<String> {
    descriptor
        .schema
        .iter()
        .find(|f| f.id == field)
        .and_then(|f| match &f.kind {
            db::provider::FormKind::Choice(values) => {
                Some(values.iter().map(|(v, _)| v.clone()).collect())
            }
            _ => None,
        })
        .unwrap_or_default()
}

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_toggle(move || {
            let mut s = state.borrow_mut();
            s.db_open = !s.db_open;
            if s.db_open {
                s.agent_open = false;
                s.build_open = false;
                s.containers_open = false;
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_source_changed(move |name| {
            let mut s = state.borrow_mut();
            if let Some(src) = s.editor.db.sources.iter().find(|x| x.name == name.as_str()) {
                let id = src.id();
                s.editor.db.active = Some(id);
                if !s.editor.db.is_connected(id) {
                    run_s(
                        &mut s,
                        "db-connect",
                        &[("source", ArgValue::Integer(id as i64))],
                    );
                }
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_toolbar(move |action| {
            let mut s = state.borrow_mut();
            toolbar(&weak, &mut s, &action);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_tree_clicked(move |key| {
            let mut s = state.borrow_mut();
            tree_clicked(&weak, &mut s, &key);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_tree_opened(move |key| {
            let mut s = state.borrow_mut();
            tree_opened(&weak, &mut s, &key);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_tree_context(move |key, x, y| {
            let mut s = state.borrow_mut();
            s.context_menu = Some(context::ContextTarget::DbNode(key.to_string()));
            s.context_path = key.to_string();
            context_menu::raise(&weak, &mut s, x, y);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_tree_filter_edited(move || {
            let mut s = state.borrow_mut();
            s.db_tree_filter = query_of(&weak, "db-tree-filter");
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_tab_selected(move |id| {
            let mut s = state.borrow_mut();
            run_s(
                &mut s,
                "db-select-tab",
                &[("tab", ArgValue::Integer(id as i64))],
            );
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_tab_closed(move |id| {
            let mut s = state.borrow_mut();
            run_s(
                &mut s,
                "db-close-tab",
                &[("tab", ArgValue::Integer(id as i64))],
            );
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_sort_clicked(move |col| {
            let mut s = state.borrow_mut();
            run_s(
                &mut s,
                "db-grid-sort",
                &[("column", ArgValue::Integer(col as i64))],
            );
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_filter_accepted(move || {
            let mut s = state.borrow_mut();
            let filter = query_of(&weak, "db-filter-text");
            run_s(
                &mut s,
                "db-grid-filter",
                &[("filter", ArgValue::String(filter))],
            );
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_grid_select(move |row, col| {
            let mut s = state.borrow_mut();
            run_s(
                &mut s,
                "db-grid-select",
                &[
                    ("row", ArgValue::Integer(row as i64)),
                    ("column", ArgValue::Integer(col as i64)),
                ],
            );
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_grid_edit_committed(move |row, col, text| {
            let mut s = state.borrow_mut();
            // An empty box commits NULL; the new-row path stages cells.
            let editing_insert = s
                .editor
                .db
                .active_tab()
                .map(|t| t.staged.insert_row)
                .unwrap_or(false);
            let row_is_insert = {
                let rows = s
                    .editor
                    .db
                    .active_tab()
                    .and_then(|t| t.records())
                    .map(|r| r.rows.len())
                    .unwrap_or(0);
                (row as usize) >= rows
            };
            let cmd = if editing_insert && row_is_insert {
                "db-grid-new-cell"
            } else {
                "db-grid-edit-cell"
            };
            run_s(
                &mut s,
                cmd,
                &[
                    ("row", ArgValue::Integer(row as i64)),
                    ("column", ArgValue::Integer(col as i64)),
                    ("value", ArgValue::String(text.to_string())),
                ],
            );
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_grid_action(move |action| {
            let mut s = state.borrow_mut();
            grid_action(&weak, &mut s, &action);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_col_resized(move |col, delta| {
            let mut s = state.borrow_mut();
            let Some(tab) = s.editor.db.active_tab else {
                return;
            };
            let count = s
                .editor
                .db
                .active_tab()
                .and_then(|t| t.result())
                .map(|r| r.columns.len())
                .unwrap_or(0);
            let widths = s.db_col_widths.entry(tab).or_default();
            if widths.is_empty() {
                widths.resize(count, 120.0);
            }
            if let Some(w) = widths.get_mut(col.max(0) as usize) {
                *w = (*w + delta).max(40.0);
            }
            refresh(&weak, &mut s);
        });
    }

    // ── Connection dialog ────────────────────────────────────────────────
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_dialog_opened(move |editing| {
            let mut s = state.borrow_mut();
            let editing = (editing > 0).then_some(editing as u64);
            s.db_dialog = Some(open_dialog(&mut s.editor, editing));
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_dialog_cancelled(move || {
            let mut s = state.borrow_mut();
            s.db_dialog = None;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_dialog_kind_changed(move |label| {
            let mut s = state.borrow_mut();
            if let Some(a) = weak.upgrade() {
                dialog_fields(&a, &mut s);
            }
            if let Some(d) = &mut s.db_dialog
                && let Some((index, descriptor)) = providers()
                    .iter()
                    .position(|p| p.label == label.as_str())
                    .map(|i| (i, &providers()[i]))
            {
                d.kind_index = index;
                let default_port = schema_default(descriptor, "port")
                    .and_then(|p| p.parse::<u16>().ok())
                    .unwrap_or(0);
                d.port = if default_port == 0 {
                    String::new()
                } else {
                    default_port.to_string()
                };
                d.needs_hydration = true;
                d.port_push = true;
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_dialog_ssl_changed(move |label| {
            let mut s = state.borrow_mut();
            if let Some(a) = weak.upgrade() {
                dialog_fields(&a, &mut s);
            }
            if let Some(d) = &mut s.db_dialog {
                d.ssl_index = match label.as_str() {
                    "disabled" => 0,
                    "require" => 2,
                    _ => 1,
                };
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_dialog_url_toggled(move || {
            let mut s = state.borrow_mut();
            if let Some(a) = weak.upgrade() {
                dialog_fields(&a, &mut s);
            }
            if let Some(d) = &mut s.db_dialog {
                d.url_mode = !d.url_mode;
                d.needs_hydration = true;
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_dialog_tested(move || {
            let mut s = state.borrow_mut();
            test_dialog_connection(&weak, &mut s);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_db_dialog_saved(move || {
            let mut s = state.borrow_mut();
            save_dialog(&weak, &mut s);
            refresh(&weak, &mut s);
        });
    }
}

// ── Toolbar ──────────────────────────────────────────────────────────────────

fn toolbar(weak: &slint::Weak<AppWindow>, s: &mut AppState, action: &str) {
    match action {
        "add" => {
            s.db_dialog = Some(open_dialog(&mut s.editor, None));
        }
        "properties" => {
            let id = s.editor.db.active;
            s.db_dialog = Some(open_dialog(&mut s.editor, id));
        }
        "connect" => {
            let id = s.editor.db.active;
            let connected = id.map(|i| s.editor.db.is_connected(i)).unwrap_or(false);
            let cmd = if connected {
                "db-disconnect"
            } else {
                "db-connect"
            };
            run_s(s, cmd, &[]);
        }
        "refresh" => {
            run_s(s, "db-refresh-source", &[]);
        }
        "console" => {
            run_s(s, "db-console", &[]);
        }
        "run" => {
            // The stop button doubles as run/cancel: a running query on
            // the active source cancels, otherwise it runs the console.
            let running = s
                .editor
                .db
                .active
                .map(|id| s.editor.db.tabs.iter().any(|t| t.source_id == id && t.busy))
                .unwrap_or(false);
            if running {
                run_s(s, "db-cancel", &[]);
            } else {
                let has_console = s
                    .editor
                    .db
                    .active
                    .and_then(|id| s.editor.db.consoles.get(&id).copied())
                    .is_some_and(|k| s.editor.buffers.contains(k));
                if !has_console && s.editor.db.active_tab.is_some() {
                    run_s(s, "db-console", &[]);
                } else {
                    run_s(s, "db-execute-current", &[]);
                }
            }
        }
        "collapse" => {
            let id = s.editor.db.active;
            if let Some(id) = id {
                s.editor.db.tree_mut(id).collapse_all();
            }
        }
        "filter" => {
            s.db_tree_filter_active = !s.db_tree_filter_active;
            if !s.db_tree_filter_active {
                s.db_tree_filter.clear();
            }
        }
        _ => {}
    }
    let _ = weak;
}

// ── Explorer tree ────────────────────────────────────────────────────────────

/// The cached kind of one tree node — ids are opaque, the tree knows.
fn tree_node_kind(s: &AppState, key: &str) -> Option<db::model::NodeKind> {
    let id = s.editor.db.active?;
    s.editor
        .db
        .tree(id)
        .nodes
        .values()
        .flat_map(|n| n.children.iter())
        .find(|c| c.id.as_str() == key)
        .map(|c| c.kind.clone())
}

fn is_record_node(kind: &db::model::NodeKind) -> bool {
    matches!(
        kind,
        db::model::NodeKind::Table
            | db::model::NodeKind::View
            | db::model::NodeKind::MaterializedView
            | db::model::NodeKind::Collection
    )
}

fn tree_clicked(weak: &slint::Weak<AppWindow>, s: &mut AppState, key: &str) {
    let _ = weak;
    let kind = tree_node_kind(s, key);
    if let Some(kind) = &kind
        && kind == &db::model::NodeKind::Custom("foreign-key".into())
    {
        run_s(
            s,
            "db-follow-fk",
            &[("path", ArgValue::String(key.to_string()))],
        );
        return;
    }
    let is_expanded = s
        .editor
        .db
        .active
        .and_then(|id| s.editor.db.tree(id).node(key))
        .is_some_and(|n| n.expanded);
    let cmd = if is_expanded {
        "db-collapse"
    } else {
        "db-expand"
    };
    run_s(s, cmd, &[("path", ArgValue::String(key.to_string()))]);
    if kind.is_some_and(|k| is_record_node(&k)) {
        run_s(
            s,
            "db-open-table",
            &[("path", ArgValue::String(key.to_string()))],
        );
    }
}

fn tree_opened(weak: &slint::Weak<AppWindow>, s: &mut AppState, key: &str) {
    let _ = weak;
    let Some(kind) = tree_node_kind(s, key) else {
        return;
    };
    if kind == db::model::NodeKind::Custom("foreign-key".into()) {
        run_s(
            s,
            "db-follow-fk",
            &[("path", ArgValue::String(key.to_string()))],
        );
    } else if is_record_node(&kind) {
        run_s(
            s,
            "db-open-table",
            &[("path", ArgValue::String(key.to_string()))],
        );
    }
}

// ── Grid actions ─────────────────────────────────────────────────────────────

fn grid_action(weak: &slint::Weak<AppWindow>, s: &mut AppState, action: &str) {
    match action {
        "insert" => run_s(s, "db-grid-new-row", &[]),
        "delete" => {
            let row = s
                .editor
                .db
                .active_tab()
                .and_then(|t| t.selected)
                .map(|(r, _)| r as i64);
            match row {
                Some(row) => run_s(s, "db-grid-delete-row", &[("row", ArgValue::Integer(row))]),
                None => s.message = "select a row to delete first".into(),
            }
        }
        "apply" => run_s(s, "db-grid-apply", &[]),
        "revert" => run_s(s, "db-grid-revert", &[]),
        "copy-cell" => run_s(
            s,
            "db-grid-copy",
            &[("scope", ArgValue::String("cell".into()))],
        ),
        "copy-row" => run_s(
            s,
            "db-grid-copy",
            &[("scope", ArgValue::String("row".into()))],
        ),
        "refresh" => run_s(s, "db-grid-refresh", &[]),
        "structure" => run_s(s, "db-toggle-structure", &[]),
        "follow-fk" => run_s(s, "db-follow-fk", &[]),
        "prev" => run_s(s, "db-grid-page", &[("delta", ArgValue::Integer(-1))]),
        "next" => run_s(s, "db-grid-page", &[("delta", ArgValue::Integer(1))]),
        "viewer" => run_s(s, "db-toggle-viewer", &[]),
        other => {
            if let Some(mode) = other.strip_prefix("view:") {
                run_s(
                    s,
                    "db-set-view-mode",
                    &[("mode", ArgValue::String(mode.into()))],
                );
            }
        }
    }
    let _ = weak;
}

// ── Connection dialog ────────────────────────────────────────────────────────

pub(crate) fn open_dialog(ed: &mut kernel::state::Editor, editing: Option<u64>) -> DbDialog {
    let entry = editing.and_then(|id| ed.db.source(id));
    let (kind_index, descriptor) = entry
        .and_then(|s| provider_by_id(s.provider()))
        .unwrap_or((0, &providers()[0]));
    let param = |field: &str| -> String {
        entry
            .and_then(|s| s.config.params.get(field))
            .unwrap_or_default()
            .to_string()
    };
    let default_port = schema_default(descriptor, "port")
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(0);
    let ssl_values = schema_choice_values(descriptor, "ssl-mode");
    let ssl_index = if entry.is_some() && !ssl_values.is_empty() {
        let current = param("ssl-mode");
        ssl_values.iter().position(|v| v == &current).unwrap_or(0)
    } else {
        0
    };
    // The host field doubles as the file path for embedded providers.
    let host_field = if descriptor.category == db::provider::ProviderCategory::Embedded {
        "path"
    } else {
        "host"
    };
    DbDialog {
        editing,
        kind_index,
        name: entry.map(|s| s.name.clone()).unwrap_or_default(),
        host: param(host_field),
        port: {
            let p = param("port");
            let p = if p.is_empty() {
                default_port
            } else {
                p.parse::<u16>().unwrap_or(default_port)
            };
            if p == 0 { String::new() } else { p.to_string() }
        },
        database: param("database"),
        user: {
            let u = param("user");
            if u.is_empty() {
                schema_default(descriptor, "user").unwrap_or_default()
            } else {
                u
            }
        },
        password: String::new(),
        save_password: entry.map(|s| s.save_password).unwrap_or(true),
        ssl_index,
        trust_cert: param("trust-cert") == "true",
        url_mode: !param("url").is_empty(),
        url: param("url"),
        testing: false,
        needs_hydration: true,
        port_push: false,
        test_token: ed.db.test_token,
    }
}

fn dialog_fields(app: &AppWindow, s: &mut AppState) {
    let Some(d) = &mut s.db_dialog else {
        return;
    };
    d.name = app.get_db_dialog_name().to_string();
    d.host = app.get_db_dialog_host().to_string();
    d.port = app.get_db_dialog_port().to_string();
    d.database = app.get_db_dialog_database().to_string();
    d.user = app.get_db_dialog_user().to_string();
    d.password = app.get_db_dialog_password().to_string();
    d.save_password = app.get_db_dialog_save_password();
    d.trust_cert = app.get_db_dialog_trust_cert();
    d.url = app.get_db_dialog_url().to_string();
}

/// The connection form as command arguments — field ids match the
/// provider schema so `params_from_values` maps them directly.
fn dialog_args(d: &DbDialog) -> Vec<(&'static str, ArgValue)> {
    let descriptor = provider(d.kind_index).unwrap_or(&providers()[0]);
    let embedded = descriptor.category == db::provider::ProviderCategory::Embedded;
    let url = if d.url_mode && !d.url.trim().is_empty() {
        Some(d.url.trim().to_string())
    } else {
        None
    };
    let host = if !d.host.trim().is_empty() {
        d.host.trim().to_string()
    } else if !embedded && url.is_none() {
        "localhost".to_string()
    } else {
        String::new()
    };
    let port = d
        .port
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|&p| p > 0)
        .map(|p| p as i64)
        .unwrap_or(0);
    let user = d.user.trim().to_string();
    let database = d.database.trim().to_string();
    let name = if !d.name.trim().is_empty() {
        d.name.trim().to_string()
    } else if embedded {
        std::path::Path::new(&host)
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(descriptor.label.as_str())
            .to_string()
    } else if !database.is_empty() {
        format!(
            "{database}@{}",
            if host.is_empty() { "localhost" } else { &host }
        )
    } else {
        format!(
            "{}@{}",
            descriptor.label,
            if host.is_empty() { "localhost" } else { &host }
        )
    };
    let ssl_values = schema_choice_values(descriptor, "ssl-mode");
    let ssl = ssl_values
        .get(d.ssl_index)
        .cloned()
        .unwrap_or_else(|| "prefer".to_string());
    let mut args = vec![
        ("name", ArgValue::String(name)),
        (
            "provider",
            ArgValue::String(descriptor.id.as_str().to_string()),
        ),
        (
            if embedded { "path" } else { "host" },
            ArgValue::String(host),
        ),
        ("port", ArgValue::Integer(port)),
        ("database", ArgValue::String(database)),
        ("user", ArgValue::String(user)),
        ("save-password", ArgValue::Boolean(d.save_password)),
        ("ssl-mode", ArgValue::String(ssl)),
        ("trust-cert", ArgValue::Boolean(d.trust_cert)),
    ];
    if let Some(url) = url {
        args.push(("url", ArgValue::String(url)));
    }
    if !d.password.is_empty() {
        args.push(("password", ArgValue::String(d.password.clone())));
    }
    args
}

fn test_dialog_connection(weak: &slint::Weak<AppWindow>, s: &mut AppState) {
    dialog_fields(&weak.upgrade().expect("app window"), s);
    let Some(d) = &mut s.db_dialog else {
        return;
    };
    d.testing = true;
    let probe = probe_config(d);
    let password = s.db_dialog.as_ref().and_then(|d| {
        if !d.password.is_empty() {
            Some(d.password.clone())
        } else if let Some(id) = d.editing {
            s.editor.db.password_for(id, || {
                kernel::state::secrets::load_key(&format!("db-source-{id}"))
            })
        } else {
            None
        }
    });
    let token = s.editor.db.take_next_test_token();
    if let Some(d) = &mut s.db_dialog {
        d.test_token = token;
    }
    match s.editor.background.as_ref() {
        Some(bg) => {
            let sender = bg.sender.clone();
            bg.spawn_blocking(move || {
                let result = probe.and_then(|(provider, config)| {
                    probe_connection(&provider, &config, password.as_deref())
                });
                logging::LogErr::log_warn(sender.send(kernel::runtime::BackgroundEvent::Db(
                    kernel::db::DbEvent::TestDone { token, result },
                )));
            });
        }
        None => {
            let result = probe.and_then(|(provider, config)| {
                probe_connection(&provider, &config, password.as_deref())
            });
            s.editor.db.last_test = Some(result);
            if let Some(d) = &mut s.db_dialog {
                d.testing = false;
            }
        }
    }
    let _ = weak;
}

/// The dialog's connection config, mapped through the provider schema
/// exactly like the source commands do.
fn probe_config(d: &DbDialog) -> Result<(String, db::provider::ConnectionConfig), String> {
    let provider = crate::actions::db::providers()
        .get(d.kind_index)
        .map(|p| p.id.as_str().to_string())
        .unwrap_or_else(|| "sqlite".to_string());
    let values: Vec<(&'static str, String)> = dialog_args(d)
        .into_iter()
        .map(|(k, v)| (k, arg_text(v)))
        .collect();
    let params = db::provider::params_from_values(&provider, &values)?;
    Ok((
        provider.clone(),
        db::provider::ConnectionConfig {
            source_id: d.editing.unwrap_or(0),
            provider: db::provider::ProviderId::new(provider),
            params,
        },
    ))
}

fn probe_connection(
    provider: &str,
    config: &db::provider::ConnectionConfig,
    password: Option<&str>,
) -> Result<String, String> {
    let factory = db::provider::sql_registry()
        .get(provider)
        .ok_or_else(|| format!("unknown provider {provider}"))?;
    let mut credentials = db::provider::Credentials::new();
    if let Some(pw) = password.filter(|p| !p.is_empty()) {
        credentials = credentials.with("password", pw);
    }
    Ok(factory.open(config, &credentials)?.label().to_string())
}

fn arg_text(v: ArgValue) -> String {
    match v {
        ArgValue::String(s) | ArgValue::Path(s) | ArgValue::KeySequence(s) => s,
        ArgValue::Integer(i) => i.to_string(),
        ArgValue::Boolean(b) => b.to_string(),
        _ => String::new(),
    }
}

fn save_dialog(weak: &slint::Weak<AppWindow>, s: &mut AppState) {
    dialog_fields(&weak.upgrade().expect("app window"), s);
    let Some(d) = s.db_dialog.take() else {
        return;
    };
    let editing = d.editing;
    let cmd = if editing.is_some() {
        "db-source-update"
    } else {
        "db-source-add"
    };
    let mut args = HashMap::new();
    for (k, v) in dialog_args(&d) {
        args.insert(k.to_string(), v);
    }
    if let Some(id) = editing {
        args.insert("source".to_string(), ArgValue::Integer(id as i64));
    }
    match execute_command(&mut s.editor, cmd, &args) {
        Ok(()) => {
            s.message.clear();
            kernel::state::persist::save_settings(&s.editor);
            // The usual flow is add → explore: connect right away.
            let id =
                editing.unwrap_or_else(|| s.editor.db.sources.last().map(|s| s.id()).unwrap_or(0));
            s.editor.db.active = Some(id);
            s.db_open = true;
            if !s.editor.db.is_connected(id) {
                run(
                    &mut s.editor,
                    "db-connect",
                    &[("source", ArgValue::Integer(id as i64))],
                );
            }
        }
        Err(e) => {
            let token = s.editor.db.take_next_test_token();
            s.editor.db.last_test = Some(Err(e.clone()));
            let mut d = d;
            d.testing = false;
            d.test_token = token;
            s.db_dialog = Some(d);
            s.message = e;
        }
    }
}

// ── Helpers ──────────────────────────────────────────────────────────────────

fn run(ed: &mut kernel::state::Editor, command: &str, args: &[(&str, ArgValue)]) {
    let mut map = HashMap::new();
    for (k, v) in args {
        map.insert(k.to_string(), v.clone());
    }
    if let Err(e) = execute_command(ed, command, &map) {
        ed.show_message(kernel::state::MessageKind::Error, e);
    }
}

fn run_s(s: &mut AppState, command: &str, args: &[(&str, ArgValue)]) {
    run(&mut s.editor, command, args);
}

/// Read back an in-out Field's text from the generated component.
fn query_of(weak: &slint::Weak<AppWindow>, property: &str) -> String {
    let Some(a) = weak.upgrade() else {
        return String::new();
    };
    match property {
        "db-tree-filter" => a.get_db_tree_filter().to_string(),
        "db-filter-text" => a.get_db_filter_text().to_string(),
        _ => String::new(),
    }
}
