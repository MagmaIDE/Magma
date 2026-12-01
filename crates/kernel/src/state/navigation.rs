//! Unified Search Everywhere provider protocol and NavigationHistory stack.

use std::collections::VecDeque;

const MAX_NAV_HISTORY: usize = 256;
const MAX_RECENT_FILES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocationStamp {
    pub path: String,
    pub line: usize,
    pub column: usize,
}

/// Back/forward navigation stack and MRU recent-files tracker.
#[derive(Debug, Clone, Default)]
pub struct NavigationHistory {
    back: VecDeque<LocationStamp>,
    forward: VecDeque<LocationStamp>,
    recent_files: VecDeque<String>,
}

impl NavigationHistory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, loc: LocationStamp) {
        if self.back.back() == Some(&loc) {
            return;
        }
        self.touch_recent(&loc.path);
        self.forward.clear();
        self.back.push_back(loc);
        while self.back.len() > MAX_NAV_HISTORY {
            self.back.pop_front();
        }
    }

    pub fn back(&mut self, current: LocationStamp) -> Option<LocationStamp> {
        let prev = self.back.pop_back()?;
        self.forward.push_front(current);
        while self.forward.len() > MAX_NAV_HISTORY {
            self.forward.pop_back();
        }
        Some(prev)
    }

    pub fn forward(&mut self, current: LocationStamp) -> Option<LocationStamp> {
        let next = self.forward.pop_front()?;
        self.back.push_back(current);
        while self.back.len() > MAX_NAV_HISTORY {
            self.back.pop_front();
        }
        Some(next)
    }

    pub fn recent_files(&self) -> impl Iterator<Item = &str> {
        self.recent_files.iter().map(String::as_str)
    }

    fn touch_recent(&mut self, path: &str) {
        self.recent_files.retain(|p| p != path);
        self.recent_files.push_front(path.to_string());
        while self.recent_files.len() > MAX_RECENT_FILES {
            self.recent_files.pop_back();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchScope {
    All,
    Files,
    Symbols,
    Actions,
    Recent,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavigationTarget {
    FileLocation {
        path: String,
        line: usize,
        column: usize,
    },
    Symbol {
        path: String,
        name: String,
        line: usize,
    },
    Command(String),
    ToolWindow(String),
}

impl NavigationTarget {
    pub fn path(&self) -> Option<&str> {
        match self {
            Self::FileLocation { path, .. } | Self::Symbol { path, .. } => Some(path.as_str()),
            Self::Command(_) | Self::ToolWindow(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub provider_id: &'static str,
    pub title: String,
    pub detail: String,
    pub score: i32,
    pub target: NavigationTarget,
}

/// Pluggable search surface backing Search Everywhere.
pub trait SearchProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn scope(&self) -> SearchScope;
    fn priority(&self) -> u8;
    fn search(&self, query: &str) -> Vec<SearchHit>;
}

/// Aggregates registered [`SearchProvider`]s with scope filtering and recency boosting.
#[derive(Default)]
pub struct SearchEverywhere {
    providers: Vec<Box<dyn SearchProvider>>,
}

impl SearchEverywhere {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, provider: Box<dyn SearchProvider>) {
        self.providers.push(provider);
    }

    pub fn query(
        &self,
        query: &str,
        scope: SearchScope,
        history: Option<&NavigationHistory>,
        limit: usize,
    ) -> Vec<SearchHit> {
        let mut ranked: Vec<(i32, u8, SearchHit)> = Vec::new();
        for provider in &self.providers {
            if scope != SearchScope::All && provider.scope() != scope {
                continue;
            }
            let prio = provider.priority();
            for mut hit in provider.search(query) {
                if let (Some(hist), Some(path)) = (history, hit.target.path())
                    && let Some(pos) = hist.recent_files().position(|r| r == path)
                {
                    let boost = (32_i32 - (pos as i32 * 4)).max(4);
                    hit.score += boost;
                }
                ranked.push((hit.score, prio, hit));
            }
        }
        ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        ranked.into_iter().take(limit).map(|(_, _, h)| h).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct StaticProvider {
        id: &'static str,
        scope: SearchScope,
        priority: u8,
        hits: Vec<SearchHit>,
    }

    impl SearchProvider for StaticProvider {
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
                .filter(|h| q.is_empty() || h.title.to_ascii_lowercase().contains(&q))
                .cloned()
                .collect()
        }
    }

    #[test]
    fn navigation_history_walks_back_forward_and_tracks_recent_files() {
        let mut nav = NavigationHistory::new();
        let a = LocationStamp {
            path: "src/a.rs".into(),
            line: 10,
            column: 0,
        };
        let b = LocationStamp {
            path: "src/b.rs".into(),
            line: 20,
            column: 4,
        };
        let c = LocationStamp {
            path: "src/c.rs".into(),
            line: 30,
            column: 2,
        };

        nav.record(a.clone());
        nav.record(b.clone());
        assert_eq!(nav.back(c.clone()), Some(b.clone()));
        assert_eq!(nav.back(b.clone()), Some(a.clone()));
        assert_eq!(nav.forward(a), Some(b));
        let recents: Vec<&str> = nav.recent_files().collect();
        assert_eq!(recents, vec!["src/b.rs", "src/a.rs"]);
    }

    #[test]
    fn search_everywhere_filters_by_scope_and_boosts_recent_files() {
        let mut se = SearchEverywhere::new();
        se.register(Box::new(StaticProvider {
            id: "files",
            scope: SearchScope::Files,
            priority: 10,
            hits: vec![
                SearchHit {
                    provider_id: "files",
                    title: "old.rs".into(),
                    detail: "src/old.rs".into(),
                    score: 50,
                    target: NavigationTarget::FileLocation {
                        path: "src/old.rs".into(),
                        line: 1,
                        column: 0,
                    },
                },
                SearchHit {
                    provider_id: "files",
                    title: "recent.rs".into(),
                    detail: "src/recent.rs".into(),
                    score: 45,
                    target: NavigationTarget::FileLocation {
                        path: "src/recent.rs".into(),
                        line: 1,
                        column: 0,
                    },
                },
            ],
        }));
        se.register(Box::new(StaticProvider {
            id: "actions",
            scope: SearchScope::Actions,
            priority: 5,
            hits: vec![SearchHit {
                provider_id: "actions",
                title: "Rename Symbol".into(),
                detail: "lsp-rename".into(),
                score: 90,
                target: NavigationTarget::Command("lsp-rename".into()),
            }],
        }));

        let mut nav = NavigationHistory::new();
        nav.record(LocationStamp {
            path: "src/recent.rs".into(),
            line: 12,
            column: 0,
        });

        let files = se.query("", SearchScope::Files, Some(&nav), 10);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].title, "recent.rs");

        let all = se.query("", SearchScope::All, Some(&nav), 10);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].title, "Rename Symbol");
    }
}
