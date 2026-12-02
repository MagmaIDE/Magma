//! Integration tests for `AnalysisDaemon`, Dumb/Smart Mode, and `AnalysisService`.

use kernel::semantic::analysis_service::AnalysisService;
use kernel::semantic::{
    AnalysisPass, AnalysisPassKind, AnalysisSnapshot, CancellationToken, Diagnostic,
    DiagnosticSeverity, FileSnapshot, PassOutcome, PassOutput,
};
use kernel::state::Editor;
use kernel::storage::DiskFileSystem;

struct LocalTodoPass;
impl AnalysisPass for LocalTodoPass {
    fn id(&self) -> &str {
        "local-todo"
    }
    fn kind(&self) -> AnalysisPassKind {
        AnalysisPassKind::LocalInspections
    }
    fn run(&self, file: &FileSnapshot, token: &CancellationToken) -> PassOutcome {
        if token.is_cancelled() {
            return PassOutcome::Cancelled;
        }
        let diags = file
            .text
            .lines()
            .enumerate()
            .filter_map(|(i, line)| {
                let col = line.find("TODO")?;
                Some(Diagnostic {
                    line: i,
                    column: col,
                    end_line: i,
                    end_column: col + 4,
                    severity: DiagnosticSeverity::Info,
                    message: "TODO item".into(),
                })
            })
            .collect();
        PassOutcome::Completed(PassOutput {
            diagnostics: diags,
            symbols: vec![],
        })
    }
}

struct SmartOnlyPass;
impl AnalysisPass for SmartOnlyPass {
    fn id(&self) -> &str {
        "smart-unused"
    }
    fn kind(&self) -> AnalysisPassKind {
        AnalysisPassKind::CrossFile
    }
    fn dumb_aware(&self) -> bool {
        false
    }
    fn run(&self, _file: &FileSnapshot, token: &CancellationToken) -> PassOutcome {
        if token.is_cancelled() {
            return PassOutcome::Cancelled;
        }
        PassOutcome::Completed(PassOutput {
            diagnostics: vec![Diagnostic {
                line: 0,
                column: 0,
                end_line: 0,
                end_column: 2,
                severity: DiagnosticSeverity::Warning,
                message: "unused symbol".into(),
            }],
            symbols: vec![],
        })
    }
}

#[test]
fn analysis_service_daemon_respects_dumb_mode_and_publishes_to_snapshot() {
    let mut ed = Editor::new(Box::new(DiskFileSystem));
    let key = ed.create_buffer_from_str("demo.rs", "// TODO: ship it\nfn main() {}");
    ed.buffers.get(key).unwrap().lock().unwrap().path = Some("/repo/src/demo.rs".into());

    {
        let svc = AnalysisService::for_editor(&mut ed);
        svc.daemon.register_pass(Box::new(SmartOnlyPass));
        svc.daemon.register_pass(Box::new(LocalTodoPass));
    }

    AnalysisService::set_dumb_mode(&mut ed, true, "initial index");
    assert!(AnalysisService::is_dumb_mode(&mut ed));
    let r1 = AnalysisService::run_daemon_for_buffer(&mut ed, key);
    assert_eq!(r1.completed, vec!["local-todo"]);
    assert_eq!(r1.deferred_dumb_mode, vec!["smart-unused"]);
    assert_eq!(
        AnalysisService::snapshot(&mut ed)
            .diagnostics("/repo/src/demo.rs")
            .len(),
        1
    );

    AnalysisService::set_dumb_mode(&mut ed, false, "");
    assert!(!AnalysisService::is_dumb_mode(&mut ed));
    let r2 = AnalysisService::run_daemon_for_buffer(&mut ed, key);
    assert_eq!(r2.completed, vec!["local-todo", "smart-unused"]);
    assert!(r2.deferred_dumb_mode.is_empty());
    assert_eq!(
        AnalysisService::snapshot(&mut ed)
            .diagnostics("/repo/src/demo.rs")
            .len(),
        2
    );
}
