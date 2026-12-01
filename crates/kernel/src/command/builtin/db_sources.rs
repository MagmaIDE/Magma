//! Data source commands: registration, selection, connect/disconnect,
//! connection testing.  Slow work runs on the background pool and lands
//! via `DbEvent`; without a pool (tests, headless) it runs inline.

use std::collections::HashMap;
use std::sync::Arc;

use crate::command::args::{ArgSpec, ArgType, ArgValue};
use crate::db::{DbEvent, SourceEntry};
use crate::runtime::BackgroundEvent;
use crate::state::Editor;
use crate::state::secrets;
use db::model::{CatalogNode, NodeId, NodeKind};
use db::provider::{Credentials, SessionHandle};

fn conn_specs(with_name: bool) -> Vec<ArgSpec> {
    let mut specs = Vec::new();
    if with_name {
        specs.push(ArgSpec::new("name", ArgType::String));
    }
    for (n, t) in [
        ("provider", ArgType::String),
        ("host", ArgType::String),
        ("port", ArgType::Integer),
        ("database", ArgType::String),
        ("user", ArgType::String),
        ("password", ArgType::String),
        ("save-password", ArgType::Boolean),
        ("ssl-mode", ArgType::String),
        ("trust-cert", ArgType::Boolean),
        ("url", ArgType::String),
        ("path", ArgType::String),
    ] {
        specs.push(ArgSpec::optional(
            n,
            t.clone(),
            if matches!(t, ArgType::Integer) {
                ArgValue::Integer(0)
            } else if matches!(t, ArgType::Boolean) {
                ArgValue::Boolean(false)
            } else {
                ArgValue::String(String::new())
            },
        ));
    }
    specs
}

