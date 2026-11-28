//! Project-level checks that do not need an editor: language detection from
//! marker files, content-aware framework detection, dynamic target & monorepo
//! discovery, `.gitignore` matching for the project walk, and toolchain
//! binary discovery.
//!
//! `Project`, `ProjectManager`, and the workspace walk itself live in the
//! editor — they hold state and run Janet handlers.

pub mod detect;
pub mod event;
pub mod framework;
pub mod gitignore;
pub mod targets;
pub mod toolchain;

pub use event::Event;
