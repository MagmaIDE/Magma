//! Project-tree row projection: file nodes + editor buffers + VCS status → Slint `TreeItem`s.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use kernel::project::tree::{
    FileNode, ancestor_dirs, compact_middle, filter_tree, relative_to_project, visible_rows,
    visible_rows_all_expanded,
};
use kernel::state::Editor;
use kernel::text_engine::diagnostic::DiagnosticSeverity;

use crate::TreeItem;

/// Display `(name, short_path)` for the project root header row.
pub fn project_root_display(ed: &Editor) -> (String, String) {
    let proj = &ed.project_manager.project;
    let Some(root) = proj.root.as_deref() else {
        return (String::new(), String::new());
    };
    let name = proj
        .name
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            root.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| root.to_string_lossy().into_owned())
        });
    let hint = shorten_home(root);
    (name, hint)
}

fn shorten_home(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() {
            if let Some(rest) = raw.strip_prefix(&home) {
                return format!("~{rest}");
            }
        }
    }
    raw.into_owned()
}

/// Priority order for propagated VCS status on ancestor directories.
fn vcs_rank(code: &str) -> u8 {
    match code {
        "U" => 4,
        "D" => 3,
        "M" => 2,
        "A" | "?" => 1,
        _ => 0,
    }
}

fn merge_vcs(map: &mut HashMap<String, &'static str>, path: String, code: &'static str) {
    let entry = map.entry(path).or_insert("");
    if vcs_rank(code) > vcs_rank(entry) {
        *entry = code;
    }
}

fn normalize_vcs_code(code: char) -> &'static str {
    match code {
        'U' => "U",
        'D' => "D",
        'A' => "A",
        '?' => "?",
        'M' | 'R' | 'C' | 'T' => "M",
        _ => "M",
    }
}

fn collect_vcs(
    ed: &Editor,
) -> (HashMap<String, &'static str>, HashMap<String, &'static str>) {
    let mut file_status: HashMap<String, &'static str> = HashMap::new();
    let mut dir_status: HashMap<String, &'static str> = HashMap::new();
    let Some(status) = ed.vc.last_status.as_ref() else {
        return (file_status, dir_status);
    };
    let root = ed.project_manager.project.root.as_deref();

    let mut record = |raw_path: &str, code: &'static str| {
        let rel = relative_to_project(root, raw_path);
        if rel.is_empty() {
            return;
        }
        merge_vcs(&mut file_status, rel.clone(), code);
        for dir in ancestor_dirs(&rel) {
            merge_vcs(&mut dir_status, dir, code);
        }
    };

    for p in &status.conflicts {
        record(p, "U");
    }
    for f in &status.unstaged {
        record(&f.path, normalize_vcs_code(f.code));
    }
    for f in &status.staged {
        record(&f.path, normalize_vcs_code(f.code));
    }
    for p in &status.untracked {
        record(p, "?");
    }

    (file_status, dir_status)
}

pub fn tree_rows(
    ed: &Editor,
    nodes: &[FileNode],
    expanded: &HashSet<String>,
    filter: &str,
    compact: bool,
) -> Vec<TreeItem> {
    let root = ed.project_manager.project.root.as_deref();
    let mut modified_files: HashSet<String> = HashSet::new();
    let mut error_files: HashSet<String> = HashSet::new();
    let mut error_dirs: HashSet<String> = HashSet::new();

    for (_, arc) in &ed.buffers {
        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        let raw = buf.path.as_deref().unwrap_or(&buf.name);
        let rel = relative_to_project(root, raw);
        if rel.is_empty() {
            continue;
        }
        if buf.modified() {
            modified_files.insert(rel.clone());
        }
        let has_err = buf
            .get_diagnostics()
            .iter()
            .any(|d| d.severity == DiagnosticSeverity::Error);
        if has_err {
            for dir in ancestor_dirs(&rel) {
                error_dirs.insert(dir);
            }
            error_files.insert(rel);
        }
    }

    let (vcs_files, vcs_dirs) = collect_vcs(ed);

    let filtering = !filter.trim().is_empty();
    let filtered_owned;
    let working: &[FileNode] = if filtering {
        filtered_owned = filter_tree(nodes, filter);
        &filtered_owned
    } else {
        nodes
    };

    let compacted_owned;
    let final_nodes: &[FileNode] = if compact {
        compacted_owned = compact_middle(working);
        &compacted_owned
    } else {
        working
    };

    let rows = if filtering {
        visible_rows_all_expanded(final_nodes)
    } else {
        visible_rows(final_nodes, expanded)
    };

    rows.into_iter()
        .map(|row| {
            let (icon, color, icon_path, icon_image) =
                icon_for(ed, &row.name, row.is_dir, row.expanded);
            let has_error = if row.is_dir {
                error_dirs.contains(&row.path)
            } else {
                error_files.contains(&row.path)
            };
            let git_status = if row.is_dir {
                vcs_dirs.get(&row.path).copied().unwrap_or("")
            } else {
                vcs_files.get(&row.path).copied().unwrap_or("")
            };
            TreeItem {
                name: row.name.into(),
                path: row.path.clone().into(),
                depth: row.depth as i32,
                is_dir: row.is_dir,
                ignored: row.ignored,
                modified: !row.is_dir && modified_files.contains(&row.path),
                has_error,
                git_status: git_status.into(),
                expanded: row.expanded,
                icon: icon.into(),
                icon_color: color,
                icon_path: icon_path.into(),
                icon_image,
            }
        })
        .collect()
}

