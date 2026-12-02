//! First-class `SearchScope` predicates over `FileId` and `WorkspaceSnapshot`.

use std::collections::HashSet;
use std::path::Path;

use crate::vfs::{FileId, Vfs};
use crate::workspace_model::{ModuleId, RootKind, WorkspaceSnapshot};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchScope {
    All,
    ProjectFiles,
    ProjectSources,
    ProjectTests,
    Module(ModuleId),
    ModuleWithDependencies(ModuleId),
    ProjectAndLibraries,
    Files(HashSet<FileId>),
    Union(Box<SearchScope>, Box<SearchScope>),
    Intersect(Box<SearchScope>, Box<SearchScope>),
    Exclude(Box<SearchScope>, Box<SearchScope>),
}

impl SearchScope {
    pub fn union(self, other: SearchScope) -> Self {
        Self::Union(Box::new(self), Box::new(other))
    }

    pub fn intersect(self, other: SearchScope) -> Self {
        Self::Intersect(Box::new(self), Box::new(other))
    }

    pub fn exclude(self, other: SearchScope) -> Self {
        Self::Exclude(Box::new(self), Box::new(other))
    }

    pub fn contains(&self, file_id: FileId, path: &Path, ws: &WorkspaceSnapshot) -> bool {
        match self {
            Self::All => !ws.is_excluded(path),
            Self::ProjectFiles => ws.module_for_path(path).is_some() && !ws.is_excluded(path),
            Self::ProjectSources => {
                if ws.is_excluded(path) {
                    return false;
                }
                match ws.root_kind_for_path(path) {
                    Some(RootKind::Source) => true,
                    Some(_) => false,
                    None => ws.module_for_path(path).is_some(),
                }
            }
            Self::ProjectTests => ws.root_kind_for_path(path) == Some(RootKind::Test),
            Self::Module(mid) => {
                !ws.is_excluded(path) && ws.module_for_path(path).is_some_and(|m| m.id == *mid)
            }
            Self::ModuleWithDependencies(mid) => {
                if ws.is_excluded(path) {
                    return false;
                }
                let Some(owner) = ws.module_for_path(path) else {
                    return false;
                };
                owner.id == *mid || ws.transitive_module_deps(*mid).contains(&owner.id)
            }
            Self::ProjectAndLibraries => {
                (!ws.is_excluded(path) && ws.module_for_path(path).is_some())
                    || ws.is_library_path(path)
            }
            Self::Files(set) => set.contains(&file_id),
            Self::Union(a, b) => a.contains(file_id, path, ws) || b.contains(file_id, path, ws),
            Self::Intersect(a, b) => a.contains(file_id, path, ws) && b.contains(file_id, path, ws),
            Self::Exclude(a, b) => a.contains(file_id, path, ws) && !b.contains(file_id, path, ws),
        }
    }

    pub fn filter_vfs(&self, vfs: &Vfs, ws: &WorkspaceSnapshot) -> Vec<FileId> {
        let mut out: Vec<FileId> = vfs
            .iter()
            .filter(|&(id, path)| self.contains(id, Path::new(path), ws))
            .map(|(id, _)| id)
            .collect();
        out.sort();
        out
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::workspace_model::{ContentRoot, DepScope, DepTarget, ModuleDep, ModuleEntity};

    #[test]
    fn scope_filters_sources_tests_modules_and_algebra() {
        let ws = WorkspaceSnapshot {
            generation: 1,
            root: PathBuf::from("/repo"),
            modules: vec![
                ModuleEntity {
                    id: ModuleId(0),
                    name: "app".into(),
                    root: PathBuf::from("/repo/app"),
                    language: "rust".into(),
                    content_roots: vec![
                        ContentRoot {
                            path: PathBuf::from("/repo/app/src"),
                            kind: RootKind::Source,
                        },
                        ContentRoot {
                            path: PathBuf::from("/repo/app/tests"),
                            kind: RootKind::Test,
                        },
                        ContentRoot {
                            path: PathBuf::from("/repo/app/target"),
                            kind: RootKind::Excluded,
                        },
                    ],
                    sdk: None,
                    facets: vec![],
                    deps: vec![ModuleDep {
                        target: DepTarget::Module(ModuleId(1)),
                        scope: DepScope::Compile,
                    }],
                },
                ModuleEntity {
                    id: ModuleId(1),
                    name: "core".into(),
                    root: PathBuf::from("/repo/core"),
                    language: "rust".into(),
                    content_roots: vec![ContentRoot {
                        path: PathBuf::from("/repo/core/src"),
                        kind: RootKind::Source,
                    }],
                    sdk: None,
                    facets: vec![],
                    deps: vec![],
                },
            ],
            libraries: vec![],
            toolchains: vec![],
        };

        let mut vfs = Vfs::new();
        let (f_src, _) = vfs.intern("/repo/app/src/main.rs");
        let (f_test, _) = vfs.intern("/repo/app/tests/it.rs");
        let (f_excl, _) = vfs.intern("/repo/app/target/out.rs");
        let (f_core, _) = vfs.intern("/repo/core/src/lib.rs");

        assert_eq!(
            SearchScope::ProjectSources.filter_vfs(&vfs, &ws),
            vec![f_src, f_core]
        );
        assert_eq!(
            SearchScope::ProjectTests.filter_vfs(&vfs, &ws),
            vec![f_test]
        );
        assert_eq!(
            SearchScope::Module(ModuleId(0)).filter_vfs(&vfs, &ws),
            vec![f_src, f_test]
        );
        assert_eq!(
            SearchScope::ModuleWithDependencies(ModuleId(0)).filter_vfs(&vfs, &ws),
            vec![f_src, f_test, f_core]
        );
        assert!(!SearchScope::All.contains(f_excl, Path::new("/repo/app/target/out.rs"), &ws));

        let non_test_app = SearchScope::Module(ModuleId(0)).exclude(SearchScope::ProjectTests);
        assert_eq!(non_test_app.filter_vfs(&vfs, &ws), vec![f_src]);
    }
}
