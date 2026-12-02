//! Bottom-dock projections: merged Problems list (LSP + build tools) and
//! structured, clickable Output rows.

use std::collections::HashSet;
use std::path::Path;

use kernel::state::Editor;
use kernel::task::diag_parse::{find_location_prefix, strip_ansi};
use kernel::text_engine::diagnostic::DiagnosticSeverity;

use crate::{OutputLine, ProblemRow};

pub fn output_title(ed: &Editor) -> String {
    if let Some(run) = ed.task_history.active_run() {
        return run.task_name.clone();
    }
    match &ed.last_task {
        Some((name, _)) => name.clone(),
        None => String::new(),
    }
}

pub fn problem_rows(ed: &Editor) -> Vec<ProblemRow> {
    let root = ed.project_manager.project.root.as_deref();
    let mut entries: Vec<(u8, String, usize, usize, DiagnosticSeverity, String)> = Vec::new();
    let mut seen: HashSet<(String, usize, String)> = HashSet::new();

    for (path, diags) in &ed.semantic.diagnostics {
        for d in diags {
            let line = d.line + 1;
            let col = d.column + 1;
            let msg = d.message.trim_end().to_string();
            if seen.insert((path.clone(), line, msg.clone())) {
                entries.push((
                    severity_rank(d.severity),
                    path.clone(),
                    line,
                    col,
                    d.severity,
                    msg,
                ));
            }
        }
    }

    for entry in &ed.quickfix_list {
        let msg = entry.message.trim_end().to_string();
        if seen.insert((entry.filename.clone(), entry.line, msg.clone())) {
            entries.push((
                severity_rank(entry.severity),
                entry.filename.clone(),
                entry.line,
                entry.col,
                entry.severity,
                msg,
            ));
        }
    }

    entries.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
    });

    entries
        .into_iter()
        .map(|(_, path, line, col, severity, message)| {
            let display_path = display_rel(&path, root);
            ProblemRow {
                severity: severity.as_str().into(),
                message: message.into(),
                location: format!("{display_path}:{line}:{col}").into(),
                path: path.into(),
                line: line as i32,
            }
        })
        .collect()
}

pub fn output_lines(ed: &Editor) -> Vec<OutputLine> {
    if let Some(run) = ed.task_history.active_run() {
        return format_output_text(&run.raw_output, ed.project_manager.project.root.as_deref());
    }
    let Some((_, text)) = &ed.last_task else {
        return Vec::new();
    };
    format_output_text(text, ed.project_manager.project.root.as_deref())
}

pub(crate) fn format_output_text(text: &str, root: Option<&Path>) -> Vec<OutputLine> {
    let mut rows = Vec::new();
    let mut pending_diag: Option<(&'static str, &'static str, String)> = None;

    for raw in text.lines() {
        let clean = strip_ansi(raw);
        let stripped = strip_cargo_pkg_prefix(clean.trim());
        let trimmed = stripped.trim();

        if let Some((kind, badge, msg)) = pending_diag.take() {
            if let Some((loc_path, line_no)) = extract_span_location(trimmed) {
                let resolved = resolve_path(&loc_path, root);
                let detail = format!("{}:{line_no}", display_rel(&resolved, root));
                rows.push(row(kind, badge, &msg, &detail, &resolved, line_no));
                continue;
            }
            if trimmed.is_empty() || trimmed == "|" {
                pending_diag = Some((kind, badge, msg));
                continue;
            }
            rows.push(row(kind, badge, &msg, "", "", 0));
        }

        if trimmed.is_empty() || trimmed == "|" {
            continue;
        }

        if let Some(cmd) = trimmed.strip_prefix("$ ") {
            rows.push(row("command", "CMD", cmd.trim(), "", "", 0));
            continue;
        }

        if is_cargo_warning_summary(trimmed) {
            rows.push(row("note", "INFO", trimmed, "", "", 0));
            continue;
        }

        if let Some((kind, badge, msg)) = parse_diag_header(trimmed) {
            pending_diag = Some((kind, badge, msg));
            continue;
        }

        if let Some(note) = parse_note_line(trimmed) {
            let (badge, body) = note;
            rows.push(row("note", badge, body, "", "", 0));
            continue;
        }

        if let Some((kind, badge, body)) = parse_test_line(trimmed) {
            rows.push(row(kind, badge, body, "", "", 0));
            continue;
        }

        if let Some((kind, badge, body)) = parse_build_step(trimmed) {
            rows.push(row(kind, badge, body, "", "", 0));
            continue;
        }

        if let Some((loc_path, line_no)) = extract_span_location(trimmed) {
            let resolved = resolve_path(&loc_path, root);
            let detail = format!("{}:{line_no}", display_rel(&resolved, root));
            let lower = trimmed.to_ascii_lowercase();
            let (kind, badge) = if lower.contains("panicked at") || lower.contains("error") {
                ("error", "ERR")
            } else if lower.contains("warning") {
                ("warning", "WARN")
            } else {
                ("plain", "LOC")
            };
            rows.push(row(kind, badge, trimmed, &detail, &resolved, line_no));
            continue;
        }

        if is_code_snippet(trimmed) {
            rows.push(row("code", "", stripped.trim_end(), "", "", 0));
            continue;
        }

        rows.push(row("plain", "", stripped.trim_end(), "", "", 0));
    }

    if let Some((kind, badge, msg)) = pending_diag {
        rows.push(row(kind, badge, &msg, "", "", 0));
    }

    rows
}

