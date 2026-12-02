//! Document Outline projection: flat LSP/index symbols → collapsible,
//! filterable, sortable tree rows with active-cursor tracking.

use std::collections::HashSet;

use kernel::semantic::lsp::DocumentSymbolItem;
use kernel::state::Editor;

use crate::OutlineRow;

#[derive(Debug, Clone)]
struct OutlineNode {
    id: String,
    name: String,
    kind: String,
    detail: String,
    line: usize,
    col: usize,
    children: Vec<OutlineNode>,
}

/// Build a nested symbol tree from the flattened `(depth, …)` list produced by
/// `textDocument/documentSymbol` or the fallback `ProjectIndex`.
fn build_tree(items: &[DocumentSymbolItem]) -> Vec<OutlineNode> {
    let mut roots: Vec<OutlineNode> = Vec::new();
    let mut stack: Vec<(usize, OutlineNode)> = Vec::new();

    for (idx, item) in items.iter().enumerate() {
        while let Some((top_depth, _)) = stack.last() {
            if *top_depth >= item.depth {
                let (_, finished) = stack.pop().unwrap();
                attach(&mut stack, &mut roots, finished);
            } else {
                break;
            }
        }
        let parent_prefix = stack.last().map(|(_, n)| n.id.as_str()).unwrap_or("");
        let id = if parent_prefix.is_empty() {
            format!("{}:{idx}", item.name)
        } else {
            format!("{parent_prefix}/{}:{idx}", item.name)
        };
        stack.push((
            item.depth,
            OutlineNode {
                id,
                name: item.name.clone(),
                kind: item.kind.clone(),
                detail: item.detail.clone(),
                line: item.line,
                col: item.column,
                children: Vec::new(),
            },
        ));
    }

    while let Some((_, finished)) = stack.pop() {
        attach(&mut stack, &mut roots, finished);
    }
    roots
}

fn attach(stack: &mut [(usize, OutlineNode)], roots: &mut Vec<OutlineNode>, node: OutlineNode) {
    if let Some((_, parent)) = stack.last_mut() {
        parent.children.push(node);
    } else {
        roots.push(node);
    }
}

fn sort_nodes_alpha(nodes: &mut [OutlineNode]) {
    nodes.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.line.cmp(&b.line))
    });
    for n in nodes.iter_mut() {
        sort_nodes_alpha(&mut n.children);
    }
}

fn filter_nodes(nodes: &[OutlineNode], needle: &str) -> Vec<OutlineNode> {
    let mut out = Vec::new();
    for node in nodes {
        let self_match = node.name.to_lowercase().contains(needle)
            || node.kind.to_lowercase().contains(needle)
            || node.detail.to_lowercase().contains(needle);
        let children = filter_nodes(&node.children, needle);
        if self_match || !children.is_empty() {
            let mut kept = node.clone();
            if !self_match {
                kept.children = children;
            }
            out.push(kept);
        }
    }
    out
}

/// Find the id of the deepest symbol whose start line is `<= cursor_line`
/// (latest start line wins; ties go to deeper nesting).
fn find_active_id(nodes: &[OutlineNode], cursor_line: usize) -> Option<String> {
    let mut best: Option<(usize, usize, String)> = None;
    fn walk(
        nodes: &[OutlineNode],
        depth: usize,
        cursor_line: usize,
        best: &mut Option<(usize, usize, String)>,
    ) {
        for n in nodes {
            if n.line <= cursor_line {
                let replace = match best {
                    None => true,
                    Some((best_line, best_depth, _)) => {
                        n.line > *best_line || (n.line == *best_line && depth >= *best_depth)
                    }
                };
                if replace {
                    *best = Some((n.line, depth, n.id.clone()));
                }
            }
            walk(&n.children, depth + 1, cursor_line, best);
        }
    }
    walk(nodes, 0, cursor_line, &mut best);
    best.map(|(_, _, id)| id)
}

pub fn collect_container_ids(items: &[DocumentSymbolItem]) -> HashSet<String> {
    let tree = build_tree(items);
    let mut out = HashSet::new();
    fn walk(nodes: &[OutlineNode], out: &mut HashSet<String>) {
        for n in nodes {
            if !n.children.is_empty() {
                out.insert(n.id.clone());
                walk(&n.children, out);
            }
        }
    }
    walk(&tree, &mut out);
    out
}

