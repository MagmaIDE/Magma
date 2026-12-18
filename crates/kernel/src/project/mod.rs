//! Project Model — Phase 5.
//!
//! `ProjectManager` owns the active project, the multi-project registry, and
//! the project's run configurations.  A `Project` is a first-class
//! programmable object with a detected language and file index; launchable
//! build/test/run targets are `run_config::RunConfig`s seeded by `detect`.
//!
//! Key types:
//!   `Project`         — first-class project object
//!   `ProjectManager`  — active project + registry + run configurations
//!   `ProjectMember` / `Workspace` — monorepo grouping

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::run_config::RunConfigManager;

pub use project::{
    BuildDiagnostic, CargoBuildModel, CargoPackage, CargoTarget, CargoTargetKind, ContentRoot,
    DefaultProjectImporter, DepScope, DepTarget, Event, Facet, FileId, FileMeta, LibraryEntity,
    LibraryId, ModuleDep, ModuleEntity, ModuleId, ProjectImporter, RootKind, SearchScope,
    ToolchainEntity, ToolchainId, Vfs, VfsChange, WorkspaceDiff, WorkspaceModel, WorkspaceSnapshot,
    build_model, detect, framework, gitignore, importer, parse_cargo_json_diagnostic, scope,
    targets, toolchain, vfs, workspace_model,
};
pub mod file_ops;
pub mod search;
pub mod tree;
mod walk;

pub use walk::{index_change_marks_dirty, spawn_file_index, walk_files_for_test};

// ── Supporting types ──────────────────────────────────────────────────────────

/// A member subproject within a workspace (monorepo support).
#[derive(Debug, Clone)]
pub struct ProjectMember {
    pub name: String,
    pub root: PathBuf,
}

/// A workspace grouping multiple subprojects.
#[derive(Debug, Clone)]
pub struct Workspace {
    pub root: PathBuf,
    pub members: Vec<ProjectMember>,
}

/// A logical module within a project (crate, library, source directory, …).
#[derive(Debug, Clone, Default)]
pub struct Module {
    pub name: String,
    pub root: PathBuf,
    pub files: Vec<PathBuf>,
    pub language: String,
}

/// A project dependency (crate, npm package, pip package, …).
#[derive(Debug, Clone)]
pub struct Dependency {
    pub name: String,
    pub version: String,
    pub kind: DependencyKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DependencyKind {
    External,
    Internal,
}

// ── Project ───────────────────────────────────────────────────────────────────

/// First-class project object.
///
/// Carries identity/index state (root, name, workspace, files, options,
/// file_index_dirty) and the detected language; launchable targets live in
/// `ProjectManager::run_configs`.
#[derive(Debug, Clone, Default)]
pub struct Project {
    // ── Identity & index ──────────────────────────────────────────────────
    pub root: Option<PathBuf>,
    pub name: Option<String>,
    pub workspace: Option<Workspace>,
    /// Open-generation counter, bumped on every `open_root`.  Background
    /// jobs stamp results with the generation that spawned them and the
    /// foreground drops anything stale, so a slow walk, extraction, or
    /// session read for project A can never mutate project B after a switch.
    pub generation: u64,
    pub files: Vec<String>,
    pub dirs: HashSet<String>,
    pub ignored_files: HashSet<String>,
    /// Mirror of `files` for O(1) membership in the per-watcher-event path
    /// (a linear `contains` over 100k entries per FS event re-walked the
    /// CPU during any build).
    pub files_hash: HashSet<String>,
    /// Canonicalized root, cached at open: the FS-event path needed it per
    /// event and `canonicalize` is a syscall burst.
    pub canonical_root: Option<PathBuf>,
    /// Last time a `file-changed` event went to the scripting surface —
    /// bursts (git checkout) are throttled to one per interval.
    pub last_fs_emit: Option<std::time::Instant>,
    /// Bumped whenever the file list is rebuilt — render caches key on it.
    pub files_epoch: u64,
    /// Bumped whenever `spawn_file_index` starts a walk: identifies one
    /// walk's batch stream so the foreground can accumulate delta batches
    /// and drop batches interleaved from a superseded re-walk.
    pub walk_epoch: u64,
    /// The `walk_epoch` whose batches are currently being accumulated into
    /// `files`.
    pub applied_walk_id: u64,
    pub file_index_dirty: bool,
    /// True while a walk for this project generation is still in flight —
    /// the tree can show a loading hint before the first batch lands.
    pub indexing: bool,
    /// True while background run-config detection for this generation is in
    /// flight; cleared when its `TasksDetected` result lands.
    pub detecting_tasks: bool,
    /// Per-project editor options (e.g. `"tab-width"`, `"lsp-server"`).
    pub options: HashMap<String, String>,

