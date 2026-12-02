//! Kernel-side AnalysisService stored in `Editor::services` (`ServiceRegistry`).
//!
//! Connects live buffers, LSP handlers, and local inspections to the revisioned
//! [`AnalysisHost`] without adding another field to `Editor`.

use std::sync::Arc;

use semantic::{
    AnalysisDaemon, AnalysisHost, DaemonRunReport, Diagnostic, FactSource, FileSnapshot,
    InspectionProfile, InspectionRegistry, ModuleLspRouter, SemanticRoute, WorkspaceSnapshot,
};

use crate::state::Editor;

#[derive(Default)]
pub struct AnalysisService {
    pub host: AnalysisHost,
    pub inspections: InspectionRegistry,
    pub profile: InspectionProfile,
    pub daemon: AnalysisDaemon,
    pub router: ModuleLspRouter,
}

impl AnalysisService {
    pub fn for_editor(ed: &mut Editor) -> &mut Self {
        ed.services.get_or_default::<Self>()
    }

    pub fn snapshot(ed: &mut Editor) -> WorkspaceSnapshot {
        Self::for_editor(ed).host.snapshot()
    }

    pub fn set_dumb_mode(ed: &mut Editor, dumb: bool, reason: &str) {
        let svc = Self::for_editor(ed);
        if dumb {
            svc.daemon.enter_dumb_mode(reason);
        } else {
            svc.daemon.exit_dumb_mode();
        }
    }

    pub fn is_dumb_mode(ed: &mut Editor) -> bool {
        Self::for_editor(ed).daemon.is_dumb()
    }

    pub fn sync_router_from_workspace(ed: &mut Editor) {
        let ws = ed.project_manager.project.workspace_model.snapshot();
        let mods = ws
            .modules
            .iter()
            .map(|m| (m.name.clone(), m.root.clone(), m.language.clone()))
            .collect();
        Self::for_editor(ed).router.set_modules(mods);
    }

    pub fn route_lsp(ed: &mut Editor, path: &str, language_id: &str) -> SemanticRoute {
        Self::sync_router_from_workspace(ed);
        Self::for_editor(ed)
            .router
            .route(std::path::Path::new(path), language_id)
    }

    pub fn run_daemon_for_buffer(ed: &mut Editor, buf_key: usize) -> DaemonRunReport {
        let Some(arc) = ed.buffers.get(buf_key).cloned() else {
            return DaemonRunReport::default();
        };
        let (path, rev, lang, text) = {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            let path = buf
                .path
                .clone()
                .unwrap_or_else(|| format!("buffer://{buf_key}"));
            let rev = buf.revision();
            let lang = buf.major_mode.name().to_string();
            let text: Arc<str> = Arc::from(buf.slice(0, buf.len()));
            (path, rev, lang, text)
        };
        let snap = FileSnapshot::new(path, rev, lang, text);
        let svc = Self::for_editor(ed);
        svc.daemon.run_for_file(&snap, &mut svc.host)
    }

    pub fn publish_lsp_diagnostics(
        ed: &mut Editor,
        path: &str,
        revision: u64,
        server: &str,
        diagnostics: Vec<Diagnostic>,
    ) -> bool {
        Self::for_editor(ed).host.publish_diagnostics(
            path,
            revision,
            FactSource::Lsp(server.to_string()),
            diagnostics,
        )
    }

    /// Snapshot `buf_key`, run registered local inspections respecting the
    /// active profile and suppressions, and publish results to `AnalysisHost`.
    pub fn run_inspections_for_buffer(ed: &mut Editor, buf_key: usize) -> Vec<Diagnostic> {
        let Some(arc) = ed.buffers.get(buf_key).cloned() else {
            return Vec::new();
        };
        let (path, rev, lang, text) = {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            let path = buf
                .path
                .clone()
                .unwrap_or_else(|| format!("buffer://{buf_key}"));
            let rev = buf.revision();
            let lang = buf.major_mode.name().to_string();
            let text: Arc<str> = Arc::from(buf.slice(0, buf.len()));
            (path, rev, lang, text)
        };
        let snap = FileSnapshot::new(path.clone(), rev, lang, text);
        let svc = Self::for_editor(ed);
        let diags = svc.inspections.run_as_diagnostics(&snap, &svc.profile);
        svc.host.publish_diagnostics(
            &path,
            rev,
            FactSource::Inspection("local".into()),
            diags.clone(),
        );
        diags
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::DiskFileSystem;
    use semantic::{AnalysisSnapshot, Inspection, InspectionFinding, InspectionSeverity};

    struct FixmeCheck;

    impl Inspection for FixmeCheck {
        fn id(&self) -> &str {
            "fixme"
        }
        fn default_severity(&self) -> InspectionSeverity {
            InspectionSeverity::Warning
        }
        fn check(&self, file: &FileSnapshot) -> Vec<InspectionFinding> {
            file.text
                .lines()
                .enumerate()
                .filter_map(|(i, line)| {
                    let col = line.find("FIXME")?;
                    Some(InspectionFinding {
                        inspection_id: self.id().to_string(),
                        severity: self.default_severity(),
                        message: "Found FIXME".into(),
                        line: i + 1,
                        column: col,
                        end_column: col + 5,
                        quick_fix: None,
                    })
                })
                .collect()
        }
    }

    #[test]
    fn analysis_service_runs_inspections_and_publishes_to_snapshot() {
        let mut ed = Editor::new(Box::new(DiskFileSystem));
        let key = ed.create_buffer_from_str("demo.rs", "// FIXME: clean up\nfn ok() {}");
        ed.buffers.get(key).unwrap().lock().unwrap().path = Some("/repo/demo.rs".into());

        AnalysisService::for_editor(&mut ed)
            .inspections
            .register(Box::new(FixmeCheck));

        let diags = AnalysisService::run_inspections_for_buffer(&mut ed, key);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].line, 1);

        let snap = AnalysisService::snapshot(&mut ed);
        assert_eq!(snap.diagnostics("/repo/demo.rs").len(), 1);
    }
}
