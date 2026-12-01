//! The database tool's live state: configured sources, live session
//! handles, the lazy catalog cache per source, and the open data tabs
//! (record browsers and query results) with their staged edits.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use db::model::{CatalogNode, RecordSet};
use db::provider::{MutationResult, SessionHandle, StatementResult};

pub use crate::db::source::SourceEntry;
use crate::db::tab::DataTab;
pub use crate::db::tab::StagedEdits;
use crate::db::tree::IntrospectTree;

const HISTORY_CAP: usize = 50;

#[derive(Default)]
pub struct DbState {
    pub sources: Vec<SourceEntry>,
    next_source_id: u64,
    /// Live sessions keyed by source id.
    pub sessions: HashMap<u64, Arc<SessionHandle>>,
    /// Catalog cache per source.
    pub trees: HashMap<u64, IntrospectTree>,
    /// Whole-schema snapshot per source, feeding console completion.
    pub catalogs: HashMap<u64, Arc<db::Catalog>>,
    /// The source the explorer, console, and new tabs target.
    pub active: Option<u64>,
    /// Nodes with introspection in flight: (source, node id).
    pub loading: HashSet<(u64, String)>,
    /// Open data tabs (record browsers and query results).
    pub tabs: Vec<DataTab>,
    pub active_tab: Option<u64>,
    next_tab_id: u64,
    /// SQL console buffer per source (slab key of the *sql: …* buffer).
    pub consoles: HashMap<u64, usize>,
    /// Passwords typed this session that were not saved to the secrets
    /// file.  Never persisted, never projected to the UI.
    pub session_passwords: HashMap<u64, String>,
    /// Incremented per dispatched query; late results with stale jobs drop.
    pub query_job: u64,
    /// Incremented per connection-form probe; the open form matches on it.
    pub test_token: u64,
    pub last_test: Option<Result<String, String>>,
    /// Recent successful statements, most recent first.
    pub history: Vec<String>,
    /// Last global connection error (connect form / connect command).
    pub last_error: Option<String>,
}

impl DbState {
    pub fn add_source(&mut self, mut entry: SourceEntry) -> u64 {
        self.next_source_id += 1;
        let id = self.next_source_id;
        entry.config.source_id = id;
        self.sources.push(entry);
        if self.active.is_none() {
            self.active = Some(id);
        }
        id
    }

    /// After a workspace restore, resume id assignment past the highest
    /// restored id.
    pub fn next_id_after_restore(&mut self) {
        self.next_source_id = self.sources.iter().map(|s| s.id()).max().unwrap_or(0);
        self.next_tab_id = self.tabs.iter().map(|t| t.id).max().unwrap_or(0);
        if self.active.is_none() {
            self.active = self.sources.first().map(|s| s.id());
        }
    }

    pub fn next_source_id(&self) -> u64 {
        self.next_source_id
    }

    pub fn remove_source(&mut self, id: u64) {
        self.sources.retain(|s| s.id() != id);
        self.sessions.remove(&id);
        self.trees.remove(&id);
        self.catalogs.remove(&id);
        self.consoles.remove(&id);
        self.session_passwords.remove(&id);
        self.loading.retain(|(s, _)| *s != id);
        self.tabs.retain(|t| t.source_id != id);
        if self
            .active_tab
            .is_some_and(|t| !self.tabs.iter().any(|x| x.id == t))
        {
            self.active_tab = self.tabs.last().map(|t| t.id);
        }
        if self.active == Some(id) {
            self.active = self.sources.first().map(|s| s.id());
        }
    }

    pub fn source(&self, id: u64) -> Option<&SourceEntry> {
        self.sources.iter().find(|s| s.id() == id)
    }

    pub fn source_mut(&mut self, id: u64) -> Option<&mut SourceEntry> {
        self.sources.iter_mut().find(|s| s.id() == id)
    }

    /// The data source the panel currently targets.
    pub fn active_source(&self) -> Option<&SourceEntry> {
        let id = self.active?;
        self.source(id)
    }

    pub fn is_connected(&self, id: u64) -> bool {
        self.sessions.contains_key(&id)
    }

    pub fn take_next_job(&mut self) -> u64 {
        self.query_job += 1;
        self.query_job
    }

    pub fn take_next_tab_id(&mut self) -> u64 {
        self.next_tab_id += 1;
        self.next_tab_id
    }

    pub fn take_next_test_token(&mut self) -> u64 {
        self.test_token += 1;
        self.test_token
    }

