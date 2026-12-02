//! Data-driven panel sync registry for `slint-shell`.
//!
//! Replaces hand-wired per-panel blocks in `sync::refresh` with a declarative
//! table of `(id, sync_fn)` entries so adding a new panel is a single
//! registration rather than editing the central refresh function.

use crate::{AppState, AppWindow};

pub(crate) type PanelSyncFn = fn(&AppWindow, &mut AppState);

pub(crate) struct PanelSyncEntry {
    pub id: &'static str,
    pub sync: PanelSyncFn,
}

pub(crate) struct PanelSyncRegistry {
    entries: Vec<PanelSyncEntry>,
}

impl PanelSyncRegistry {
    pub(crate) fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub(crate) fn register(&mut self, id: &'static str, sync: PanelSyncFn) {
        if let Some(existing) = self.entries.iter_mut().find(|e| e.id == id) {
            existing.sync = sync;
        } else {
            self.entries.push(PanelSyncEntry { id, sync });
        }
    }

    pub(crate) fn sync_all(&self, app: &AppWindow, state: &mut AppState) {
        for entry in &self.entries {
            (entry.sync)(app, state);
        }
    }

    #[cfg(test)]
    pub(crate) fn panel_ids(&self) -> Vec<&'static str> {
        self.entries.iter().map(|e| e.id).collect()
    }
}

pub(crate) fn default_panel_registry() -> PanelSyncRegistry {
    let mut reg = PanelSyncRegistry::new();
    reg.register("agent", super::agent::sync);
    reg.register("build-tools", super::build_tools::sync);
    reg.register("containers", super::containers::sync);
    reg.register("run-config", super::run_config::sync);
    reg.register("debug", super::tool_windows::sync_debug);
    reg.register("db", super::db::sync);
    reg.register("preview", super::preview::sync);
    reg.register("new-project", super::new_project::sync);
    reg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_dedupes_by_id_and_preserves_order() {
        fn noop(_: &AppWindow, _: &mut AppState) {}
        let mut reg = PanelSyncRegistry::new();
        reg.register("a", noop);
        reg.register("b", noop);
        reg.register("a", noop);
        assert_eq!(reg.panel_ids(), vec!["a", "b"]);
    }
}
