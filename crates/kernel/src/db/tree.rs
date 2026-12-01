//! The per-source catalog cache: lazily-expanded provider nodes.

use std::collections::HashMap;

use db::model::CatalogNode;

/// Load state of one tree node's children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeStatus {
    /// Never expanded — the UI shows the disclosure arrow dimmed.
    NotLoaded,
    Loading,
    Loaded,
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct NodeState {
    pub status: NodeStatus,
    pub children: Vec<CatalogNode>,
    /// UI expansion, tracked here so refreshes survive the projection.
    pub expanded: bool,
}

/// Per-source cache of the provider catalog, keyed by node id.  The root
/// node always exists.
#[derive(Debug, Default)]
pub struct IntrospectTree {
    pub nodes: HashMap<String, NodeState>,
}

impl IntrospectTree {
    /// Empty cache.  The root materializes on first expand/refresh — an
    /// absent node reads as collapsed and unloaded everywhere.
    pub fn new() -> Self {
        IntrospectTree {
            nodes: HashMap::new(),
        }
    }

    pub fn node(&self, key: &str) -> Option<&NodeState> {
        self.nodes.get(key)
    }

    /// Mark a node loading; creating it if unseen (a refresh can target a
    /// failed node the cache dropped).
    pub fn mark_loading(&mut self, key: &str) {
        self.nodes
            .entry(key.to_string())
            .or_insert_with(|| NodeState {
                status: NodeStatus::NotLoaded,
                children: Vec::new(),
                expanded: true,
            })
            .status = NodeStatus::Loading;
        if let Some(node) = self.nodes.get_mut(key) {
            node.expanded = true;
        }
    }

    /// Store fetched children and drop every descendant cache — a refresh
    /// of a mid-tree node must not serve stale grandchildren.  `error`
    /// marks the node failed while keeping it addressable for a retry.
    pub fn apply_children(&mut self, key: &str, children: Vec<CatalogNode>, error: Option<String>) {
        let status = match error {
            Some(e) => NodeStatus::Failed(e),
            None => NodeStatus::Loaded,
        };
        let entry = self
            .nodes
            .entry(key.to_string())
            .or_insert_with(|| NodeState {
                status: NodeStatus::NotLoaded,
                children: Vec::new(),
                expanded: true,
            });
        entry.status = status;
        entry.children = children;
        entry.expanded = true;
        let prefix = format!("{key}/");
        self.nodes
            .retain(|k, _| !k.starts_with(&prefix) || k == key);
    }

    /// Expand a node whose children are already cached.
    pub fn mark_expanded(&mut self, key: &str) {
        if let Some(node) = self.nodes.get_mut(key) {
            node.expanded = true;
        }
    }

    /// Collapse a node (does not drop cached children).
    pub fn collapse(&mut self, key: &str) {
        if let Some(node) = self.nodes.get_mut(key) {
            node.expanded = false;
        }
    }

    /// Forget the whole cache (disconnect / full synchronize).
    pub fn clear(&mut self) {
        self.nodes.clear();
    }

    /// Collapse every node at once.
    pub fn collapse_all(&mut self) {
        for node in self.nodes.values_mut() {
            node.expanded = false;
        }
    }
}