    /// The password a connect may use: what the user typed this session
    /// (unsaved) wins, then the stored one.  The caller resolves stored
    /// passwords; this only orchestrates.
    pub fn password_for(&self, id: u64, stored: impl Fn() -> Option<String>) -> Option<String> {
        if let Some(pw) = self.session_passwords.get(&id) {
            return Some(pw.clone());
        }
        stored()
    }

    // ── Tree ────────────────────────────────────────────────────────────

    pub fn tree(&self, id: u64) -> &IntrospectTree {
        static EMPTY: std::sync::LazyLock<IntrospectTree> =
            std::sync::LazyLock::new(IntrospectTree::new);
        self.trees.get(&id).unwrap_or(&EMPTY)
    }

    pub fn tree_mut(&mut self, id: u64) -> &mut IntrospectTree {
        self.trees.entry(id).or_default()
    }

    /// Apply a finished introspection; stale results for dead sources or
    /// superseded loads drop.
    pub fn apply_introspected(
        &mut self,
        source_id: u64,
        path: &str,
        children: Result<Vec<CatalogNode>, String>,
    ) {
        self.loading.remove(&(source_id, path.to_string()));
        let Some(tree) = self.trees.get_mut(&source_id) else {
            return;
        };
        match children {
            Ok(children) => {
                if self.sessions.contains_key(&source_id) {
                    tree.apply_children(path, children, None);
                }
            }
            Err(e) => tree.apply_children(path, Vec::new(), Some(e)),
        }
    }

    pub fn is_loading(&self, source_id: u64, path: &str) -> bool {
        self.loading.contains(&(source_id, path.to_string()))
    }

    // ── Tabs ────────────────────────────────────────────────────────────

    pub fn tab(&self, id: u64) -> Option<&DataTab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn tab_mut(&mut self, id: u64) -> Option<&mut DataTab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn active_tab(&self) -> Option<&DataTab> {
        let id = self.active_tab?;
        self.tab(id)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut DataTab> {
        let id = self.active_tab?;
        self.tab_mut(id)
    }

    /// The source a console buffer belongs to, by buffer slab key.
    pub fn console_source(&self, buffer_key: usize) -> Option<u64> {
        self.consoles
            .iter()
            .find(|(_, k)| **k == buffer_key)
            .map(|(s, _)| *s)
    }

    pub fn close_tab(&mut self, id: u64) {
        self.tabs.retain(|t| t.id != id);
        if self.active_tab == Some(id) {
            self.active_tab = self.tabs.last().map(|t| t.id);
        }
    }

    /// Apply a finished script to its tab if the job is still current.
    pub fn apply_query(
        &mut self,
        job: u64,
        tab_id: u64,
        results: Result<Vec<StatementResult>, String>,
    ) {
        let Some(tab) = self.tab_mut(tab_id) else {
            return;
        };
        if tab.job != job {
            return;
        }
        tab.busy = false;
        match results {
            Ok(results) => {
                tab.results = results;
                tab.active_result = 0;
                tab.error = None;
            }
            Err(e) => tab.error = Some(e),
        }
    }

    /// Apply a finished record page to its tab if the job is still
    /// current.
    pub fn apply_page(&mut self, job: u64, tab_id: u64, page: Result<RecordSet, String>) {
        let Some(tab) = self.tab_mut(tab_id) else {
            return;
        };
        if tab.job != job {
            return;
        }
        tab.busy = false;
        match page {
            Ok(set) => {
                tab.record_set = Some(set);
                tab.error = None;
            }
            Err(e) => tab.error = Some(e),
        }
    }

    /// Apply finished mutations; success clears the staged set.
    pub fn apply_edits(&mut self, tab_id: u64, result: Result<MutationResult, String>) {
        let Some(tab) = self.tab_mut(tab_id) else {
            return;
        };
        match result {
            Ok(_) => {
                tab.staged.clear();
                tab.error = None;
            }
            Err(e) => tab.error = Some(e),
        }
    }

    pub fn note_history(&mut self, sql: &str) {
        let sql = sql.trim();
        if sql.is_empty() {
            return;
        }
        self.history.retain(|h| h != sql);
        self.history.insert(0, sql.to_string());
        self.history.truncate(HISTORY_CAP);
    }

    /// Interrupt the active source's running statement.
    pub fn interrupt_active(&self) -> bool {
        match self.active.and_then(|id| self.sessions.get(&id)) {
            Some(session) => {
                session.interrupt();
                true
            }
            None => false,
        }
    }
}
