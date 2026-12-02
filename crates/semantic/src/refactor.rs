//! Unified revision-checked multi-file refactoring plan.

use crate::snapshot::AnalysisSnapshot;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByteTextEdit {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEditPlan {
    pub path: String,
    pub expected_revision: Option<u64>,
    pub edits: Vec<ByteTextEdit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefactorPlan {
    pub title: String,
    pub files: Vec<FileEditPlan>,
}

impl RefactorPlan {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            files: Vec::new(),
        }
    }

    pub fn add_file_edits(
        &mut self,
        path: impl Into<String>,
        expected_revision: Option<u64>,
        edits: Vec<ByteTextEdit>,
    ) {
        self.files.push(FileEditPlan {
            path: path.into(),
            expected_revision,
            edits,
        });
    }

    /// Verify every file's expected revision still matches `snapshot`.
    pub fn validate(&self, snapshot: &dyn AnalysisSnapshot) -> Result<(), Vec<String>> {
        let mut conflicts = Vec::new();
        for f in &self.files {
            if let Some(expected) = f.expected_revision
                && let Some(actual) = snapshot.file_revision(&f.path)
                && actual != expected
            {
                conflicts.push(format!(
                    "{}: expected revision {expected}, found {actual}",
                    f.path
                ));
            }
        }
        if conflicts.is_empty() {
            Ok(())
        } else {
            Err(conflicts)
        }
    }
}

/// Apply non-overlapping byte-range edits to `text`, rejecting out-of-bounds
/// or overlapping ranges.
pub fn apply_byte_edits(text: &str, edits: &[ByteTextEdit]) -> Result<String, String> {
    let mut sorted: Vec<&ByteTextEdit> = edits.iter().collect();
    sorted.sort_by(|a, b| a.start.cmp(&b.start).then(a.end.cmp(&b.end)));

    for (i, edit) in sorted.iter().enumerate() {
        if edit.start > edit.end || edit.end > text.len() {
            return Err(format!(
                "edit range {}..{} out of bounds for len {}",
                edit.start,
                edit.end,
                text.len()
            ));
        }
        if !text.is_char_boundary(edit.start) || !text.is_char_boundary(edit.end) {
            return Err(format!(
                "edit range {}..{} is not on UTF-8 char boundaries",
                edit.start, edit.end
            ));
        }
        if i > 0 && edit.start < sorted[i - 1].end {
            return Err(format!(
                "overlapping edits: {}..{} and {}..{}",
                sorted[i - 1].start,
                sorted[i - 1].end,
                edit.start,
                edit.end
            ));
        }
    }

    let mut out = text.to_string();
    for edit in sorted.into_iter().rev() {
        out.replace_range(edit.start..edit.end, &edit.replacement);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::AnalysisHost;

    #[test]
    fn refactor_plan_detects_revision_conflicts_and_applies_clean_edits() {
        let mut host = AnalysisHost::new();
        host.set_file_revision("src/lib.rs", 3);

        let mut plan = RefactorPlan::new("Rename foo -> bar");
        plan.add_file_edits(
            "src/lib.rs",
            Some(3),
            vec![
                ByteTextEdit {
                    start: 3,
                    end: 6,
                    replacement: "bar".into(),
                },
                ByteTextEdit {
                    start: 11,
                    end: 14,
                    replacement: "bar".into(),
                },
            ],
        );
        assert!(plan.validate(&host.snapshot()).is_ok());

        let result = apply_byte_edits("fn foo() { foo(); }", &plan.files[0].edits).unwrap();
        assert_eq!(result, "fn bar() { bar(); }");

        host.set_file_revision("src/lib.rs", 4);
        assert!(plan.validate(&host.snapshot()).is_err());
    }

    #[test]
    fn overlapping_edits_are_rejected() {
        let err = apply_byte_edits(
            "abcdef",
            &[
                ByteTextEdit {
                    start: 1,
                    end: 4,
                    replacement: "X".into(),
                },
                ByteTextEdit {
                    start: 3,
                    end: 5,
                    replacement: "Y".into(),
                },
            ],
        );
        assert!(err.is_err());
    }
}