    // ── Detection ─────────────────────────────────────────────────────────
    /// Detected language identifier: `"rust"`, `"node"`, `"python"`, `"make"`.
    pub language: String,
    pub modules: Vec<Module>,
    pub dependencies: Vec<Dependency>,
    pub vfs: project::Vfs,
    pub workspace_model: project::WorkspaceModel,
}

// ── ProjectManager ────────────────────────────────────────────────────────────

/// Manages the active project, the multi-project registry, and the active
/// project's run configurations.
#[derive(Debug, Clone, Default)]
pub struct ProjectManager {
    /// The currently active project.
    pub project: Project,
    /// Registry of all known projects indexed by project name.
    pub projects: HashMap<String, Project>,
    pub current_project: Option<String>,
    /// Maps buffer slab keys to project names.
    pub buffer_projects: HashMap<usize, String>,
    pub recent_projects: Vec<String>,
    /// Run configurations for the active project.
    pub run_configs: RunConfigManager,
}

impl ProjectManager {
    pub fn detect(&mut self, root: &str) {
        let path = std::path::Path::new(root);
        let ws = project::DefaultProjectImporter.import(path, &[]);
        self.project.workspace_model.replace(ws);
        let Some(language) = detect::detect_language(path) else {
            self.sync_active_to_registry();
            return;
        };

        self.project.language = language.to_string();
        let pb = PathBuf::from(root);
        self.run_configs.load_or_defaults(&pb, language);
        self.sync_active_to_registry();
    }

    /// Copy the active project's current state into the name-keyed registry
    /// — the registry snapshot would otherwise go stale the moment
    /// detection or indexing enriches the active project.
    pub fn sync_active_to_registry(&mut self) {
        if let (Some(name), proj) = (self.current_project.clone(), self.project.clone())
            && self.projects.contains_key(&name)
        {
            self.projects.insert(name, proj);
        }
    }

    /// Launch one of the project's run configurations through the Task
    /// System.
    pub fn launch_config(
        &mut self,
        name: &str,
        scheduler: &mut crate::task::TaskScheduler,
        bg: &crate::runtime::BackgroundHandle,
    ) -> Result<u64, String> {
        self.launch_config_with_toolchains(name, &[], scheduler, bg)
    }

    /// Like `launch_config`, resolving per-config toolchain options.
    pub fn launch_config_with_toolchains(
        &mut self,
        name: &str,
        toolchains: &[crate::toolchains::ToolchainInfo],
        scheduler: &mut crate::task::TaskScheduler,
        bg: &crate::runtime::BackgroundHandle,
    ) -> Result<u64, String> {
        let root = self
            .project
            .root
            .clone()
            .ok_or_else(|| "no project open".to_string())?;
        let language = self.project.language.clone();
        self.run_configs
            .launch_with_toolchains(name, toolchains, &language, scheduler, bg, &root)
    }

    /// Dispatch the project's `build` config.
    pub fn build(
        &mut self,
        scheduler: &mut crate::task::TaskScheduler,
        bg: &crate::runtime::BackgroundHandle,
    ) -> Result<u64, String> {
        self.launch_config("build", scheduler, bg)
    }

    /// Dispatch the project's `test` config.
    pub fn test(
        &mut self,
        scheduler: &mut crate::task::TaskScheduler,
        bg: &crate::runtime::BackgroundHandle,
    ) -> Result<u64, String> {
        self.launch_config("test", scheduler, bg)
    }

    /// Dispatch the project's `run` config.
    pub fn run(
        &mut self,
        scheduler: &mut crate::task::TaskScheduler,
        bg: &crate::runtime::BackgroundHandle,
    ) -> Result<u64, String> {
        self.launch_config("run", scheduler, bg)
    }