pub(super) fn register(editor: &mut Editor) {
    let cmds = &mut editor.commands;

    cmds.register_fn(
        "db-source-add",
        "Register a data source (name, kind, host/port/database/user, …)",
        conn_specs(true),
        |editor, args| {
            let source = source_entry_from_args(editor, args, None, true)?;
            let password = string_arg(args, "password").map(|s| s.to_string());
            let id = editor.db.add_source(source.clone());
            editor.db.active = Some(id);
            store_password(editor, id, password, source.save_password);
            editor.show_message(
                crate::state::MessageKind::Info,
                format!("data source {} added", source.name),
            );
            editor.frame_dirty = true;
            Ok(())
        },
    );

    let mut update_specs = vec![ArgSpec::optional(
        "source",
        ArgType::Integer,
        ArgValue::Integer(0),
    )];
    update_specs.extend(conn_specs(true));
    cmds.register_fn(
        "db-source-update",
        "Update a data source's connection settings",
        update_specs,
        |editor, args| {
            let id = source_id(editor, args)?;
            let updated = source_entry_from_args(editor, args, Some(id), true)?;
            // Changing the connection facts invalidates the live session.
            editor.db.sessions.remove(&id);
            editor.db.trees.remove(&id);
            editor.db.catalogs.remove(&id);
            let password = string_arg(args, "password").map(|s| s.to_string());
            store_password(editor, id, password, updated.save_password);
            let name = updated.name.clone();
            if let Some(src) = editor.db.source_mut(id) {
                *src = updated;
            }
            editor.show_message(
                crate::state::MessageKind::Info,
                format!("data source {name} updated"),
            );
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-source-remove",
        "Remove a data source and drop its connection",
        vec![ArgSpec::optional(
            "source",
            ArgType::Integer,
            ArgValue::Integer(0),
        )],
        |editor, args| {
            let id = source_id(editor, args)?;
            secrets::delete_key(&source_account(id));
            editor.db.remove_source(id);
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-select",
        "Point the Database tool at a data source",
        vec![ArgSpec::optional(
            "source",
            ArgType::Integer,
            ArgValue::Integer(0),
        )],
        |editor, args| {
            let id = source_id(editor, args)?;
            editor.db.active = Some(id);
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-connect",
        "Connect to a data source and load its catalog tree",
        vec![ArgSpec::optional(
            "source",
            ArgType::Integer,
            ArgValue::Integer(0),
        )],
        |editor, args| {
            let id = source_id(editor, args)?;
            let source = editor
                .db
                .source(id)
                .cloned()
                .ok_or_else(|| "no such data source".to_string())?;
            let password = editor
                .db
                .password_for(id, || secrets::load_key(&source_account(id)));
            editor.db.tree_mut(id).mark_loading("/");
            editor.db.loading.insert((id, "/".to_string()));
            connect_dispatch(editor, source, password);
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-disconnect",
        "Close a data source's connection and drop its tree",
        vec![ArgSpec::optional(
            "source",
            ArgType::Integer,
            ArgValue::Integer(0),
        )],
        |editor, args| {
            let id = source_id(editor, args)?;
            editor.db.sessions.remove(&id);
            editor.db.trees.remove(&id);
            editor.db.catalogs.remove(&id);
            editor.db.loading.retain(|(s, _)| *s != id);
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "db-test-connection",
        "Probe a connection without registering it; the result lands via DbEvent",
        conn_specs(false),
        |editor, args| {
            let probe = source_entry_from_args(editor, args, None, false)?;
            let password = string_arg(args, "password")
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
            let token = editor.db.take_next_test_token();
            match editor.background.as_ref() {
                Some(bg) => {
                    let sender = bg.sender.clone();
                    bg.spawn_blocking(move || {
                        let result =
                            probe_connection(&probe, password.as_deref().unwrap_or_default());
                        logging::LogErr::log_warn(
                            sender.send(BackgroundEvent::Db(DbEvent::TestDone { token, result })),
                        );
                    });
                }
                None => {
                    editor.db.last_test = Some(probe_connection(
                        &probe,
                        password.as_deref().unwrap_or_default(),
                    ));
                }
            }
            Ok(())
        },
    );
}

/// Dispatch a connect on the background pool, fetching the root tree level
/// in the same task so the explorer has something to show on landing.
pub(super) fn connect_dispatch(editor: &mut Editor, entry: SourceEntry, password: Option<String>) {
    let provider = entry.provider().to_string();
    let source_id = entry.id();
    let config = entry.config.clone();
    let mut credentials = Credentials::new();
    if let Some(pw) = password.filter(|p| !p.is_empty()) {
        credentials = credentials.with("password", pw);
    }
    match editor.background.as_ref() {
        Some(bg) => {
            let sender = bg.sender.clone();
            bg.spawn_blocking(move || {
                let opened = crate::db::registry()
                    .get(&provider)
                    .ok_or_else(|| format!("unknown provider {provider}"))
                    .and_then(|factory| factory.open(&config, &credentials));
                match opened {
                    Ok(session) => {
                        let session = std::sync::Arc::new(session);
                        let steps = introspect_cascade(&session, None);
                        logging::LogErr::log_warn(sender.send(BackgroundEvent::Db(
                            DbEvent::Connected {
                                source_id,
                                session: Some(Arc::clone(&session)),
                                error: None,
                            },
                        )));
                        for (path, children) in steps {
                            logging::LogErr::log_warn(sender.send(BackgroundEvent::Db(
                                DbEvent::Introspected {
                                    source_id,
                                    path,
                                    children,
                                },
                            )));
                        }
                    }
                    Err(e) => {
                        logging::LogErr::log_warn(sender.send(BackgroundEvent::Db(
                            DbEvent::Connected {
                                source_id,
                                session: None,
                                error: Some(e),
                            },
                        )));
                    }
                }
            });
        }
        None => {
            // No background pool: connect inline so tests can drive it.
            editor.db.loading.remove(&(source_id, "/".to_string()));
            let opened = crate::db::registry()
                .get(&provider)
                .ok_or_else(|| format!("unknown provider {provider}"))
                .and_then(|factory| factory.open(&config, &credentials));
            match opened {
                Ok(session) => {
                    let session = Arc::new(session);
                    let steps = introspect_cascade(&session, None);
                    editor.db.sessions.insert(source_id, Arc::clone(&session));
                    editor.db.last_error = None;
                    for (path, children) in steps {
                        editor.db.apply_introspected(source_id, &path, children);
                    }
                    crate::db::dispatch_catalog(editor, source_id);
                }
                Err(e) => {
                    editor
                        .db
                        .tree_mut(source_id)
                        .apply_children("/", Vec::new(), Some(e.clone()));
                    editor.db.last_error = Some(e);
                }
            }
            editor.frame_dirty = true;
        }
    }
}

/// Re-run an introspection against the live session (background when a
/// pool exists).  Shared by expand, refresh-node, and refresh-source.
pub(super) fn introspect_dispatch(
    editor: &mut Editor,
    source_id: u64,
    path: &str,
) -> Result<(), String> {
    let session = editor
        .db
        .sessions
        .get(&source_id)
        .cloned()
        .ok_or_else(|| "source is not connected".to_string())?;
    editor.db.loading.insert((source_id, path.to_string()));
    let kind = node_kind(&editor.db.tree(source_id), path);
    let path = path.to_string();
    match editor.background.as_ref() {
        Some(bg) => {
            let sender = bg.sender.clone();
            bg.spawn_blocking(move || {
                let start = step_from(&path, kind);
                for (step_path, children) in introspect_cascade(&session, start) {
                    logging::LogErr::log_warn(sender.send(BackgroundEvent::Db(
                        DbEvent::Introspected {
                            source_id,
                            path: step_path,
                            children,
                        },
                    )));
                }
            });
        }
        None => {
            let start = step_from(&path, kind);
            editor.db.loading.remove(&(source_id, path));
            for (step_path, children) in introspect_cascade(&session, start) {
                editor
                    .db
                    .apply_introspected(source_id, &step_path, children);
            }
            editor.frame_dirty = true;
        }
    }
    Ok(())
}

/// One cascade step: the node to introspect, as far as its kind is known.
/// The root is `None`.
type Step = Option<(NodeId, NodeKind)>;

fn step_from(path: &str, kind: Option<NodeKind>) -> Step {
    let kind = kind?;
    else_option(kind, path)
}

fn else_option(kind: NodeKind, path: &str) -> Step {
    if path == "/" {
        return None;
    }
    Some((NodeId::new(path.to_string()), kind))
}

/// The cached kind of one node id, from its parent's children.
fn node_kind(tree: &crate::db::IntrospectTree, path: &str) -> Option<NodeKind> {
    if path == "/" {
        return None;
    }
    tree.nodes
        .values()
        .flat_map(|n| n.children.iter())
        .find(|c| c.id.as_str() == path)
        .map(|c| c.kind.clone())
}

/// Walk the natural hierarchy downward from `start`: database, then the
/// familiar schema, then its record-group folder — sending each level as
/// it lands so the explorer paints progressively.
fn introspect_cascade(
    session: &SessionHandle,
    start: Step,
) -> Vec<(String, Result<Vec<CatalogNode>, String>)> {
    let Some(catalog) = session.capabilities().catalog.as_ref() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut current = start;
    loop {
        let key = current
            .as_ref()
            .map(|(id, _)| id.as_str().to_string())
            .unwrap_or_else(|| "/".to_string());
        let res = catalog.children(current.as_ref().map(|(id, _)| id));
        let next = match (&current, &res) {
            (None, Ok(children)) => children
                .iter()
                .find(|c| c.kind == NodeKind::Database)
                .map(|c| (c.id.clone(), c.kind.clone())),
            (Some((_, kind)), Ok(children)) if *kind == NodeKind::Database => {
                let preferred = |label: &str| matches!(label, "public" | "main" | "dbo");
                children
                    .iter()
                    .filter(|c| c.kind == NodeKind::Schema)
                    .find(|c| preferred(&c.label))
                    .or_else(|| (children.len() == 1).then(|| &children[0]))
                    .map(|c| (c.id.clone(), c.kind.clone()))
            }
            (Some((_, kind)), Ok(children)) if *kind == NodeKind::Schema => children
                .iter()
                .find(|c| c.kind == NodeKind::Group && c.label == "Tables")
                .map(|c| (c.id.clone(), c.kind.clone())),
            _ => None,
        };
        out.push((key, res));
        match next {
            Some(step) => current = Some(step),
            None => break,
        }
    }
    out
}

pub(super) fn source_id(
    editor: &mut Editor,
    args: &HashMap<String, ArgValue>,
) -> Result<u64, String> {
    // Optional args arrive with their injected default (0); real source
    // ids start at 1, so 0 means "not provided" — fall back to active.
    if let Some(v) = args.get("source").and_then(|a| a.as_integer())
        && v > 0
    {
        return Ok(v as u64);
    }
    editor
        .db
        .active
        .ok_or_else(|| "no active data source".to_string())
}

fn string_arg<'a>(args: &'a HashMap<String, ArgValue>, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|a| a.as_string())
}

fn bool_arg(args: &HashMap<String, ArgValue>, key: &str) -> bool {
    args.get(key).and_then(|a| a.as_bool()).unwrap_or(false)
}

/// Build a configured source from the connection form's arguments.  `id`
/// is the existing source when updating, `None` when probing/creating.
/// Field values map through the provider's declared schema — the kernel
/// holds no per-provider defaults of its own.
fn source_entry_from_args(
    editor: &mut Editor,
    args: &HashMap<String, ArgValue>,
    id: Option<u64>,
    require_name: bool,
) -> Result<SourceEntry, String> {
    let name = string_arg(args, "name").map(|s| s.trim().to_string());
    let name = match (id, name) {
        (Some(_), Some(n)) if !n.is_empty() => n,
        (Some(id), _) => editor
            .db
            .source(id)
            .map(|s| s.name.clone())
            .unwrap_or_default(),
        (None, Some(n)) if !n.is_empty() => n,
        (None, _) if !require_name => "probe".to_string(),
        (None, _) => return Err("a data source name is required".to_string()),
    };
    let provider = string_arg(args, "provider")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            id.and_then(|id| editor.db.source(id))
                .map(|s| s.provider().to_string())
        })
        .unwrap_or_else(|| "sqlite".to_string());
    let mut values: Vec<(&str, String)> = Vec::with_capacity(8);
    for field in [
        "host",
        "path",
        "database",
        "user",
        "ssl-mode",
        "trust-cert",
        "url",
    ] {
        if let Some(v) = string_arg(args, field)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            values.push((field, v.to_string()));
        }
    }
    let port = args
        .get("port")
        .and_then(|a| a.as_integer())
        .filter(|&p| p > 0)
        .map(|p| p.to_string());
    if let Some(port) = port {
        values.push(("port", port));
    }
    let params = db::provider::params_from_values(&provider, &values)?;
    Ok(SourceEntry {
        config: db::provider::ConnectionConfig {
            source_id: id.unwrap_or(0),
            provider: db::provider::ProviderId::new(provider),
            params,
        },
        name,
        save_password: bool_arg(args, "save-password"),
    })
}

