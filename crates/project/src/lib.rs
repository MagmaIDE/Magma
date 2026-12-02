//! Project-level checks that do not need an editor: language detection from
//! marker files, content-aware framework detection, dynamic target & monorepo
//! discovery, `.gitignore` matching for the project walk, and toolchain
//! binary discovery.
//!
//! `Project`, `ProjectManager`, and the workspace walk itself live in the
//! editor — they hold state and run Janet handlers.

pub mod build_model;
pub mod detect;
pub mod event;
pub mod framework;
pub mod gitignore;
pub mod importer;
pub mod scope;
pub mod targets;
pub mod toolchain;
pub mod vfs;
pub mod workspace_model;

pub use event::Event;
pub use build_model::{
    BuildDiagnostic, CargoBuildModel, CargoPackage, CargoTarget, CargoTargetKind,
    parse_cargo_json_diagnostic,
};
pub use importer::{DefaultProjectImporter, ProjectImporter};
pub use scope::SearchScope;
pub use vfs::{FileId, FileMeta, Vfs, VfsChange};
pub use workspace_model::{
    ContentRoot, DepScope, DepTarget, Facet, LibraryEntity, LibraryId, ModuleDep, ModuleEntity,
    ModuleId, RootKind, ToolchainEntity, ToolchainId, WorkspaceDiff, WorkspaceModel,
    WorkspaceSnapshot,
};
