//! Live Search Everywhere query aggregator and NavigationHistory service
//! backed by `Editor::services` (`ServiceRegistry`).

use semantic::AnalysisSnapshot;

use crate::semantic::analysis_service::AnalysisService;
use crate::state::navigation::{
    LocationStamp, NavigationHistory, NavigationTarget, SearchEverywhere, SearchHit,
    SearchProvider, SearchScope,
};
use crate::state::Editor;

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
        let q = query.to_ascii_lowercase();
        self.hits
            .iter()
            .filter(|h| {
                q.is_empty()
                    || h.title.to_ascii_lowercase().contains(&q)
                    || h.detail.to_ascii_lowercase().contains(&q)
            })
            .cloned()
            .collect()
    }
}

/// Run a unified Search Everywhere query across open files, semantic workspace
/// symbols (`AnalysisHost`), registered commands, and recent locations.
pub fn search_everywhere(
    ed: &mut Editor,
    query: &str,
    scope: SearchScope,
    limit: usize,
) -> Vec<SearchHit> {
    let mut se = SearchEverywhere::new();

    // 1. Open buffers (Files)
    let file_hits: Vec<SearchHit> = ed
        .buffers
        .iter()
        .map(|(_, arc)| {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            let path = buf.path.clone().unwrap_or_else(|| buf.name.clone());
            SearchHit {
                provider_id: "files",
                title: buf.name.clone(),
                detail: path.clone(),
                score: 60,
                target: NavigationTarget::FileLocation {
                    path,
                    line: 1,
                    column: 0,
                },
            }
        })
        .collect();
    se.register(Box::new(VecProvider {
        id: "files",
        scope: SearchScope::Files,
        priority: 30,
        hits: file_hits,
    }));

    // 2. Semantic workspace symbols from AnalysisHost
    let snap = AnalysisService::snapshot(ed);
    let sym_hits: Vec<SearchHit> = snap
        .workspace_symbols(query)
        .into_iter()
        .map(|s| SearchHit {
            provider_id: "symbols",
            title: s.name.clone(),
            detail: format!("{} ({}:{})", s.kind, s.file, s.line),
            score: 75,
            target: NavigationTarget::Symbol {
                path: s.file,
                name: s.name,
                line: s.line,
            },
        })
        .collect();
    se.register(Box::new(VecProvider {
        id: "symbols",
        scope: SearchScope::Symbols,
        priority: 40,
        hits: sym_hits,
    }));

    // 3. Registered commands (Actions)
    let cmd_hits: Vec<SearchHit> = ed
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
    se.register(Box::new(VecProvider {
        id: "actions",
        scope: SearchScope::Actions,
        priority: 20,
        hits: cmd_hits,
    }));

    // 4. Recent files from NavigationHistory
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
}
