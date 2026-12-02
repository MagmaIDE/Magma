//! Async Search Everywhere text search and allocation-light matching helpers.

use std::collections::HashSet;
use std::path::Path;

use crate::project::Event;
use crate::runtime::{BackgroundEvent, Lane};
use crate::semantic::provider::DiagnosticSeverity;
use crate::state::Editor;
use crate::state::navigation::{NavigationTarget, SearchHit};
use crate::task::QuickfixEntry;

const MAX_TEXT_HITS: usize = 50;
const MAX_TEXT_FILE_BYTES: u64 = 512 * 1024;

#[derive(Default)]
pub struct SearchEverywhereTextService {
    pub generation: u64,
    pub query: String,
    pub results: Vec<QuickfixEntry>,
    pub results_epoch: u64,
    pub in_progress: bool,
}

impl SearchEverywhereTextService {
    pub fn for_editor(ed: &mut Editor) -> &mut Self {
        ed.services.get_or_default::<Self>()
    }

    pub fn epoch(ed: &mut Editor) -> u64 {
        Self::for_editor(ed).results_epoch
    }

    pub fn apply_results(ed: &mut Editor, generation: u64, entries: Vec<QuickfixEntry>) -> bool {
        let svc = Self::for_editor(ed);
        if generation != svc.generation {
            return false;
        }
        svc.results = entries;
        svc.in_progress = false;
        svc.results_epoch += 1;
        true
    }
}

/// Case-insensitive substring search without allocating a lowercased copy
/// when both strings are ASCII.
pub fn find_ascii_ci(haystack: &str, needle_lower: &str) -> Option<usize> {
    if needle_lower.is_empty() {
        return Some(0);
    }
    if haystack.is_ascii() && needle_lower.is_ascii() {
        let h = haystack.as_bytes();
        let n = needle_lower.as_bytes();
        if n.len() > h.len() {
            return None;
        }
        return h
            .windows(n.len())
            .position(|w| w.iter().zip(n.iter()).all(|(a, b)| a.to_ascii_lowercase() == *b));
    }
    haystack.to_lowercase().find(needle_lower)
}

/// Case-insensitive fuzzy match with an allocation-free ASCII fast path.
pub fn fuzzy_score(needle: &str, haystack: &str) -> Option<i32> {
    if needle.is_empty() {
        return Some(0);
    }
    if needle.is_ascii() && haystack.is_ascii() {
        let n = needle.as_bytes();
        let h = haystack.as_bytes();
        if n.len() <= h.len()
            && let Some(pos) = h.windows(n.len()).position(|w| w.eq_ignore_ascii_case(n))
        {
            return Some(10_000 - pos as i32);
        }
        let mut spread = 0i32;
        let mut h_idx = 0usize;
        for &nb in n {
            let nl = nb.to_ascii_lowercase();
            let mut found = None;
            while h_idx < h.len() {
                if h[h_idx].to_ascii_lowercase() == nl {
                    found = Some(h_idx);
                    h_idx += 1;
                    break;
                }
                h_idx += 1;
            }
            spread += found? as i32;
        }
        return Some(1_000 - spread);
    }

    let n: Vec<char> = needle.to_lowercase().chars().collect();
    let h: Vec<char> = haystack.to_lowercase().chars().collect();
    if let Some(pos) = h.windows(n.len()).position(|w| w == n.as_slice()) {
        return Some(10_000 - pos as i32);
    }
    let mut spread = 0i32;
    let mut h_idx = 0usize;
    for c in &n {
        let mut found = None;
        while h_idx < h.len() {
            if h[h_idx] == *c {
                found = Some(h_idx);
                h_idx += 1;
                break;
            }
            h_idx += 1;
        }
        spread += found? as i32;
    }
    Some(1_000 - spread)
}