fn row(kind: &str, badge: &str, text: &str, detail: &str, path: &str, line: i32) -> OutputLine {
    OutputLine {
        kind: kind.into(),
        badge: badge.into(),
        text: text.into(),
        detail: detail.into(),
        path: path.into(),
        line,
    }
}

/// Strip Cargo's `warning: pkg@ver: ` build-script prefix so nested
/// compiler/Slint diagnostics and their `--> path:line:col` spans still pair.
fn strip_cargo_pkg_prefix(line: &str) -> &str {
    let Some(rest) = line.strip_prefix("warning: ") else {
        return line;
    };
    let Some((head, tail)) = rest.split_once(": ") else {
        return line;
    };
    if head.contains('@') && !head.contains(' ') {
        return tail;
    }
    line
}

fn extract_span_location(trimmed: &str) -> Option<(String, i32)> {
    if let Some((_, after)) = trimmed.split_once("--> ")
        && let Some(loc) = find_location_prefix(after)
    {
        return Some(loc);
    }
    find_location_prefix(trimmed)
}

fn is_cargo_warning_summary(trimmed: &str) -> bool {
    trimmed.starts_with("warning: `") && trimmed.contains("generated ")
}

fn parse_diag_header(trimmed: &str) -> Option<(&'static str, &'static str, String)> {
    for (prefix, kind, badge) in [("error", "error", "ERR"), ("warning", "warning", "WARN")] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            let after_code = rest
                .strip_prefix('[')
                .and_then(|r| r.find(']').map(|i| &r[i + 1..]))
                .unwrap_or(rest);
            if let Some(msg) = after_code.strip_prefix(": ") {
                return Some((kind, badge, msg.trim().to_string()));
            }
        }
    }
    None
}

fn parse_note_line(trimmed: &str) -> Option<(&'static str, &str)> {
    let s = trimmed.strip_prefix("= ").unwrap_or(trimmed);
    if let Some(rest) = s.strip_prefix("help: ") {
        return Some(("HELP", rest.trim()));
    }
    if let Some(rest) = s.strip_prefix("note: ") {
        return Some(("NOTE", rest.trim()));
    }
    None
}

fn parse_test_line(trimmed: &str) -> Option<(&'static str, &'static str, &str)> {
    if let Some(rest) = trimmed.strip_prefix("test result: ") {
        return if rest.starts_with("ok") {
            Some(("success", "OK", rest))
        } else {
            Some(("error", "FAIL", rest))
        };
    }
    if let Some(rest) = trimmed.strip_prefix("test ") {
        if let Some(name) = rest.strip_suffix(" ... ok") {
            return Some(("test-pass", "PASS", name.trim()));
        }
        if let Some(name) = rest.strip_suffix(" ... FAILED") {
            return Some(("test-fail", "FAIL", name.trim()));
        }
        if let Some(name) = rest.strip_suffix(" ... ignored") {
            return Some(("note", "SKIP", name.trim()));
        }
    }
    None
}

fn parse_build_step(trimmed: &str) -> Option<(&'static str, &'static str, &str)> {
    if trimmed.starts_with("Finished ") {
        return Some(("success", "DONE", trimmed));
    }
    for verb in [
        "Compiling ",
        "Checking ",
        "Building ",
        "Running ",
        "Blocking ",
        "Fresh ",
    ] {
        if trimmed.starts_with(verb) {
            return Some(("section", "STEP", trimmed));
        }
    }
    None
}

fn is_code_snippet(trimmed: &str) -> bool {
    if trimmed.starts_with("| ") || trimmed.starts_with("^^^") || trimmed.starts_with("---") {
        return true;
    }
    if let Some((left, _)) = trimmed.split_once(" | ") {
        return !left.is_empty() && left.chars().all(|c| c.is_ascii_digit());
    }
    false
}

fn severity_rank(s: DiagnosticSeverity) -> u8 {
    match s {
        DiagnosticSeverity::Error => 0,
        DiagnosticSeverity::Warning => 1,
        DiagnosticSeverity::Info => 2,
        DiagnosticSeverity::Hint => 3,
    }
}