fn icon_for(
    ed: &Editor,
    name: &str,
    is_dir: bool,
    expanded: bool,
) -> (String, slint::Color, String, slint::Image) {
    let (glyph, color, path) = if is_dir {
        match ed.icons.folder_icon(expanded) {
            Some(kernel::icons::IconKind::Glyph { glyph, color }) => (
                *glyph,
                color.map(|(r, g, b)| slint::Color::from_rgb_u8(r, g, b)),
                None,
            ),
            Some(kernel::icons::IconKind::Svg { path }) => ('\0', None, Some(path.clone())),
            _ => ('\u{F024B}', None, None),
        }
    } else {
        match ed.icons.lookup(name) {
            Some(kernel::icons::IconKind::Glyph { glyph, color }) => (
                *glyph,
                color.map(|(r, g, b)| slint::Color::from_rgb_u8(r, g, b)),
                None,
            ),
            Some(kernel::icons::IconKind::Svg { path }) => ('\0', None, Some(path.clone())),
            _ => ('\u{EA7B}', None, None),
        }
    };
    let color = color.unwrap_or(if is_dir {
        slint::Color::from_rgb_u8(180, 190, 254)
    } else {
        slint::Color::from_rgb_u8(166, 173, 200)
    });
    let icon_path = path
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let icon_image = if !icon_path.is_empty() {
        slint::Image::load_from_path(Path::new(&icon_path)).unwrap_or_default()
    } else {
        slint::Image::default()
    };
    let glyph_str = if icon_path.is_empty() {
        glyph.to_string()
    } else {
        String::new()
    };
    (glyph_str, color, icon_path, icon_image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernel::project::tree::build;
    use kernel::vc::{FileStatus, VcStatus};

    #[test]
    fn vcs_status_propagates_to_ancestor_dirs_with_priority() {
        let mut ed = Editor::new(Box::new(kernel::storage::DiskFileSystem::new()));
        ed.vc.last_status = Some(VcStatus {
            backend_name: "git".into(),
            branch: "main".into(),
            has_staging: true,
            staged: vec![FileStatus {
                path: "src/a/new.rs".into(),
                code: 'A',
            }],
            unstaged: vec![FileStatus {
                path: "src/b/mod.rs".into(),
                code: 'M',
            }],
            untracked: vec!["docs/todo.md".into()],
            conflicts: vec!["src/b/conflict.rs".into()],
        });

        let files: Vec<String> = vec![
            "src/a/new.rs".into(),
            "src/b/mod.rs".into(),
            "src/b/conflict.rs".into(),
            "docs/todo.md".into(),
            "Cargo.toml".into(),
        ];
        let nodes = build(&files, &HashSet::new());
        let mut expanded = HashSet::new();
        expanded.insert("src".into());
        expanded.insert("src/a".into());
        expanded.insert("src/b".into());
        expanded.insert("docs".into());

        let rows = tree_rows(&ed, &nodes, &expanded, "", false);
        let status_of = |p: &str| {
            rows.iter()
                .find(|r| r.path.as_str() == p)
                .map(|r| r.git_status.as_str().to_string())
                .unwrap()
        };

        assert_eq!(status_of("src/b/conflict.rs"), "U");
        assert_eq!(status_of("src/b"), "U", "conflict wins over modified on parent dir");
        assert_eq!(status_of("src"), "U", "conflict propagates to top-level dir");
        assert_eq!(status_of("src/a"), "A");
        assert_eq!(status_of("docs/todo.md"), "?");
        assert_eq!(status_of("docs"), "?");
        assert_eq!(status_of("Cargo.toml"), "");
    }
}