fn scan_disk_files(
    root: &Path,
    files: &[String],
    searched_paths: &HashSet<String>,
    q_lower: &str,
    limit: usize,
) -> Vec<QuickfixEntry> {
    let mut out = Vec::new();
    if limit == 0 {
        return out;
    }
    'files: for rel in files {
        let full = root.join(rel);
        let full_str = full.to_string_lossy().to_string();
        if searched_paths.contains(&full_str) || searched_paths.contains(rel) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&full) else {
            continue;
        };
        if !meta.is_file() || meta.len() > MAX_TEXT_FILE_BYTES {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&full) else {
            continue;
        };
        for (line_idx, line) in content.lines().enumerate() {
            if let Some(col) = find_ascii_ci(line, q_lower) {
                out.push(QuickfixEntry {
                    filename: full_str.clone(),
                    line: line_idx + 1,
                    col,
                    message: line.trim().to_string(),
                    severity: DiagnosticSeverity::Info,
                });
                if out.len() >= limit {
                    break 'files;
                }
            }
        }
    }
    out
}

fn entry_to_hit(entry: &QuickfixEntry, root: Option<&Path>) -> SearchHit {
    let rel = root
        .and_then(|r| Path::new(&entry.filename).strip_prefix(r).ok())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| entry.filename.clone());
    SearchHit {
        provider_id: "text",
        title: entry.message.clone(),
        detail: format!("{}:{}", rel, entry.line),
        score: 42,
        target: NavigationTarget::FileLocation {
            path: entry.filename.clone(),
            line: entry.line,
            column: entry.col,
        },
    }
}

fn candidate_project_files(ed: &Editor, root: &Path, q_lower: &str) -> Vec<String> {
    let wi = ed.workspace_index();
    if wi.trigrams.file_count() > 0
        && let Some(ids) = wi.candidate_files(q_lower)
    {
        let vfs = &ed.project_manager.project.vfs;
        let mut out: Vec<String> = ids
            .into_iter()
            .filter_map(|fid| vfs.path_of(fid))
            .map(|p| {
                Path::new(p)
                    .strip_prefix(root)
                    .map(|r| r.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| p.to_string())
            })
            .collect();
        out.sort();
        return out;
    }
    ed.project_manager.project.files.clone()
}