fn resolve_path(path: &str, root: Option<&Path>) -> String {
    let p = Path::new(path);
    if p.is_absolute() {
        return path.to_string();
    }
    match root {
        Some(r) => r.join(p).to_string_lossy().into_owned(),
        None => path.to_string(),
    }
}

fn display_rel(path: &str, root: Option<&Path>) -> String {
    if let Some(r) = root
        && let Ok(rel) = Path::new(path).strip_prefix(r)
    {
        return rel.to_string_lossy().into_owned();
    }
    path.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernel::semantic::provider::Diagnostic;
    use kernel::task::QuickfixEntry;
    use std::path::PathBuf;

    #[test]
    fn problem_rows_include_lsp_warnings_and_dedupe_quickfix() {
        let mut ed = Editor::new(Box::new(kernel::storage::DiskFileSystem::new()));
        ed.project_manager.project.root = Some(PathBuf::from("/proj"));
        ed.semantic.update_diagnostics(
            "/proj/src/lib.rs",
            vec![
                Diagnostic {
                    message: "unused variable `x`".into(),
                    severity: DiagnosticSeverity::Warning,
                    line: 9,
                    column: 4,
                    end_line: 9,
                    end_column: 5,
                },
                Diagnostic {
                    message: "mismatched types".into(),
                    severity: DiagnosticSeverity::Error,
                    line: 2,
                    column: 0,
                    end_line: 2,
                    end_column: 5,
                },
            ],
        );
        // Same warning from cargo build should be deduped, new one kept.
        ed.quickfix_list = vec![
            QuickfixEntry {
                filename: "/proj/src/lib.rs".into(),
                line: 10,
                col: 5,
                message: "unused variable `x`".into(),
                severity: DiagnosticSeverity::Warning,
            },
            QuickfixEntry {
                filename: "/proj/src/main.rs".into(),
                line: 4,
                col: 1,
                message: "dead code".into(),
                severity: DiagnosticSeverity::Warning,
            },
        ];

        let rows = problem_rows(&ed);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].severity.as_str(), "error");
        assert_eq!(rows[0].location.as_str(), "src/lib.rs:3:1");
        assert_eq!(rows[0].path.as_str(), "/proj/src/lib.rs");
        assert_eq!(rows[1].severity.as_str(), "warning");
        assert_eq!(rows[1].location.as_str(), "src/lib.rs:10:5");
        assert_eq!(rows[2].location.as_str(), "src/main.rs:4:1");
    }

    #[test]
    fn format_output_pairs_compiler_diagnostics_and_strips_ansi() {
        let raw = "\
$ cargo check --all-targets
   Compiling app v0.1.0 (/proj)
\x1b[1m\x1b[33mwarning\x1b[0m: unused variable: `x`
 \x1b[1m\x1b[94m--> \x1b[0msrc/main.rs:12:9
  |
12 |     let x = 1;
  |         ^ help: prefix with `_`
test foo::bar ... ok
Finished `dev` profile in 0.4s
";
        let rows = format_output_text(raw, Some(Path::new("/proj")));
        assert_eq!(rows[0].kind.as_str(), "command");
        assert_eq!(rows[0].badge.as_str(), "CMD");
        assert_eq!(rows[1].kind.as_str(), "section");
        assert_eq!(rows[2].kind.as_str(), "warning");
        assert_eq!(rows[2].badge.as_str(), "WARN");
        assert_eq!(rows[2].text.as_str(), "unused variable: `x`");
        assert_eq!(rows[2].detail.as_str(), "src/main.rs:12");
        assert_eq!(rows[2].path.as_str(), "/proj/src/main.rs");
        assert_eq!(rows[2].line, 12);
        assert!(
            rows.iter()
                .any(|r| r.kind == "test-pass" && r.text == "foo::bar")
        );
        assert!(
            rows.iter()
                .any(|r| r.kind == "success" && r.badge == "DONE")
        );
    }

    #[test]
    fn build_script_prefixed_warnings_pair_with_clickable_span() {
        let raw = "\
warning: ui@0.1.0: warning: Component is neither used nor exported
warning: ui@0.1.0:    --> /proj/ui/foo.slint:42:1
warning: `magma` (lib) generated 1 warning
";
        let rows = format_output_text(raw, Some(Path::new("/proj")));
        assert_eq!(rows[0].kind.as_str(), "warning");
        assert_eq!(
            rows[0].text.as_str(),
            "Component is neither used nor exported"
        );
        assert_eq!(rows[0].path.as_str(), "/proj/ui/foo.slint");
        assert_eq!(rows[0].line, 42);
        assert_eq!(rows[0].detail.as_str(), "ui/foo.slint:42");
        assert_eq!(rows[1].kind.as_str(), "note");
    }
}
