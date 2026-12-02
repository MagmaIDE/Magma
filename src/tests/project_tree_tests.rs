//! Project tree projection — nesting, ordering, and expansion.

use std::collections::HashSet;

use crate::kernel::project::tree::{
    ancestor_dirs, build, collect_dirs, compact_middle, filter_tree, visible_rows,
    visible_rows_all_expanded,
};

fn files() -> Vec<String> {
    vec![
        "src/main.rs".into(),
        "src/kernel/mod.rs".into(),
        "Cargo.toml".into(),
        "docs/readme.md".into(),
    ]
}

#[test]
fn tree_nests_and_sorts_dirs_before_files() {
    let tree = build(&files(), &HashSet::new());
    assert_eq!(view_names(&tree), vec!["docs", "src", "Cargo.toml"]);
    let src = tree.iter().find(|n| n.name == "src").unwrap();
    assert!(src.is_dir);
    assert_eq!(view_names(&src.children), vec!["kernel", "main.rs"]);
    let kernel = src.children.iter().find(|n| n.name == "kernel").unwrap();
    assert_eq!(kernel.path, "src/kernel");
    assert_eq!(kernel.children[0].path, "src/kernel/mod.rs");
}

#[test]
fn visible_rows_respect_collapsed_directories() {
    let tree = build(&files(), &HashSet::new());
    let mut expanded = HashSet::new();

    let collapsed = visible_rows(&tree, &expanded);
    assert_eq!(row_paths(&collapsed), vec!["docs", "src", "Cargo.toml"]);
    assert!(collapsed.iter().all(|r| !r.expanded));

    expanded.insert("src".to_string());
    let open = visible_rows(&tree, &expanded);
    assert_eq!(
        row_paths(&open),
        vec!["docs", "src", "src/kernel", "src/main.rs", "Cargo.toml"]
    );
    let kernel = open.iter().find(|r| r.path == "src/kernel").unwrap();
    assert_eq!(kernel.depth, 1);
    assert!(!kernel.expanded, "kernel is still collapsed");

    let mut all = HashSet::new();
    collect_dirs(&tree, &mut all);
    assert!(all.contains("src") && all.contains("src/kernel") && all.contains("docs"));
    assert!(all.iter().all(|p| !p.ends_with(".rs")));
}

fn view_names(nodes: &[crate::kernel::project::tree::FileNode]) -> Vec<&str> {
    nodes.iter().map(|n| n.name.as_str()).collect()
}

fn row_paths(rows: &[crate::kernel::project::tree::TreeRow]) -> Vec<&str> {
    rows.iter().map(|r| r.path.as_str()).collect()
}

#[test]
fn compact_middle_collapses_single_child_dir_chains() {
    let paths: Vec<String> = vec![
        "crates/kernel/src/lib.rs".into(),
        "crates/kernel/src/mod.rs".into(),
        "src/a/file.rs".into(),
        "src/b/file.rs".into(),
    ];
    let tree = build(&paths, &HashSet::new());
    let compacted = compact_middle(&tree);

    let crates = compacted
        .iter()
        .find(|n| n.path == "crates/kernel/src")
        .unwrap();
    assert_eq!(crates.name, "crates/kernel/src");
    assert_eq!(crates.children.len(), 2);

    // `src` has two child dirs (`a` and `b`), so it stays uncompacted.
    let src = compacted.iter().find(|n| n.path == "src").unwrap();
    assert_eq!(src.name, "src");
    assert_eq!(view_names(&src.children), vec!["a", "b"]);
}

#[test]
fn filter_tree_keeps_matching_files_and_ancestors() {
    let tree = build(&files(), &HashSet::new());

    let filtered = filter_tree(&tree, "MOD.RS");
    let rows = visible_rows_all_expanded(&filtered);
    assert_eq!(
        row_paths(&rows),
        vec!["src", "src/kernel", "src/kernel/mod.rs"]
    );
    assert!(rows[0].expanded && rows[1].expanded);

    // Matching a directory name keeps its full subtree.
    let dir_match = filter_tree(&tree, "docs");
    let dir_rows = visible_rows_all_expanded(&dir_match);
    assert_eq!(row_paths(&dir_rows), vec!["docs", "docs/readme.md"]);

    // Blank query leaves the tree intact.
    assert_eq!(filter_tree(&tree, "   ").len(), tree.len());
}

#[test]
fn ancestor_dirs_returns_all_prefixes_in_order() {
    assert_eq!(
        ancestor_dirs("crates/kernel/src/lib.rs"),
        vec!["crates", "crates/kernel", "crates/kernel/src"]
    );
    assert!(ancestor_dirs("Cargo.toml").is_empty());
    assert!(ancestor_dirs("").is_empty());
}
