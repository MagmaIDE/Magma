//! Unified `WorkspaceIndex` combining stub symbols, import edges, trigrams,
//! and TODO markers keyed by `FileId` with `SearchScope` filtering.

use std::collections::HashSet;
use std::path::Path;

use project::{FileId, SearchScope, Vfs, WorkspaceSnapshot};

use crate::builtin_indexers::{
    ImportEdge, ImportEdgeIndexer, StubEntry, StubSymbolIndexer, TodoEntry, TodoIndexer,
    TrigramIndexer,
};
use crate::file_index::{FileIndexer, InvertedIndex};
use crate::store::content_hash;

#[derive(Debug, Default, Clone)]
pub struct WorkspaceIndex {
    pub symbols: InvertedIndex<String, StubEntry>,
    pub imports: InvertedIndex<String, ImportEdge>,
    pub trigrams: InvertedIndex<[u8; 3], ()>,
    pub todos: InvertedIndex<String, TodoEntry>,
}

impl WorkspaceIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn index_file(&mut self, file_id: FileId, path: &str, text: &str) -> bool {
        let hash = content_hash(text);
        let a = self
            .symbols
            .update_file(file_id, hash, StubSymbolIndexer.index_file(path, text));
        let b = self
            .imports
            .update_file(file_id, hash, ImportEdgeIndexer.index_file(path, text));
        let c = self
            .trigrams
            .update_file(file_id, hash, TrigramIndexer.index_file(path, text));
        let d = self
            .todos
            .update_file(file_id, hash, TodoIndexer.index_file(path, text));
        a || b || c || d
    }

    pub fn remove_file(&mut self, file_id: FileId) {
        self.symbols.remove_file(file_id);
        self.imports.remove_file(file_id);
        self.trigrams.remove_file(file_id);
        self.todos.remove_file(file_id);
    }

    pub fn clear(&mut self) {
        self.symbols.clear();
        self.imports.clear();
        self.trigrams.clear();
        self.todos.clear();
    }

    /// Return candidate `FileId`s containing all trigrams of `needle`.
    /// Returns `None` if `needle` is shorter than 3 bytes (trigrams cannot filter).
    pub fn candidate_files(&self, needle: &str) -> Option<HashSet<FileId>> {
        let tris = TrigramIndexer::trigrams_of(needle);
        if tris.is_empty() {
            return None;
        }
        let mut iter = tris.into_iter();
        let first = iter.next()?;
        let mut candidates: HashSet<FileId> = self
            .trigrams
            .get(&first)
            .iter()
            .map(|(fid, _)| *fid)
            .collect();
        for tri in iter {
            if candidates.is_empty() {
                break;
            }
            let next_set: HashSet<FileId> = self
                .trigrams
                .get(&tri)
                .iter()
                .map(|(fid, _)| *fid)
                .collect();
            candidates.retain(|fid| next_set.contains(fid));
        }
        Some(candidates)
    }

    /// Scoped substring symbol search, ranked exact-first then shortest-first.
    pub fn search_symbols(
        &self,
        needle: &str,
        scope: &SearchScope,
        vfs: &Vfs,
        ws: &WorkspaceSnapshot,
        limit: usize,
    ) -> Vec<(FileId, StubEntry)> {
        let lower = needle.to_ascii_lowercase();
        let mut out = Vec::new();
        for (name, entries) in self.symbols.iter() {
            if !lower.is_empty() && !name.to_ascii_lowercase().contains(&lower) {
                continue;
            }
            for (fid, entry) in entries {
                if let Some(path) = vfs.path_of(*fid)
                    && scope.contains(*fid, Path::new(path), ws)
                {
                    out.push((*fid, entry.clone()));
                }
            }
        }
        out.sort_by(|a, b| {
            let exact = |n: &str| n.eq_ignore_ascii_case(needle);
            exact(&b.1.name)
                .cmp(&exact(&a.1.name))
                .then_with(|| a.1.name.len().cmp(&b.1.name.len()))
                .then_with(|| a.1.name.cmp(&b.1.name))
        });
        out.truncate(limit);
        out
    }

    pub fn files_importing(&self, target: &str) -> Vec<FileId> {
        let mut out: Vec<FileId> = self
            .imports
            .get(&target.to_string())
            .iter()
            .map(|(fid, _)| *fid)
            .collect();
        out.sort();
        out.dedup();
        out
    }

    pub fn todos_by_tag(&self, tag: &str) -> Vec<(FileId, TodoEntry)> {
        self.todos.get(&tag.to_string()).to_vec()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use project::{ContentRoot, ModuleEntity, ModuleId, RootKind};

    #[test]
    fn workspace_index_supports_trigram_candidates_and_scoped_symbol_search() {
        let mut vfs = Vfs::new();
        let (f_src, _) = vfs.intern("/repo/src/engine.rs");
        let (f_test, _) = vfs.intern("/repo/tests/engine_test.rs");

        let ws = WorkspaceSnapshot {
            generation: 1,
            root: PathBuf::from("/repo"),
            modules: vec![ModuleEntity {
                id: ModuleId(0),
                name: "repo".into(),
                root: PathBuf::from("/repo"),
                language: "rust".into(),
                content_roots: vec![
                    ContentRoot {
                        path: PathBuf::from("/repo/src"),
                        kind: RootKind::Source,
                    },
                    ContentRoot {
                        path: PathBuf::from("/repo/tests"),
                        kind: RootKind::Test,
                    },
                ],
                sdk: None,
                facets: vec![],
                deps: vec![],
            }],
            libraries: vec![],
            toolchains: vec![],
        };

        let mut idx = WorkspaceIndex::new();
        idx.index_file(
            f_src,
            "/repo/src/engine.rs",
            "use crate::parser;\n// FIXME: handle edge case\npub fn analyze_graph() {}\n",
        );
        idx.index_file(
            f_test,
            "/repo/tests/engine_test.rs",
            "fn analyze_graph_test() {}\n",
        );

        let cands = idx.candidate_files("analyze_graph").unwrap();
        assert!(cands.contains(&f_src));
        assert!(cands.contains(&f_test));
        assert!(idx.candidate_files("nonexistent_xyz").unwrap().is_empty());

        let src_only =
            idx.search_symbols("analyze", &SearchScope::ProjectSources, &vfs, &ws, 10);
        assert_eq!(src_only.len(), 1);
        assert_eq!(src_only[0].0, f_src);

        let test_only =
            idx.search_symbols("analyze", &SearchScope::ProjectTests, &vfs, &ws, 10);
        assert_eq!(test_only.len(), 1);
        assert_eq!(test_only[0].0, f_test);

        assert_eq!(idx.files_importing("crate::parser"), vec![f_src]);
        assert_eq!(idx.todos_by_tag("FIXME").len(), 1);
    }
}