    /// Sync the project's current file list into the Semantic Engine's
    /// `ProjectGraph`, tagging every file with its own language from the
    /// registry's declared extensions.  The project's detected language
    /// names its build system, not its files: a Cargo project's TOML,
    /// Markdown, and Python files are not Rust.  Unknown files get `""`.
    ///
    /// Called after file indexing completes (`index::Event::ProjectIndexed`)
    /// so the Semantic Engine can route providers to newly indexed files.
    /// A file already in the graph keeps its symbols; its language is
    /// re-derived, so a plugin registered since the last walk re-tags it.
    pub fn sync_to_project_graph(
        &self,
        graph: &mut crate::semantic::project_graph::ProjectGraph,
        languages: &crate::semantic::language_registry::LanguageRegistry,
    ) {
        for file_path in &self.project.files {
            let lang = languages.language_for_path(file_path).unwrap_or("");
            match graph.files.get_mut(file_path.as_str()) {
                Some(node) => {
                    if node.language != lang {
                        node.language = lang.to_string();
                    }
                }
                None => graph.add_file(file_path, lang, vec![]),
            }
        }
    }
}

// ── Opening projects ──────────────────────────────────────────────────────────

/// Anchor `path` to the active project root.  The sidebar tree, finder
/// results, and session files speak project-relative paths, while the fs
/// layer resolves against the process cwd — which is not the project root
/// in general.  Absolute paths pass through unchanged.
pub fn resolve_path(root: Option<&std::path::Path>, path: &str) -> String {
    if std::path::Path::new(path).is_absolute() {
        return path.to_string();
    }
    match root {
        Some(root) => root.join(path).to_string_lossy().into_owned(),
        None => path.to_string(),
    }
}

/// Close every buffer and clear pane buffer references — the teardown of
/// one editing context.  A project switch or editor close must not carry
/// this project's files into the next one's tabs.  Call only when no
/// unsaved user work remains (`dirty_buffer_names` is empty): dropped
/// buffers are gone, there is no undo across the boundary.
pub fn close_all_buffers(ed: &mut crate::state::Editor) {
    let doomed: Vec<usize> = ed.buffers.iter().map(|(k, _)| k).collect();
    for key in doomed {
        ed.events.emit_typed(
            crate::event::keys::events::BUFFER_CLOSED,
            crate::event::payload::BufferClosedPayload {
                buffer_id: key.to_string(),
            },
        );
        ed.drop_buffer(key);
    }
    ed.alternate_buffer = None;
    ed.project_manager.buffer_projects.clear();
    ed.io.saves_in_flight.clear();
}

/// Set `path` as the active project root, register it, emit `project-opened`,
/// and record it in the recent-projects list.  Emits `project-closed` first
/// when a project was already active — refusing the switch while buffers
/// hold unsaved work, snapshotting the outgoing session, and closing its
/// buffers otherwise.  Call `dispatch_events_scoped` after to run Janet
/// handlers (workspace detection, run-config seeding).  The run
/// configuration store resets here and is re-seeded by `detect`.
pub fn open_root(editor: &mut crate::state::Editor, path: &str) -> Result<(), String> {
    use crate::event::keys;

    let was_active = editor.project_manager.project.root.is_some();
    if was_active {
        let dirty = editor.dirty_buffer_names();
        if !dirty.is_empty() {
            return Err(format!(
                "Save or close {} modified buffer(s) before switching projects",
                dirty.len()
            ));
        }
        // Switching projects snapshots the outgoing session first, so
        // each project reopens exactly as it was left.
        crate::session::save_if_project(editor);
        editor.events.emit_typed(
            keys::events::PROJECT_CLOSED,
            crate::event::payload::EmptyPayload,
        );
        close_all_buffers(editor);
        // Per-project subsystems follow the project out: language servers
        // were rooted in it (a survivor would answer the new project with
        // the old workspace), terminals and debug sessions run in it.
        editor.lsp.shutdown_all();
        editor.io.terminals.close_all();
        editor.debug.disconnect_all();
    }

    let pb = PathBuf::from(path);
    let name = pb
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string());
    editor.project_manager.run_configs = crate::run_config::RunConfigManager::default();
    // Breakpoints and watches are per-project session state: the store
    // clears with the project and the new project's session file refills it.
    editor.debug.breakpoints.clear();
    editor.debug.watches.clear();
    // A restore still draining for the outgoing project must not show on
    // the new one's progress surface, and the outgoing generation's
    // outstanding extraction slots are invalidated with it — their records
    // would be dropped as stale.
    editor.chrome.session_restore_pending = 0;
    editor.index.clear_pending();
    editor.semantic.clear_workspace_state();
    if editor.mcp_mut().load_from_root(std::path::Path::new(path)) > 0 {
        for err in editor.mcp_mut().ensure_connected() {
            editor.notifications.post("warn", "MCP".into(), err);
        }
    }
    let generation = editor.project_manager.project.generation.wrapping_add(1);
    editor.project_manager.project = Project {
        root: Some(pb),
        name: Some(name.clone()),
        generation,
        file_index_dirty: true,
        ..Project::default()
    };
    editor.project_manager.current_project = Some(name.clone());
    editor
        .project_manager
        .projects
        .insert(name.clone(), editor.project_manager.project.clone());
    // Serve the new project's persisted index immediately: until the first
    // walk lands, symbol queries would otherwise answer from the outgoing
    // project's records (PM-06).
    editor.index.open_project(path);
    editor.project_manager.project.canonical_root = std::fs::canonicalize(path).ok();

    push_recent(editor, path);
    editor.events.emit_typed(
        keys::events::PROJECT_OPENED,
        crate::event::payload::ProjectOpenedPayload {
            root: path.to_string(),
            name,
        },
    );
    Ok(())
}

/// Move `path` to the front of the recent list (deduped, capped at 50)
/// and persist it, merging entries written by other windows.
pub fn push_recent(editor: &mut crate::state::Editor, path: &str) {
    let disk = crate::state::persist::load_recent_projects();
    editor.project_manager.recent_projects = crate::state::persist::merge_recent_projects(
        &disk,
        &editor.project_manager.recent_projects,
        Some(path),
    );
    crate::state::persist::save_recent_projects(&editor.project_manager.recent_projects);
}

/// Remove `path` from the recent list and persist, preserving entries
/// written by other windows.
pub fn remove_recent(editor: &mut crate::state::Editor, path: &str) {
    let disk = crate::state::persist::load_recent_projects();
    let mut merged = crate::state::persist::merge_recent_projects(
        &disk,
        &editor.project_manager.recent_projects,
        None,
    );
    merged.retain(|p| p != path);
    editor.project_manager.recent_projects = merged;
    crate::state::persist::save_recent_projects(&editor.project_manager.recent_projects);
}
