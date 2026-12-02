//! Dedicated Find Usages state and file-grouped `PanelContent::Tree` projection.

use std::collections::HashMap;
use std::path::Path;

use crate::state::tool_windows::TreeNode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageItem {
    pub path: String,
    /// 1-based line number.
    pub line: usize,
    /// 1-based column number.
    pub column: usize,
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageGroup {
    pub path: String,
    pub items: Vec<UsageItem>,
}

#[derive(Debug, Default, Clone)]
pub struct UsagesState {
    pub symbol: String,
    pub groups: Vec<UsageGroup>,
    pub total: usize,
    pub epoch: u64,
}

impl UsagesState {
    pub fn set_results(&mut self, symbol: impl Into<String>, items: Vec<UsageItem>) {
        self.symbol = symbol.into();
        self.total = items.len();
        let mut by_path: HashMap<String, usize> = HashMap::new();
        let mut groups: Vec<UsageGroup> = Vec::new();
        for item in items {
            if let Some(&idx) = by_path.get(&item.path) {
                groups[idx].items.push(item);
            } else {
                let idx = groups.len();
                by_path.insert(item.path.clone(), idx);
                groups.push(UsageGroup {
                    path: item.path.clone(),
                    items: vec![item],
                });
            }
        }
        self.groups = groups;
        self.epoch += 1;
    }

    pub fn clear(&mut self) {
        self.symbol.clear();
        self.groups.clear();
        self.total = 0;
        self.epoch += 1;
    }

    pub fn to_tree_nodes(&self, project_root: Option<&str>) -> Vec<TreeNode> {
        self.groups
            .iter()
            .map(|group| {
                let display_path = project_root
                    .and_then(|root| Path::new(&group.path).strip_prefix(root).ok())
                    .and_then(|p| p.to_str())
                    .unwrap_or(&group.path)
                    .to_string();
                let children = group
                    .items
                    .iter()
                    .map(|item| TreeNode {
                        label: if item.snippet.is_empty() {
                            format!("{}:{}", item.line, item.column)
                        } else {
                            item.snippet.clone()
                        },
                        detail: format!("{}:{}", item.line, item.column),
                        path: Some(item.path.clone()),
                        line: Some(item.line),
                        children: Vec::new(),
                    })
                    .collect();
                TreeNode {
                    label: display_path,
                    detail: format!("{} usage(s)", group.items.len()),
                    path: Some(group.path.clone()),
                    line: group.items.first().map(|i| i.line),
                    children,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_usages_by_file_and_projects_tree_nodes() {
        let mut state = UsagesState::default();
        state.set_results(
            "render_frame",
            vec![
                UsageItem {
                    path: "/proj/src/a.rs".into(),
                    line: 10,
                    column: 5,
                    snippet: "render_frame(ed);".into(),
                },
                UsageItem {
                    path: "/proj/src/b.rs".into(),
                    line: 22,
                    column: 9,
                    snippet: "pub fn render_frame()".into(),
                },
                UsageItem {
                    path: "/proj/src/a.rs".into(),
                    line: 40,
                    column: 12,
                    snippet: "render_frame(other);".into(),
                },
            ],
        );

        assert_eq!(state.total, 3);
        assert_eq!(state.groups.len(), 2);
        let nodes = state.to_tree_nodes(Some("/proj"));
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].label, "src/a.rs");
        assert_eq!(nodes[0].children.len(), 2);
        assert_eq!(nodes[0].children[0].label, "render_frame(ed);");
        assert_eq!(nodes[0].children[0].line, Some(10));
        assert_eq!(nodes[1].label, "src/b.rs");
    }
}
