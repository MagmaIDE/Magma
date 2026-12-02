//! Database panel projections: explorer tree rows, grid model, tabs, and
//! the status line.  Everything reads the kernel's `DbState`; nothing here
//! mutates it.

use crate::DbTreeRow;
use db::model::{CatalogNode, NodeKind};
use kernel::db::{NodeState, NodeStatus};
use kernel::state::Editor;

/// Flatten the active source's tree, honoring expansion and the object
/// filter.  The root level collapses into the source row so the explorer
/// leads with "PostgreSQL @ host".
pub fn db_tree(ed: &Editor, filter: &str) -> Vec<DbTreeRow> {
    let Some(id) = ed.db.active else {
        return Vec::new();
    };
    let Some(source) = ed.db.source(id) else {
        return Vec::new();
    };
    let tree = ed.db.tree(id);
    let filter_lc = filter.to_ascii_lowercase();
    let provider_label = kernel::db::registry()
        .get(source.provider())
        .map(|f| f.descriptor().label.clone())
        .unwrap_or_else(|| source.provider().to_string());

    let mut rows = Vec::new();
    let root_open = tree.node("/").map(|n| n.expanded).unwrap_or(false);
    rows.push(DbTreeRow {
        key: "/".into(),
        depth: 0,
        kind: "source".into(),
        label: format!("{provider_label} @ {}", source.endpoint_label()).into(),
        detail: "".into(),
        status: status_of(tree, ed, id, "/").into(),
        expanded: root_open,
        has_children: true,
    });
    if !root_open || !ed.db.is_connected(id) {
        return rows;
    }

    let Some(root) = tree.node("/") else {
        return rows;
    };
    for child in &root.children {
        if child.kind != NodeKind::Database {
            continue;
        }
        let db_key = child.id.as_str().to_string();
        push_container(
            tree,
            ed,
            id,
            &db_key,
            1,
            "database",
            &child.label,
            &filter_lc,
            &mut rows,
        );
        if expanded_now(tree, &db_key) {
            walk(tree, ed, id, &db_key, 2, &filter_lc, &mut rows);
        }
    }
    rows
}

fn walk(
    tree: &kernel::db::IntrospectTree,
    ed: &Editor,
    source_id: u64,
    parent_key: &str,
    depth: usize,
    filter: &str,
    rows: &mut Vec<DbTreeRow>,
) {
    let Some(node) = tree.node(parent_key) else {
        return;
    };
    for child in &node.children {
        let (kind, label, detail, has_children) = identify(child);
        let key = child.id.as_str();
        let matches = filter.is_empty()
            || label.to_ascii_lowercase().contains(filter)
            || (has_children && subtree_label_matches(tree, key, filter));
        if !matches {
            continue;
        }
        let expanded = expanded_now(tree, key);
        rows.push(DbTreeRow {
            key: key.to_string().into(),
            depth: depth as i32,
            kind: kind.into(),
            label: label.into(),
            detail: detail.into(),
            status: status_of(tree, ed, source_id, key).into(),
            expanded,
            has_children,
        });
        if has_children && expanded {
            walk(tree, ed, source_id, key, depth + 1, filter, rows);
        }
    }
}

