//! Plugin-contributed declarative tool windows and sidebar panels.
//!
//! Plugins register panels by `id`, `title`, `side` (`left`/`right`/`bottom`),
//! and optional `icon`, then push structured items (`label`, `detail`, optional
//! `path`/`line` jump target or `command`).  Journaled via `ContributionJournal`
//! so `plugin/unload` removes plugin-owned tool windows cleanly.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToolWindowSide {
    Left,
    Right,
    Bottom,
    Floating,
}

impl ToolWindowSide {
    pub fn parse(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "left" => Self::Left,
            "right" => Self::Right,
            "floating" => Self::Floating,
            _ => Self::Bottom,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Bottom => "bottom",
            Self::Floating => "floating",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolWindowAction {
    pub id: String,
    pub label: String,
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeNode {
    pub label: String,
    pub detail: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub line: Option<usize>,
    #[serde(default)]
    pub children: Vec<TreeNode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableRow {
    pub cells: Vec<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub line: Option<usize>,
}

/// Unified declarative content model shared by built-in and plugin tool windows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "kebab-case")]
pub enum PanelContent {
    List(Vec<ToolWindowItem>),
    Tree(Vec<TreeNode>),
    Table {
        columns: Vec<String>,
        rows: Vec<TableRow>,
    },
    Stream(Vec<String>),
}

impl Default for PanelContent {
    fn default() -> Self {
        Self::List(Vec::new())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolWindowItem {
    pub label: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub line: Option<usize>,
    #[serde(default)]
    pub command: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolWindowSpec {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub side: ToolWindowSide,
    pub items: Vec<ToolWindowItem>,
    pub content: PanelContent,
    pub actions: Vec<ToolWindowAction>,
    pub owner: Option<String>,
    pub visible: bool,
}

#[derive(Debug, Default)]
pub struct ToolWindowRegistry {
    panels: HashMap<String, ToolWindowSpec>,
    order: Vec<String>,
}

impl ToolWindowRegistry {
    pub fn register(
        &mut self,
        id: String,
        title: String,
        side: ToolWindowSide,
        icon: String,
        owner: Option<String>,
    ) {
        if !self.panels.contains_key(&id) {
            self.order.push(id.clone());
        }
        let (existing_items, existing_content, existing_actions) = self
            .panels
            .get(&id)
            .map(|p| (p.items.clone(), p.content.clone(), p.actions.clone()))
            .unwrap_or_default();
        self.panels.insert(
            id.clone(),
            ToolWindowSpec {
                id,
                title,
                icon,
                side,
                items: existing_items,
                content: existing_content,
                actions: existing_actions,
                owner,
                visible: false,
            },
        );
    }

    pub fn unregister(&mut self, id: &str) -> bool {
        if self.panels.remove(id).is_some() {
            self.order.retain(|k| k != id);
            true
        } else {
            false
        }
    }

    pub fn unregister_by_owner(&mut self, owner: &str) -> usize {
        let owned: Vec<String> = self
            .panels
            .values()
            .filter(|p| p.owner.as_deref() == Some(owner))
            .map(|p| p.id.clone())
            .collect();
        let count = owned.len();
        for id in owned {
            self.unregister(&id);
        }
        count
    }

    pub fn set_items(&mut self, id: &str, items: Vec<ToolWindowItem>) -> bool {
        if let Some(panel) = self.panels.get_mut(id) {
            panel.content = PanelContent::List(items.clone());
            panel.items = items;
            true
        } else {
            false
        }
    }

    pub fn set_content(&mut self, id: &str, content: PanelContent) -> bool {
        if let Some(panel) = self.panels.get_mut(id) {
            if let PanelContent::List(ref items) = content {
                panel.items = items.clone();
            }
            panel.content = content;
            true
        } else {
            false
        }
    }

    pub fn set_actions(&mut self, id: &str, actions: Vec<ToolWindowAction>) -> bool {
        if let Some(panel) = self.panels.get_mut(id) {
            panel.actions = actions;
            true
        } else {
            false
        }
    }

    pub fn set_dock(&mut self, id: &str, side: ToolWindowSide) -> bool {
        if let Some(panel) = self.panels.get_mut(id) {
            panel.side = side;
            true
        } else {
            false
        }
    }

    pub fn set_visible(&mut self, id: &str, visible: bool) -> bool {
        if let Some(panel) = self.panels.get_mut(id) {
            panel.visible = visible;
            true
        } else {
            false
        }
    }

    /// True if `owner` (None = Core) is allowed to mutate or replace panel `id`.
    pub fn can_mutate(&self, id: &str, owner: Option<&str>) -> bool {
        match (owner, self.panels.get(id)) {
            (None, _) => true,
            (Some(_), None) => true,
            (Some(caller), Some(existing)) => existing.owner.as_deref() == Some(caller),
        }
    }

    pub fn get(&self, id: &str) -> Option<&ToolWindowSpec> {
        self.panels.get(id)
    }

    pub fn list(&self) -> Vec<&ToolWindowSpec> {
        self.order
            .iter()
            .filter_map(|id| self.panels.get(id))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_items_and_unregister_by_owner() {
        let mut reg = ToolWindowRegistry::default();
        reg.register(
            "todo".into(),
            "TODOs".into(),
            ToolWindowSide::Bottom,
            "list".into(),
            Some("todo-plugin".into()),
        );
        reg.register(
            "metrics".into(),
            "Metrics".into(),
            ToolWindowSide::Right,
            "chart".into(),
            None,
        );
        assert!(reg.set_items(
            "todo",
            vec![ToolWindowItem {
                label: "Fix parser".into(),
                detail: "src/lib.rs:42".into(),
                path: Some("src/lib.rs".into()),
                line: Some(42),
                command: None,
            }]
        ));
        assert_eq!(reg.list().len(), 2);
        assert_eq!(reg.unregister_by_owner("todo-plugin"), 1);
        assert!(reg.get("todo").is_none());
        assert!(reg.get("metrics").is_some());
    }
}
