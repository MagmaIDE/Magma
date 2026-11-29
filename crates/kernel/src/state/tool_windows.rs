//! Plugin-contributed declarative tool windows and sidebar panels.
//!
//! Plugins register panels by `id`, `title`, `side` (`left`/`right`/`bottom`),
//! and optional `icon`, then push structured items (`label`, `detail`, optional
//! `path`/`line` jump target or `command`).  Journaled via `ContributionJournal`
//! so `plugin/unload` removes plugin-owned tool windows cleanly.

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolWindowSide {
    Left,
    Right,
    Bottom,
}

impl ToolWindowSide {
    pub fn parse(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "left" => Self::Left,
            "right" => Self::Right,
            _ => Self::Bottom,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Bottom => "bottom",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolWindowItem {
    pub label: String,
    pub detail: String,
    pub path: Option<String>,
    pub line: Option<usize>,
    pub command: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolWindowSpec {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub side: ToolWindowSide,
    pub items: Vec<ToolWindowItem>,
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
        let existing_items = self
            .panels
            .get(&id)
            .map(|p| p.items.clone())
            .unwrap_or_default();
        self.panels.insert(
            id.clone(),
            ToolWindowSpec {
                id,
                title,
                icon,
                side,
                items: existing_items,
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
            panel.items = items;
            true
        } else {
            false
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