/// (kind, label, detail, expandable) for one cached node — kind strings
/// drive the UI's icons and styling.
fn identify(child: &CatalogNode) -> (String, String, String, bool) {
    match &child.kind {
        NodeKind::Database => ("database".into(), child.label.clone(), String::new(), true),
        NodeKind::Schema => ("schema".into(), child.label.clone(), String::new(), true),
        NodeKind::Group => ("folder".into(), child.label.clone(), String::new(), true),
        NodeKind::Table => ("table".into(), child.label.clone(), String::new(), true),
        NodeKind::View | NodeKind::MaterializedView => {
            ("view".into(), child.label.clone(), String::new(), true)
        }
        NodeKind::Collection => (
            "collection".into(),
            child.label.clone(),
            String::new(),
            true,
        ),
        NodeKind::Keyspace | NodeKind::Namespace => {
            ("schema".into(), child.label.clone(), String::new(), true)
        }
        NodeKind::Bucket | NodeKind::Stream | NodeKind::Graph | NodeKind::Key => (
            "collection".into(),
            child.label.clone(),
            String::new(),
            false,
        ),
        NodeKind::Index => {
            let detail = child
                .metadata
                .get(db::provider::meta::UNIQUE)
                .map(|_| {
                    format!(
                        "unique · {}",
                        child
                            .metadata
                            .get(db::provider::meta::COLUMNS)
                            .unwrap_or("")
                    )
                })
                .unwrap_or_else(|| {
                    child
                        .metadata
                        .get(db::provider::meta::COLUMNS)
                        .unwrap_or("")
                        .to_string()
                });
            ("index".into(), child.label.clone(), detail, false)
        }
        NodeKind::Sequence => ("sequence".into(), child.label.clone(), String::new(), false),
        NodeKind::Function => (
            "function".into(),
            child.label.clone(),
            child
                .metadata
                .get(db::provider::meta::SIGNATURE)
                .unwrap_or("")
                .to_string(),
            false,
        ),
        NodeKind::Custom(tag) if tag.as_ref() == "column" => {
            let pk = child
                .metadata
                .get(db::provider::meta::PRIMARY_KEY)
                .is_some();
            (
                if pk { "pk" } else { "column" }.into(),
                child.label.clone(),
                child
                    .metadata
                    .get(db::provider::meta::TYPE)
                    .unwrap_or("")
                    .to_ascii_lowercase(),
                false,
            )
        }
        NodeKind::Custom(tag) if tag.as_ref() == "foreign-key" => (
            "fk".into(),
            child.label.clone(),
            format!(
                "{} → {}",
                child
                    .metadata
                    .get(db::provider::meta::COLUMNS)
                    .unwrap_or(""),
                child
                    .metadata
                    .get(db::provider::meta::REFERENCE)
                    .unwrap_or("")
                    .rsplit('.')
                    .next()
                    .unwrap_or("")
            ),
            false,
        ),
        NodeKind::Custom(_) => ("custom".into(), child.label.clone(), String::new(), false),
    }
}

#[allow(clippy::too_many_arguments)]
fn push_container(
    tree: &kernel::db::IntrospectTree,
    ed: &Editor,
    source_id: u64,
    key: &str,
    depth: usize,
    kind: &str,
    label: &str,
    filter: &str,
    rows: &mut Vec<DbTreeRow>,
) {
    let matches = filter.is_empty()
        || label.to_ascii_lowercase().contains(filter)
        || subtree_label_matches(tree, key, filter);
    if !matches {
        return;
    }
    rows.push(DbTreeRow {
        key: key.into(),
        depth: depth as i32,
        kind: kind.into(),
        label: label.into(),
        detail: "".into(),
        status: status_of(tree, ed, source_id, key).into(),
        expanded: expanded_now(tree, key),
        has_children: true,
    });
}

fn expanded_now(tree: &kernel::db::IntrospectTree, key: &str) -> bool {
    tree.node(key).map(|n| n.expanded).unwrap_or(false)
}

fn status_of(
    tree: &kernel::db::IntrospectTree,
    ed: &Editor,
    source_id: u64,
    key: &str,
) -> &'static str {
    match tree.node(key).map(|n: &NodeState| &n.status) {
        Some(NodeStatus::Loading) => "loading",
        Some(NodeStatus::Failed(_)) => "error",
        _ => {
            if ed.db.is_loading(source_id, key) {
                "loading"
            } else {
                "loaded"
            }
        }
    }
}

/// Does any cached descendant label match?  Keeps matching containers
/// visible under a filter even when their own label does not.
fn subtree_label_matches(tree: &kernel::db::IntrospectTree, key: &str, filter: &str) -> bool {
    let prefix = format!("{key}/");
    tree.nodes
        .iter()
        .filter(|(k, _)| k.starts_with(&prefix))
        .any(|(_, state)| {
            state
                .children
                .iter()
                .any(|c| c.label.to_ascii_lowercase().contains(filter))
        })
}

// ── Sources + connection header ──────────────────────────────────────────────

pub fn db_sources(ed: &Editor) -> Vec<String> {
    ed.db.sources.iter().map(|s| s.name.clone()).collect()
}

pub fn db_active_source_name(ed: &Editor) -> String {
    ed.db
        .active_source()
        .map(|s| s.name.clone())
        .unwrap_or_default()
}

pub fn db_connected_label(ed: &Editor) -> String {
    let id = match ed.db.active {
        Some(id) => id,
        None => return String::new(),
    };
    match ed.db.sessions.get(&id) {
        Some(session) => session.label().to_string(),
        None => match ed.db.tree(id).node("/").map(|n| &n.status) {
            Some(NodeStatus::Failed(e)) => e.clone(),
            _ => String::new(),
        },
    }
}

pub fn db_busy(ed: &Editor) -> bool {
    !ed.db.loading.is_empty() || ed.db.tabs.iter().any(|t| t.busy)
}

pub fn db_querying(ed: &Editor) -> bool {
    ed.db
        .active
        .map(|id| ed.db.tabs.iter().any(|t| t.source_id == id && t.busy))
        .unwrap_or(false)
}
