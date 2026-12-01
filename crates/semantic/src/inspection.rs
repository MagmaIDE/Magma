//! First-class Inspections framework: registry, severity profiles, and suppressions.

use std::collections::{HashMap, HashSet};

use crate::provider::{Diagnostic, DiagnosticSeverity};
use crate::snapshot::FileSnapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectionSeverity {
    Error,
    Warning,
    WeakWarning,
    Info,
    Disabled,
}

impl InspectionSeverity {
    pub fn to_diagnostic_severity(self) -> Option<DiagnosticSeverity> {
        match self {
            Self::Error => Some(DiagnosticSeverity::Error),
            Self::Warning => Some(DiagnosticSeverity::Warning),
            Self::WeakWarning | Self::Info => Some(DiagnosticSeverity::Info),
            Self::Disabled => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectionFinding {
    pub inspection_id: String,
    pub severity: InspectionSeverity,
    pub message: String,
    pub line: usize,
    pub column: usize,
    pub end_column: usize,
    pub quick_fix: Option<String>,
}

impl InspectionFinding {
    pub fn to_diagnostic(&self) -> Option<Diagnostic> {
        let severity = self.severity.to_diagnostic_severity()?;
        Some(Diagnostic {
            line: self.line,
            column: self.column,
            end_line: self.line,
            end_column: self.end_column,
            severity,
            message: format!("[{}] {}", self.inspection_id, self.message),
        })
    }
}

/// Pluggable local analysis rule evaluated against an immutable [`FileSnapshot`].
pub trait Inspection: Send + Sync {
    fn id(&self) -> &str;
    fn default_severity(&self) -> InspectionSeverity;
    /// Language IDs this inspection applies to; empty slice means all languages.
    fn languages(&self) -> &[&str] {
        &[]
    }
    fn check(&self, file: &FileSnapshot) -> Vec<InspectionFinding>;
}

/// Per-workspace severity overrides and (path, line, inspection_id) suppressions.
#[derive(Debug, Clone, Default)]
pub struct InspectionProfile {
    severities: HashMap<String, InspectionSeverity>,
    suppressions: HashSet<(String, usize, String)>,
}

impl InspectionProfile {
    pub fn set_severity(&mut self, inspection_id: impl Into<String>, severity: InspectionSeverity) {
        self.severities.insert(inspection_id.into(), severity);
    }

    pub fn effective_severity(
        &self,
        inspection_id: &str,
        default: InspectionSeverity,
    ) -> InspectionSeverity {
        self.severities
            .get(inspection_id)
            .copied()
            .unwrap_or(default)
    }

    pub fn suppress(
        &mut self,
        path: impl Into<String>,
        line: usize,
        inspection_id: impl Into<String>,
    ) {
        self.suppressions
            .insert((path.into(), line, inspection_id.into()));
    }

    pub fn is_suppressed(&self, path: &str, line: usize, inspection_id: &str) -> bool {
        self.suppressions
            .contains(&(path.to_string(), line, inspection_id.to_string()))
    }
}

/// Registry of active inspections evaluated against file snapshots.
#[derive(Default)]
pub struct InspectionRegistry {
    inspections: Vec<Box<dyn Inspection>>,
}

impl InspectionRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, inspection: Box<dyn Inspection>) {
        self.inspections.push(inspection);
    }

    pub fn len(&self) -> usize {
        self.inspections.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inspections.is_empty()
    }

    pub fn run(
        &self,
        file: &FileSnapshot,
        profile: &InspectionProfile,
    ) -> Vec<InspectionFinding> {
        let mut out = Vec::new();
        for insp in &self.inspections {
            let langs = insp.languages();
            if !langs.is_empty() && !langs.iter().any(|l| *l == file.language) {
                continue;
            }
            let severity = profile.effective_severity(insp.id(), insp.default_severity());
            if severity == InspectionSeverity::Disabled {
                continue;
            }
            for mut finding in insp.check(file) {
                if profile.is_suppressed(&file.path, finding.line, &finding.inspection_id) {
                    continue;
                }
                finding.severity = severity;
                out.push(finding);
            }
        }
        out
    }

    pub fn run_as_diagnostics(
        &self,
        file: &FileSnapshot,
        profile: &InspectionProfile,
    ) -> Vec<Diagnostic> {
        self.run(file, profile)
            .iter()
            .filter_map(InspectionFinding::to_diagnostic)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TodoInspection;

    impl Inspection for TodoInspection {
        fn id(&self) -> &str {
            "todo-comment"
        }

        fn default_severity(&self) -> InspectionSeverity {
            InspectionSeverity::Warning
        }

        fn check(&self, file: &FileSnapshot) -> Vec<InspectionFinding> {
            file.text
                .lines()
                .enumerate()
                .filter_map(|(idx, line)| {
                    let col = line.find("TODO")?;
                    Some(InspectionFinding {
                        inspection_id: self.id().to_string(),
                        severity: self.default_severity(),
                        message: "Unresolved TODO".into(),
                        line: idx + 1,
                        column: col,
                        end_column: col + 4,
                        quick_fix: None,
                    })
                })
                .collect()
        }
    }

    #[test]
    fn inspection_profile_overrides_severity_and_respects_suppressions() {
        let mut reg = InspectionRegistry::new();
        reg.register(Box::new(TodoInspection));

        let file = FileSnapshot::new("src/main.rs", 1, "rust", "// TODO: first\n// TODO: second");
        let mut profile = InspectionProfile::default();
        profile.set_severity("todo-comment", InspectionSeverity::Error);
        profile.suppress("src/main.rs", 1, "todo-comment");

        let diags = reg.run_as_diagnostics(&file, &profile);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].line, 2);
        assert_eq!(diags[0].severity, DiagnosticSeverity::Error);
        assert_eq!(diags[0].message, "[todo-comment] Unresolved TODO");

        profile.set_severity("todo-comment", InspectionSeverity::Disabled);
        assert!(reg.run(&file, &profile).is_empty());
    }
}
