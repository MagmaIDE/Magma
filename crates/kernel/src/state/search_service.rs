//! Live Search Everywhere query aggregator and NavigationHistory service
//! backed by `Editor::services` (`ServiceRegistry`).

use semantic::AnalysisSnapshot;

use crate::semantic::analysis_service::AnalysisService;
use crate::state::Editor;
use crate::state::navigation::{
    LocationStamp, NavigationHistory, NavigationTarget, SearchEverywhere, SearchHit,
    SearchProvider, SearchScope,
};

#[derive(Default)]
pub struct NavigationService {
    pub history: NavigationHistory,
}

impl NavigationService {
    pub fn for_editor(ed: &mut Editor) -> &mut Self {
        ed.services.get_or_default::<Self>()
    }

    pub fn record_location(ed: &mut Editor, path: impl Into<String>, line: usize, column: usize) {
        Self::for_editor(ed).history.record(LocationStamp {
            path: path.into(),
            line,
            column,
        });
    }
}

struct VecProvider {
    id: &'static str,
    scope: SearchScope,
    priority: u8,
    hits: Vec<SearchHit>,
}

fn fuzzy_score(needle: &str, haystack: &str) -> Option<i32> {
    if needle.is_empty() {
        return Some(0);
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

impl SearchProvider for VecProvider {
    fn id(&self) -> &'static str {
        self.id
    }
    fn scope(&self) -> SearchScope {
        self.scope
    }
    fn priority(&self) -> u8 {
        self.priority
    }
    fn search(&self, query: &str) -> Vec<SearchHit> {
        let q = query.trim();
        let mut matched: Vec<SearchHit> = self
            .hits
            .iter()
            .filter_map(|h| {
                let bonus = fuzzy_score(q, &h.title)
                    .or_else(|| fuzzy_score(q, &h.detail).map(|s| s / 2))?;
                let mut hit = h.clone();
                hit.score += bonus / 100;
                Some(hit)
            })
            .collect();
        matched.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
        matched
    }
}

/// Run a unified Search Everywhere query across open & project files,
/// semantic + indexed symbols, registered commands, tool windows, text, and
/// recent locations.
pub fn search_everywhere(
    ed: &mut Editor,
    query: &str,
    scope: SearchScope,
    limit: usize,
) -> Vec<SearchHit> {
    let mut se = SearchEverywhere::new();
    let mut seen_paths = std::collections::HashSet::new();

    // 1. Open buffers + project files (Files)
    let mut file_hits: Vec<SearchHit> = ed
        .buffers
        .iter()
        .map(|(_, arc)| {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            let path = buf.path.clone().unwrap_or_else(|| buf.name.clone());
            seen_paths.insert(path.clone());
            SearchHit {
                provider_id: "files",
                title: buf.name.clone(),
                detail: path.clone(),
                score: 65,
                target: NavigationTarget::FileLocation {
                    path,
                    line: 1,
                    column: 0,
                },
            }
        })
        .collect();
    for rel in &ed.project_manager.project.files {
        if !seen_paths.insert(rel.clone()) {
            continue;
        }
        let title = rel.rsplit('/').next().unwrap_or(rel).to_string();
        file_hits.push(SearchHit {
            provider_id: "files",
            title,
            detail: rel.clone(),
            score: 55,
            target: NavigationTarget::FileLocation {
                path: rel.clone(),
                line: 1,
                column: 0,
            },
        });
    }
    se.register(Box::new(VecProvider {
        id: "files",
        scope: SearchScope::Files,
        priority: 30,
        hits: file_hits,
    }));

    // 2. Semantic workspace symbols + ProjectIndex symbols (Symbols)
    let snap = AnalysisService::snapshot(ed);
    let mut seen_syms = std::collections::HashSet::new();
    let mut sym_hits: Vec<SearchHit> = snap
        .workspace_symbols(query)
        .into_iter()
        .map(|s| {
            seen_syms.insert((s.file.clone(), s.line, s.name.clone()));
            SearchHit {
                provider_id: "symbols",
                title: s.name.clone(),
                detail: format!("{} ({}:{})", s.kind, s.file, s.line),
                score: 75,
                target: NavigationTarget::Symbol {
                    path: s.file,
                    name: s.name,
                    line: s.line,
                },
            }
        })
        .collect();
    if !query.trim().is_empty() {
        for (path, sym) in ed.index.symbols_matching(query.trim(), 100) {
            let line = sym.line + 1;
            if !seen_syms.insert((path.clone(), line, sym.name.clone())) {
                continue;
            }
            sym_hits.push(SearchHit {
                provider_id: "symbols",
                title: sym.name.clone(),
                detail: format!("{} ({}:{})", sym.kind, path, line),
                score: 72,
                target: NavigationTarget::Symbol {
                    path,
                    name: sym.name.clone(),
                    line,
                },
            });
        }
    }
    se.register(Box::new(VecProvider {
        id: "symbols",
        scope: SearchScope::Symbols,
        priority: 40,
        hits: sym_hits,
    }));

    // 3. Registered commands + Tool windows (Actions)
    let mut cmd_hits: Vec<SearchHit> = ed
        .commands
        .list()
        .into_iter()
        .map(|name| SearchHit {
            provider_id: "actions",
            title: name.to_string(),
            detail: "command".into(),
            score: 50,
            target: NavigationTarget::Command(name.to_string()),
        })
        .collect();
    for panel in ed.tool_windows.list() {
        cmd_hits.push(SearchHit {
            provider_id: "panels",
            title: panel.title.clone(),
            detail: format!("panel ({})", panel.side.as_str()),
            score: 54,
            target: NavigationTarget::ToolWindow(panel.id.clone()),
        });
    }
    se.register(Box::new(VecProvider {
        id: "actions",
        scope: SearchScope::Actions,
        priority: 20,
        hits: cmd_hits,
    }));

    // 4. Text matches across open buffers and indexed project files (Text)
    let q_lower = query.trim().to_ascii_lowercase();
    let mut text_hits = Vec::new();
    if q_lower.len() >= 2 && matches!(scope, SearchScope::All | SearchScope::Text) {
        let mut searched_paths = std::collections::HashSet::new();
        'bufs: for (_, arc) in ed.buffers.iter() {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            let path = buf.path.clone().unwrap_or_else(|| buf.name.clone());
            searched_paths.insert(path.clone());
            for line_idx in 0..buf.line_count() {
                if let Some(line) = buf.line(line_idx)
                    && let Some(col) = line.to_ascii_lowercase().find(&q_lower)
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
                    if text_hits.len() >= 50 {
                        break 'bufs;
                    }
                }
            }
        }
        if text_hits.len() < 50
            && let Some(root) = ed.project_manager.project.root.as_ref()
        {
            const MAX_TEXT_FILE_BYTES: u64 = 512 * 1024;
            'files: for rel in &ed.project_manager.project.files {
                let full = root.join(rel);
                let full_str = full.to_string_lossy().to_string();
                if searched_paths.contains(&full_str) || searched_paths.contains(rel) {
                    continue;
                }
                let Ok(meta) = std::fs::metadata(&full) else {
                    continue;
                };
                if meta.len() > MAX_TEXT_FILE_BYTES {
                    continue;
                }
                let Ok(content) = std::fs::read_to_string(&full) else {
                    continue;
                };
                for (line_idx, line) in content.lines().enumerate() {
                    if let Some(col) = line.to_ascii_lowercase().find(&q_lower) {
                        text_hits.push(SearchHit {
                            provider_id: "text",
                            title: line.trim().to_string(),
                            detail: format!("{}:{}", rel, line_idx + 1),
                            score: 42,
                            target: NavigationTarget::FileLocation {
                                path: full_str.clone(),
                                line: line_idx + 1,
                                column: col,
                            },
                        });
                        if text_hits.len() >= 50 {
                            break 'files;
                        }
                    }
                }
            }
        }
    }
    se.register(Box::new(VecProvider {
        id: "text",
        scope: SearchScope::Text,
        priority: 15,
        hits: text_hits,
    }));

    // 5. Recent files from NavigationHistory
    let history_snapshot = NavigationService::for_editor(ed).history.clone();
    let recent_hits: Vec<SearchHit> = history_snapshot
        .recent_files()
        .enumerate()
        .map(|(i, path)| SearchHit {
            provider_id: "recent",
            title: std::path::Path::new(path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(path)
                .to_string(),
            detail: path.to_string(),
            score: 70 - (i as i32).min(30),
            target: NavigationTarget::FileLocation {
                path: path.to_string(),
                line: 1,
                column: 0,
            },
        })
        .collect();
    se.register(Box::new(VecProvider {
        id: "recent",
        scope: SearchScope::Recent,
        priority: 25,
        hits: recent_hits,
    }));

    se.query(query, scope, Some(&history_snapshot), limit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::DiskFileSystem;
    use semantic::{FactSource, Symbol, SymbolKind};

    #[test]
    fn search_everywhere_aggregates_files_symbols_commands_and_recents() {
        let mut ed = Editor::new(Box::new(DiskFileSystem));
        let key = ed.create_buffer_from_str("parser.rs", "fn parse_expr() {}");
        ed.buffers.get(key).unwrap().lock().unwrap().path = Some("src/parser.rs".into());
        ed.commands
            .register_fn("parse-now", "Run parser", vec![], |_, _| Ok(()));

        AnalysisService::for_editor(&mut ed).host.publish_symbols(
            "src/parser.rs",
            1,
            FactSource::TreeSitter,
            vec![Symbol {
                name: "parse_expr".into(),
                kind: SymbolKind::Function,
                file: "src/parser.rs".into(),
                line: 1,
                column: 0,
                documentation: None,
            }],
        );
        NavigationService::record_location(&mut ed, "src/parser.rs", 1, 0);

        let hits = search_everywhere(&mut ed, "parse", SearchScope::All, 10);
        let providers: Vec<&str> = hits.iter().map(|h| h.provider_id).collect();
        assert!(providers.contains(&"symbols"));
        assert!(providers.contains(&"files"));
        assert!(providers.contains(&"actions"));
        assert!(providers.contains(&"recent"));
    }

    #[test]
    fn search_everywhere_text_scope_scans_indexed_project_files() {
        let dir = std::env::temp_dir().join(format!("magma_se_text_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("needle.txt");
        std::fs::write(&file, "first line\nunique_search_token here\n").unwrap();

        let mut ed = Editor::new(Box::new(DiskFileSystem));
        ed.project_manager.project.root = Some(dir.clone());
        ed.project_manager.project.files = vec!["needle.txt".into()];

        let hits = search_everywhere(&mut ed, "unique_search_token", SearchScope::Text, 10);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].provider_id, "text");
        assert!(hits[0].detail.contains("needle.txt:2"));
    }
}