/// Open a session for the entry without registering it — the connect
/// form's Test button.  Returns the server label on success.
fn probe_connection(entry: &SourceEntry, password: &str) -> Result<String, String> {
    let factory = crate::db::registry()
        .get(entry.provider())
        .ok_or_else(|| format!("unknown provider {}", entry.provider()))?;
    let mut credentials = Credentials::new();
    if !password.is_empty() {
        credentials = credentials.with("password", password);
    }
    Ok(factory
        .open(&entry.config, &credentials)?
        .label()
        .to_string())
}

/// Saved passwords go to the secrets file; unsaved ones stay session-only
/// so re-connecting within the session still works.  Neither touches
/// persisted configuration.  A typed password is always kept for the
/// session as well, because secret storage can be off.  An empty
/// field on an existing source means "unchanged": the properties dialog
/// never pre-fills the password.
fn store_password(editor: &mut Editor, id: u64, password: Option<String>, save: bool) {
    if let Some(pw) = password.filter(|p| !p.is_empty()) {
        if save {
            secrets::save_key(&source_account(id), &pw);
        }
        editor.db.session_passwords.insert(id, pw);
    }
    if !save {
        secrets::delete_key(&source_account(id));
    }
}

pub(super) fn source_account(id: u64) -> String {
    format!("db-source-{id}")
}
