//! Multi-pass background analysis daemon and IntelliJ-style Dumb/Smart indexing mode.

use crate::provider::{Diagnostic, Symbol};
use crate::snapshot::{AnalysisHost, CancellationToken, FactSource, FileSnapshot};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum IndexingState {
    #[default]
    Smart,
    Dumb {
        reason: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AnalysisPassKind {
    Syntax = 0,
    LocalInspections = 1,
    SemanticLsp = 2,
    CrossFile = 3,
}

#[derive(Debug, Clone, Default)]
pub struct PassOutput {
    pub diagnostics: Vec<Diagnostic>,
    pub symbols: Vec<Symbol>,
}

#[derive(Debug, Clone)]
pub enum PassOutcome {
    Completed(PassOutput),
    Cancelled,
}

pub trait AnalysisPass: Send + Sync {
    fn id(&self) -> &str;
    fn kind(&self) -> AnalysisPassKind;
    fn dumb_aware(&self) -> bool {
        true
    }
    fn run(&self, file: &FileSnapshot, token: &CancellationToken) -> PassOutcome;
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DaemonRunReport {
    pub completed: Vec<String>,
    pub deferred_dumb_mode: Vec<String>,
    pub cancelled: bool,
}

#[derive(Default)]
pub struct AnalysisDaemon {
    state: IndexingState,
    passes: Vec<Box<dyn AnalysisPass>>,
}

impl AnalysisDaemon {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_pass(&mut self, pass: Box<dyn AnalysisPass>) {
        self.passes.push(pass);
        self.passes.sort_by_key(|p| p.kind());
    }

    pub fn pass_count(&self) -> usize {
        self.passes.len()
    }

    pub fn state(&self) -> &IndexingState {
        &self.state
    }

    pub fn is_dumb(&self) -> bool {
        matches!(self.state, IndexingState::Dumb { .. })
    }

    pub fn enter_dumb_mode(&mut self, reason: impl Into<String>) {
        self.state = IndexingState::Dumb {
            reason: reason.into(),
        };
    }

    pub fn exit_dumb_mode(&mut self) {
        self.state = IndexingState::Smart;
    }

    /// Execute registered passes in tier order against `file`, honoring
    /// `Dumb` mode deferral and cooperative cancellation.
    pub fn run_for_file(
        &self,
        file: &FileSnapshot,
        host: &mut AnalysisHost,
    ) -> DaemonRunReport {
        let token = host.cancellation_token();
        let mut report = DaemonRunReport::default();

        for pass in &self.passes {
            if token.is_cancelled() {
                report.cancelled = true;
                break;
            }
            if self.is_dumb() && !pass.dumb_aware() {
                report.deferred_dumb_mode.push(pass.id().to_string());
                continue;
            }
            match pass.run(file, &token) {
                PassOutcome::Cancelled => {
                    report.cancelled = true;
                    break;
                }
                PassOutcome::Completed(out) => {
                    let source = match pass.kind() {
                        AnalysisPassKind::Syntax => FactSource::TreeSitter,
                        AnalysisPassKind::SemanticLsp => FactSource::Lsp(pass.id().to_string()),
                        AnalysisPassKind::LocalInspections | AnalysisPassKind::CrossFile => {
                            FactSource::Inspection(pass.id().to_string())
                        }
                    };
                    if !out.symbols.is_empty() {
                        host.publish_symbols(&file.path, file.revision, source.clone(), out.symbols);
                    }
                    host.publish_diagnostics(&file.path, file.revision, source, out.diagnostics);
                    report.completed.push(pass.id().to_string());
                }
            }
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::DiagnosticSeverity;
    use crate::snapshot::AnalysisSnapshot;

    struct SyntaxPass;
    impl AnalysisPass for SyntaxPass {
        fn id(&self) -> &str {
            "syntax"
        }
        fn kind(&self) -> AnalysisPassKind {
            AnalysisPassKind::Syntax
        }
        fn run(&self, _file: &FileSnapshot, token: &CancellationToken) -> PassOutcome {
            if token.is_cancelled() {
                return PassOutcome::Cancelled;
            }
            PassOutcome::Completed(PassOutput::default())
        }
    }

    struct CrossFilePass;
    impl AnalysisPass for CrossFilePass {
        fn id(&self) -> &str {
            "cross-file"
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
                    end_column: 5,
                    severity: DiagnosticSeverity::Warning,
                    message: "unused export".into(),
                }],
                symbols: vec![],
            })
        }
    }

    #[test]
    fn daemon_runs_in_tier_order_and_defers_smart_passes_in_dumb_mode() {
        let mut daemon = AnalysisDaemon::new();
        daemon.register_pass(Box::new(CrossFilePass));
        daemon.register_pass(Box::new(SyntaxPass));

        let mut host = AnalysisHost::new();
        let file = FileSnapshot::new("src/lib.rs", 1, "rust", "pub fn foo() {}");

        daemon.enter_dumb_mode("indexing workspace");
        let r1 = daemon.run_for_file(&file, &mut host);
        assert_eq!(r1.completed, vec!["syntax"]);
        assert_eq!(r1.deferred_dumb_mode, vec!["cross-file"]);
        assert!(host.snapshot().diagnostics("src/lib.rs").is_empty());

        daemon.exit_dumb_mode();
        let r2 = daemon.run_for_file(&file, &mut host);
        assert_eq!(r2.completed, vec!["syntax", "cross-file"]);
        assert!(r2.deferred_dumb_mode.is_empty());
        assert_eq!(host.snapshot().diagnostics("src/lib.rs").len(), 1);
    }
}