/// Collect text hits from open buffers immediately and dispatch project-file
/// scanning onto the background pool when one is attached.
pub fn collect_text_hits(ed: &mut Editor, query: &str) -> Vec<SearchHit> {
    let q_lower = query.trim().to_ascii_lowercase();
    let mut text_hits = Vec::new();
    if q_lower.len() < 2 {
        return text_hits;
    }

    let mut searched_paths = HashSet::new();
    'bufs: for (_, arc) in ed.buffers.iter() {
        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        let path = buf.path.clone().unwrap_or_else(|| buf.name.clone());
        searched_paths.insert(path.clone());
        for line_idx in 0..buf.line_count() {
            if let Some(line) = buf.line(line_idx)
                && let Some(col) = find_ascii_ci(&line, &q_lower)
            {
                text_hits.push(SearchHit {
                    provider_id: "text",
                    title: line.trim().to_string(),
                    detail: format!("{}:{}", path, line_idx + 1),
                    score: 45,
                    target: NavigationTarget::FileLocation {
                        path: path.clone(),
                        line: line_idx + 1,
                        column: col,
                    },
                });
                if text_hits.len() >= MAX_TEXT_HITS {
                    break 'bufs;
                }
            }
        }
    }

    let remaining = MAX_TEXT_HITS.saturating_sub(text_hits.len());
    let Some(root) = ed.project_manager.project.root.clone() else {
        return text_hits;
    };
    if remaining == 0 {
        return text_hits;
    }

    if let Some(bg) = ed.background.clone() {
        let needs_spawn = {
            let svc = SearchEverywhereTextService::for_editor(ed);
            if svc.query != q_lower {
                svc.generation += 1;
                svc.query = q_lower.clone();
                svc.results.clear();
                svc.in_progress = true;
                Some(svc.generation)
            } else {
                None
            }
        };
        if let Some(generation) = needs_spawn {
            let files = candidate_project_files(ed, &root, &q_lower);
            let sender = bg.sender.clone();
            let root_bg = root.clone();
            bg.spawn_on(Lane::Indexing, Some("search-everywhere-text"), move || {
                let entries =
                    scan_disk_files(&root_bg, &files, &searched_paths, &q_lower, remaining);
                let _ = sender.send(BackgroundEvent::Project(
                    Event::SearchEverywhereTextResults {
                        generation,
                        entries,
                    },
                ));
            });
        }
        let cached: Vec<QuickfixEntry> = SearchEverywhereTextService::for_editor(ed).results.clone();
        for entry in cached.iter().take(remaining) {
            text_hits.push(entry_to_hit(entry, Some(&root)));
        }
    } else {
        let files = candidate_project_files(ed, &root, &q_lower);
        let entries = scan_disk_files(&root, &files, &searched_paths, &q_lower, remaining);
        for entry in &entries {
            text_hits.push(entry_to_hit(entry, Some(&root)));
        }
    }

    text_hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{BackgroundHandle, process_background_event};
    use crate::state::navigation::SearchScope;
    use crate::state::search_service::search_everywhere;
    use crate::storage::DiskFileSystem;
    use std::sync::Arc;
    use tokio::runtime::Runtime;
    use tokio::sync::mpsc;

    #[test]
    fn find_ascii_ci_and_fuzzy_score_match_case_insensitively() {
        assert_eq!(find_ascii_ci("Hello World", "world"), Some(6));
        assert_eq!(find_ascii_ci("Hello World", "missing"), None);
        assert!(fuzzy_score("prs", "parser.rs").is_some());
        assert!(
            fuzzy_score("parse", "parser.rs").unwrap() > fuzzy_score("prs", "parser.rs").unwrap()
        );
    }

    #[test]
    fn search_everywhere_dispatches_disk_scan_off_ui_thread_with_generation_guard() {
        let dir = std::env::temp_dir().join(format!("magma_se_async_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("async_hit.txt"), "line1\nalpha_async_token\n").unwrap();

        let rt = Arc::new(Runtime::new().unwrap());
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut ed = Editor::new(Box::new(DiskFileSystem));
        ed.background = Some(BackgroundHandle::new(rt, tx));
        ed.project_manager.project.root = Some(dir.clone());
        ed.project_manager.project.files = vec!["async_hit.txt".into()];

        let initial = search_everywhere(&mut ed, "alpha_async_token", SearchScope::Text, 10);
        assert!(initial.is_empty());
        assert!(SearchEverywhereTextService::for_editor(&mut ed).in_progress);
        let gen1 = SearchEverywhereTextService::for_editor(&mut ed).generation;

        let ev = rx.blocking_recv().expect("expected background search event");
        process_background_event(&mut ed, ev);

        assert!(!SearchEverywhereTextService::for_editor(&mut ed).in_progress);
        let after = search_everywhere(&mut ed, "alpha_async_token", SearchScope::Text, 10);
        assert_eq!(after.len(), 1);
        assert!(after[0].detail.contains("async_hit.txt:2"));

        let stale_applied = SearchEverywhereTextService::apply_results(&mut ed, gen1 - 1, vec![]);
        assert!(!stale_applied);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trigram_index_prefilters_candidate_files() {
        let dir = std::env::temp_dir().join(format!("magma_se_tri_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("hit.rs"), "fn needle_trigram_fn() {}\n").unwrap();
        std::fs::write(dir.join("miss.rs"), "fn unrelated_other() {}\n").unwrap();

        let mut ed = Editor::new(Box::new(DiskFileSystem));
        ed.project_manager.project.root = Some(dir.clone());
        ed.project_manager.project.files = vec!["hit.rs".into(), "miss.rs".into()];
        let (f1, _) = ed.project_manager.project.vfs.intern("hit.rs");
        let (f2, _) = ed.project_manager.project.vfs.intern("miss.rs");
        ed.workspace_index_mut()
            .index_file(f1, "hit.rs", "fn needle_trigram_fn() {}\n");
        ed.workspace_index_mut()
            .index_file(f2, "miss.rs", "fn unrelated_other() {}\n");

        let candidates = candidate_project_files(&ed, &dir, "needle_trigram");
        assert_eq!(candidates, vec!["hit.rs".to_string()]);

        let hits = search_everywhere(&mut ed, "needle_trigram", SearchScope::Text, 10);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].detail.contains("hit.rs:1"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
