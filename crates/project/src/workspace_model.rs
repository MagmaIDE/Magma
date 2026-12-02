//! Immutable, entity-based Workspace Model (IntelliJ EntityStorage style).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ModuleId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LibraryId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ToolchainId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RootKind {
    Source,
    Test,
    Resource,
    Generated,
    Excluded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentRoot {
    pub path: PathBuf,
    pub kind: RootKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Facet {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub source: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DepScope {
    Compile,
    Test,
    Runtime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DepTarget {
    Module(ModuleId),
    Library(LibraryId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleDep {
    pub target: DepTarget,
    pub scope: DepScope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleEntity {
    pub id: ModuleId,
    pub name: String,
    pub root: PathBuf,
    pub language: String,
    pub content_roots: Vec<ContentRoot>,
    pub sdk: Option<ToolchainId>,
    pub facets: Vec<Facet>,
    pub deps: Vec<ModuleDep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryEntity {
    pub id: LibraryId,
    pub name: String,
    pub version: String,
    pub root: Option<PathBuf>,
    pub source_roots: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolchainEntity {
    pub id: ToolchainId,
    pub name: String,
    pub kind: String,
    pub binary_path: PathBuf,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceSnapshot {
    pub generation: u64,
    pub root: PathBuf,
    pub modules: Vec<ModuleEntity>,
    pub libraries: Vec<LibraryEntity>,
    pub toolchains: Vec<ToolchainEntity>,
}

impl WorkspaceSnapshot {
    pub fn module(&self, id: ModuleId) -> Option<&ModuleEntity> {
        self.modules.iter().find(|m| m.id == id)
    }

    pub fn module_by_name(&self, name: &str) -> Option<&ModuleEntity> {
        self.modules.iter().find(|m| m.name == name)
    }

    pub fn library(&self, id: LibraryId) -> Option<&LibraryEntity> {
        self.libraries.iter().find(|l| l.id == id)
    }

    pub fn toolchain(&self, id: ToolchainId) -> Option<&ToolchainEntity> {
        self.toolchains.iter().find(|t| t.id == id)
    }

    /// Longest-prefix match so nested monorepo modules claim their own files
    /// before the workspace root module.
    pub fn module_for_path(&self, path: &Path) -> Option<&ModuleEntity> {
        let abs = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        };
        self.modules
            .iter()
            .filter(|m| abs.starts_with(&m.root))
            .max_by_key(|m| m.root.as_os_str().len())
    }

    /// Longest-prefix content-root classification for `path`.
    pub fn root_kind_for_path(&self, path: &Path) -> Option<RootKind> {
        let abs = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        };
        let module = self.module_for_path(&abs)?;
        module
            .content_roots
            .iter()
            .filter(|cr| abs.starts_with(&cr.path))
            .max_by_key(|cr| cr.path.as_os_str().len())
            .map(|cr| cr.kind)
    }

    pub fn is_excluded(&self, path: &Path) -> bool {
        self.root_kind_for_path(path) == Some(RootKind::Excluded)
    }

    pub fn is_library_path(&self, path: &Path) -> bool {
        let abs = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        };
        self.libraries.iter().any(|lib| {
            lib.root.as_ref().is_some_and(|r| abs.starts_with(r))
                || lib.source_roots.iter().any(|sr| abs.starts_with(sr))
        })
    }

    pub fn transitive_module_deps(&self, start: ModuleId) -> Vec<ModuleId> {
        let mut visited = HashSet::new();
        let mut stack = vec![start];
        while let Some(cur) = stack.pop() {
            if !visited.insert(cur) {
                continue;
            }
            if let Some(m) = self.module(cur) {
                for dep in &m.deps {
                    if let DepTarget::Module(target) = dep.target
                        && !visited.contains(&target)
                    {
                        stack.push(target);
                    }
                }
            }
        }
        visited.remove(&start);
        let mut out: Vec<ModuleId> = visited.into_iter().collect();
        out.sort();
        out
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceDiff {
    pub generation: u64,
    pub added_modules: Vec<ModuleId>,
    pub removed_modules: Vec<ModuleId>,
    pub updated_modules: Vec<ModuleId>,
    pub added_libraries: Vec<LibraryId>,
    pub removed_libraries: Vec<LibraryId>,
}

impl WorkspaceDiff {
    pub fn is_empty(&self) -> bool {
        self.added_modules.is_empty()
            && self.removed_modules.is_empty()
            && self.updated_modules.is_empty()
            && self.added_libraries.is_empty()
            && self.removed_libraries.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct WorkspaceModel {
    current: Arc<WorkspaceSnapshot>,
}

impl Default for WorkspaceModel {
    fn default() -> Self {
        Self {
            current: Arc::new(WorkspaceSnapshot::default()),
        }
    }
}

impl WorkspaceModel {
    pub fn new() -> Self {
        Self::default()
    }

    /// O(1) immutable snapshot clone for off-thread consumers.
    pub fn snapshot(&self) -> Arc<WorkspaceSnapshot> {
        Arc::clone(&self.current)
    }

    pub fn generation(&self) -> u64 {
        self.current.generation
    }

    /// Atomically replace the workspace snapshot and return the structural diff.
    pub fn replace(&mut self, mut next: WorkspaceSnapshot) -> WorkspaceDiff {
        let prev = &self.current;
        next.generation = prev.generation.wrapping_add(1);

        let prev_mods: HashMap<ModuleId, &ModuleEntity> =
            prev.modules.iter().map(|m| (m.id, m)).collect();
        let next_mods: HashMap<ModuleId, &ModuleEntity> =
            next.modules.iter().map(|m| (m.id, m)).collect();

        let mut added_modules = Vec::new();
        let mut updated_modules = Vec::new();
        for (id, m) in &next_mods {
            match prev_mods.get(id) {
                None => added_modules.push(*id),
                Some(old) if old != m => updated_modules.push(*id),
                Some(_) => {}
            }
        }
        let mut removed_modules: Vec<ModuleId> = prev_mods
            .keys()
            .filter(|id| !next_mods.contains_key(id))
            .copied()
            .collect();

        let prev_libs: HashSet<LibraryId> = prev.libraries.iter().map(|l| l.id).collect();
        let next_libs: HashSet<LibraryId> = next.libraries.iter().map(|l| l.id).collect();
        let mut added_libraries: Vec<LibraryId> = next_libs.difference(&prev_libs).copied().collect();
        let mut removed_libraries: Vec<LibraryId> =
            prev_libs.difference(&next_libs).copied().collect();

        added_modules.sort();
        removed_modules.sort();
        updated_modules.sort();
        added_libraries.sort();
        removed_libraries.sort();

        let diff = WorkspaceDiff {
            generation: next.generation,
            added_modules,
            removed_modules,
            updated_modules,
            added_libraries,
            removed_libraries,
        };
        self.current = Arc::new(next);
        diff
    }

    pub fn reset(&mut self) {
        let next_gen = self.current.generation.wrapping_add(1);
        self.current = Arc::new(WorkspaceSnapshot {
            generation: next_gen,
            ..WorkspaceSnapshot::default()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_workspace() -> WorkspaceSnapshot {
        WorkspaceSnapshot {
            generation: 0,
            root: PathBuf::from("/repo"),
            modules: vec![
                ModuleEntity {
                    id: ModuleId(0),
                    name: "root".into(),
                    root: PathBuf::from("/repo"),
                    language: "rust".into(),
                    content_roots: vec![
                        ContentRoot {
                            path: PathBuf::from("/repo/src"),
                            kind: RootKind::Source,
                        },
                        ContentRoot {
                            path: PathBuf::from("/repo/target"),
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
                    name: "web".into(),
                    root: PathBuf::from("/repo/web"),
                    language: "node".into(),
                    content_roots: vec![
                        ContentRoot {
                            path: PathBuf::from("/repo/web/src"),
                            kind: RootKind::Source,
                        },
                        ContentRoot {
                            path: PathBuf::from("/repo/web/tests"),
                            kind: RootKind::Test,
                        },
                    ],
                    sdk: None,
                    facets: vec![],
                    deps: vec![],
                },
            ],
            libraries: vec![LibraryEntity {
                id: LibraryId(0),
                name: "serde".into(),
                version: "1.0".into(),
                root: Some(PathBuf::from("/cargo/registry/serde")),
                source_roots: vec![],
            }],
            toolchains: vec![],
        }
    }

    #[test]
    fn longest_prefix_matches_nested_module_and_root_kinds() {
        let ws = sample_workspace();
        assert_eq!(
            ws.module_for_path(Path::new("/repo/web/src/app.ts"))
                .map(|m| m.name.as_str()),
            Some("web")
        );
        assert_eq!(
            ws.module_for_path(Path::new("src/main.rs"))
                .map(|m| m.name.as_str()),
            Some("root")
        );
        assert_eq!(
            ws.root_kind_for_path(Path::new("/repo/web/tests/app.test.ts")),
            Some(RootKind::Test)
        );
        assert!(ws.is_excluded(Path::new("/repo/target/debug/app")));
        assert!(ws.is_library_path(Path::new("/cargo/registry/serde/src/lib.rs")));
    }

    #[test]
    fn workspace_model_replace_emits_diff_and_bumps_generation() {
        let mut model = WorkspaceModel::new();
        let diff1 = model.replace(sample_workspace());
        assert_eq!(diff1.generation, 1);
        assert_eq!(diff1.added_modules, vec![ModuleId(0), ModuleId(1)]);
        assert_eq!(diff1.added_libraries, vec![LibraryId(0)]);

        let snap1 = model.snapshot();
        let mut next = (*snap1).clone();
        next.modules.pop();
        let diff2 = model.replace(next);
        assert_eq!(diff2.generation, 2);
        assert_eq!(diff2.removed_modules, vec![ModuleId(1)]);
        assert_eq!(snap1.modules.len(), 2);
        assert_eq!(model.snapshot().modules.len(), 1);
    }
}
