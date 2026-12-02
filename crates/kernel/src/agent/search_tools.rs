//! Read-only codebase search, file discovery, workspace diagnostics, and symbol
//! lookup tools for the agent loop (zero approval friction).

use std::path::{Path, PathBuf};

use agent::llm;
use agent::policy::glob_match;
use regex::RegexBuilder;

use crate::state::Editor;

const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    ".magma",
    "vendor",
    "dist",
    "build",
    ".next",
    "__pycache__",
];

const MAX_GREP_MATCHES: usize = 100;
const MAX_FIND_FILES: usize = 150;
const MAX_FILE_BYTES: u64 = 512 * 1024;

fn is_skipped_dir(name: &str) -> bool {
    SKIP_DIRS.contains(&name)
}

fn walk_files(root: &Path, out: &mut Vec<PathBuf>, limit: usize) {
    if out.len() >= limit {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut items: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    items.sort();
    for path in items {
        if out.len() >= limit {
            break;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if path.is_dir() {
            if !is_skipped_dir(name) {
                walk_files(&path, out, limit);
            }
        } else if path.is_file() {
            out.push(path);
        }
    }
}

/// Reuse the editor's indexed `project.files` when populated for `search_root`,
/// falling back to a direct filesystem walk only when the index is empty or
/// `search_root` lies outside the open project.
fn collect_workspace_files(
    ed: &Editor,
    project_root: &Path,
    search_root: &Path,
    limit: usize,
) -> Vec<PathBuf> {
    if search_root.is_file() {
        return vec![search_root.to_path_buf()];
    }
    let indexed = &ed.project_manager.project.files;
    if !indexed.is_empty()
        && let Ok(sub_rel) = search_root.strip_prefix(project_root)
    {
        let sub_prefix = sub_rel.to_string_lossy();
        let mut out = Vec::new();
        for rel in indexed {
            if !sub_prefix.is_empty() && !rel.starts_with(sub_prefix.as_ref()) {
                continue;
            }
            out.push(project_root.join(rel));
            if out.len() >= limit {
                break;
            }
        }
        return out;
    }
    let mut files = Vec::new();
    walk_files(search_root, &mut files, limit);
    files
}

/// Search workspace files for `pattern` (regex or literal fallback).
pub fn grep_search(
    ed: &Editor,
    pattern: &str,
    subpath: Option<&str>,
    case_insensitive: bool,
) -> String {
    if pattern.trim().is_empty() {
        return "error: grep_search requires a non-empty pattern".to_string();
    }
    let project_root = ed
        .project_manager
        .project
        .root
        .as_deref()
        .unwrap_or(Path::new("."));
    let search_root = match subpath {
        Some(p) if !p.trim().is_empty() => {
            PathBuf::from(crate::project::resolve_path(Some(project_root), p))
        }
        _ => project_root.to_path_buf(),
    };

    let re = RegexBuilder::new(pattern)
        .case_insensitive(case_insensitive)
        .build()
        .or_else(|_| {
            RegexBuilder::new(&regex::escape(pattern))
                .case_insensitive(case_insensitive)
                .build()
        });
    let Ok(re) = re else {
        return format!("error: invalid pattern '{pattern}'");
    };

    let files = collect_workspace_files(ed, project_root, &search_root, 4_000);

    let mut matches = Vec::new();
    for file in files {
        if matches.len() >= MAX_GREP_MATCHES {
            break;
        }
        if std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0) > MAX_FILE_BYTES {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&file) else {
            continue;
        };
        let rel = file
            .strip_prefix(project_root)
            .unwrap_or(&file)
            .display()
            .to_string();
        for (idx, line) in content.lines().enumerate() {
            if re.is_match(line) {
                matches.push(format!("{rel}:{}: {}", idx + 1, line.trim_end()));
                if matches.len() >= MAX_GREP_MATCHES {
                    break;
                }
            }
        }
    }

    if matches.is_empty() {
        format!("no matches for '{pattern}'")
    } else {
        let truncated = if matches.len() >= MAX_GREP_MATCHES {
            "\n…[capped at 100 matches]"
        } else {
            ""
        };
        llm::truncate_for_context(&format!("{}{truncated}", matches.join("\n")))
    }
}

/// Find files matching a glob (`*`) or case-insensitive substring pattern.
pub fn find_files(ed: &Editor, pattern: &str, subpath: Option<&str>) -> String {
    if pattern.trim().is_empty() {
        return "error: find_files requires a pattern".to_string();
    }
    let project_root = ed
        .project_manager
        .project
        .root
        .as_deref()
        .unwrap_or(Path::new("."));
    let search_root = match subpath {
        Some(p) if !p.trim().is_empty() => {
            PathBuf::from(crate::project::resolve_path(Some(project_root), p))
        }
        _ => project_root.to_path_buf(),
    };

    let files = collect_workspace_files(ed, project_root, &search_root, 6_000);

    let has_glob = pattern.contains('*');
    let needle = pattern.to_ascii_lowercase();
    let mut matched = Vec::new();
    for file in files {
        if matched.len() >= MAX_FIND_FILES {
            break;
        }
        let rel = file
            .strip_prefix(project_root)
            .unwrap_or(&file)
            .display()
            .to_string();
        let name = file.file_name().and_then(|n| n.to_str()).unwrap_or(&rel);
        let hit = if has_glob {
            glob_match(pattern, &rel) || glob_match(pattern, name)
        } else {
            rel.to_ascii_lowercase().contains(&needle)
        };
        if hit {
            matched.push(rel);
        }
    }

    if matched.is_empty() {
        format!("no files matching '{pattern}'")
    } else {
        llm::truncate_for_context(&matched.join("\n"))
    }
}

/// Return compiler/LSP diagnostics across the entire workspace (or filtered by path).
pub fn workspace_diagnostics(ed: &Editor, path_filter: Option<&str>) -> String {
    let filter = path_filter.map(|p| p.trim().to_ascii_lowercase());
    let mut lines = Vec::new();
    let mut keys: Vec<&String> = ed.semantic.diagnostics.keys().collect();
    keys.sort();
    for path in keys {
        if let Some(ref f) = filter
            && !f.is_empty()
            && !path.to_ascii_lowercase().contains(f)
        {
            continue;
        }
        if let Some(diags) = ed.semantic.diagnostics.get(path) {
            for d in diags {
                lines.push(format!(
                    "{path}:{}: {:?}: {}",
                    d.line + 1,
                    d.severity,
                    d.message
                ));
            }
        }
    }
    if lines.is_empty() {
        "no workspace diagnostics".to_string()
    } else {
        llm::truncate_for_context(&lines.join("\n"))
    }
}

/// Return diagnostics for a single file path (used as post-edit feedback).
pub fn diagnostics_for_path(ed: &Editor, resolved_path: &str, raw_path: &str) -> Option<String> {
    let mut hits = Vec::new();
    for (path, diags) in &ed.semantic.diagnostics {
        if path == resolved_path || path.ends_with(raw_path) {
            for d in diags {
                hits.push(format!(
                    "{path}:{}: {:?}: {}",
                    d.line + 1,
                    d.severity,
                    d.message
                ));
            }
        }
    }
    if hits.is_empty() {
        None
    } else {
        Some(hits.join("\n"))
    }
}

/// List indexed symbols in the workspace, optionally filtered by `query`.
pub fn get_symbols(ed: &Editor, query: Option<&str>) -> String {
    let needle = query.unwrap_or("").trim().to_ascii_lowercase();
    let mut lines: Vec<String> = ed
        .semantic
        .symbol_index
        .all_symbols()
        .into_iter()
        .filter(|s| needle.is_empty() || s.name.to_ascii_lowercase().contains(&needle))
        .take(150)
        .map(|s| format!("{}:{}: {:?} {}", s.file, s.line + 1, s.kind, s.name))
        .collect();
    lines.sort();
    if lines.is_empty() {
        "no matching symbols".to_string()
    } else {
        llm::truncate_for_context(&lines.join("\n"))
    }
}