pub fn outline_rows(
    items: &[DocumentSymbolItem],
    collapsed: &HashSet<String>,
    filter: &str,
    sort_alpha: bool,
    cursor_line: usize,
) -> Vec<OutlineRow> {
    let mut tree = build_tree(items);
    let active_id = find_active_id(&tree, cursor_line);

    let needle = filter.trim().to_lowercase();
    let filtering = !needle.is_empty();
    if filtering {
        tree = filter_nodes(&tree, &needle);
    }
    if sort_alpha {
        sort_nodes_alpha(&mut tree);
    }

    let mut out = Vec::new();
    fn flatten(
        nodes: &[OutlineNode],
        depth: usize,
        collapsed: &HashSet<String>,
        filtering: bool,
        active_id: Option<&str>,
        out: &mut Vec<OutlineRow>,
    ) {
        for n in nodes {
            let has_children = !n.children.is_empty();
            let expanded = has_children && (filtering || !collapsed.contains(&n.id));
            out.push(OutlineRow {
                id: n.id.clone().into(),
                name: n.name.clone().into(),
                kind: n.kind.clone().into(),
                detail: n.detail.clone().into(),
                line: n.line as i32,
                col: n.col as i32,
                depth: depth as i32,
                has_children,
                expanded,
                active: active_id == Some(n.id.as_str()),
            });
            if expanded {
                flatten(&n.children, depth + 1, collapsed, filtering, active_id, out);
            }
        }
    }
    flatten(
        &tree,
        0,
        collapsed,
        filtering,
        active_id.as_deref(),
        &mut out,
    );
    out
}

/// Active buffer's display filename and current 0-based cursor line.
pub fn active_buffer_info(ed: &Editor, buf_key: usize) -> (String, usize) {
    let name = ed
        .buffers
        .get(buf_key)
        .map(|arc| {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            buf.name.clone()
        })
        .unwrap_or_default();
    let line = ed
        .view_of_buffer(buf_key)
        .map(|v| {
            let buf = v.buffer.lock().unwrap_or_else(|e| e.into_inner());
            buf.line_col_bytes(v.cursor_offset()).0
        })
        .unwrap_or(0);
    (name, line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sym(name: &str, kind: &str, line: usize, depth: usize) -> DocumentSymbolItem {
        DocumentSymbolItem {
            name: name.into(),
            kind: kind.into(),
            detail: String::new(),
            line,
            column: 0,
            end_line: None,
            depth,
        }
    }

    #[test]
    fn builds_hierarchy_and_respects_collapsed_containers() {
        let items = vec![
            sym("Editor", "struct", 10, 0),
            sym("open", "method", 20, 1),
            sym("close", "method", 30, 1),
            sym("helper", "fn", 50, 0),
        ];

        let all = outline_rows(&items, &HashSet::new(), "", false, 22);
        assert_eq!(all.len(), 4);
        assert!(all[0].has_children);
        assert!(all[0].expanded);
        assert!(!all[1].has_children);
        assert!(
            all[1].active,
            "cursor on line 22 highlights `open` (line 20)"
        );

        let mut collapsed = HashSet::new();
        collapsed.insert(all[0].id.to_string());
        let folded = outline_rows(&items, &collapsed, "", false, 22);
        assert_eq!(folded.len(), 2);
        assert_eq!(folded[0].name.as_str(), "Editor");
        assert!(!folded[0].expanded);
        assert_eq!(folded[1].name.as_str(), "helper");
    }

    #[test]
    fn filter_keeps_ancestors_and_sort_alpha_preserves_nesting() {
        let items = vec![
            sym("Zeta", "struct", 1, 0),
            sym("b_method", "method", 5, 1),
            sym("a_method", "method", 10, 1),
            sym("Alpha", "fn", 20, 0),
        ];

        let sorted = outline_rows(&items, &HashSet::new(), "", true, 0);
        let names: Vec<&str> = sorted.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["Alpha", "Zeta", "a_method", "b_method"]);

        let filtered = outline_rows(&items, &HashSet::new(), "a_method", false, 0);
        let fnames: Vec<&str> = filtered.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(fnames, vec!["Zeta", "a_method"]);
    }
}
