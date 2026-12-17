//! Profiler and code coverage built-in commands.

use crate::command::args::{ArgSpec, ArgType};
use crate::state::{Editor, MessageKind};

pub(super) fn register(editor: &mut Editor) {
    let cmds = &mut editor.commands;

    cmds.register_fn(
        "coverage-load",
        "Load an LCOV (.info/.lcov) or llvm-cov (.json) coverage report and enable gutter overlay",
        vec![ArgSpec::new("path", ArgType::Path)],
        |editor, args| {
            let path = args
                .get("path")
                .and_then(|a| a.as_string())
                .ok_or("path required")?;
            let raw = std::fs::read_to_string(path)
                .map_err(|e| format!("failed to read coverage file {path}: {e}"))?;
            let report = if raw.trim_start().starts_with('{') {
                profiler::CoverageReport::parse_llvm_cov_json(&raw)?
            } else {
                profiler::CoverageReport::parse_lcov(&raw)
            };
            let (cov, tot, pct) = report.overall_summary();
            editor.profiler.coverage = report;
            editor.profiler.show_coverage_gutter = true;
            editor.frame_dirty = true;
            editor.show_message(
                MessageKind::Info,
                format!("coverage loaded: {cov}/{tot} lines ({pct:.1}%)"),
            );
            Ok(())
        },
    );

    cmds.register_fn(
        "coverage-clear",
        "Clear loaded code coverage data and hide the coverage gutter overlay",
        vec![],
        |editor, _| {
            editor.profiler.coverage.clear();
            editor.profiler.show_coverage_gutter = false;
            editor.frame_dirty = true;
            editor.show_message(MessageKind::Info, "coverage cleared");
            Ok(())
        },
    );

    cmds.register_fn(
        "coverage-report",
        "Open a summary buffer of loaded code coverage across files",
        vec![],
        |editor, _| {
            let text = editor.profiler.coverage.render_text_report();
            editor.create_buffer_from_str("*coverage-report*", &text);
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "profile-load",
        "Load a folded-stack CPU/memory profile and open a hotspot flamegraph report",
        vec![ArgSpec::new("path", ArgType::Path)],
        |editor, args| {
            let path = args
                .get("path")
                .and_then(|a| a.as_string())
                .ok_or("path required")?;
            let raw = std::fs::read_to_string(path)
                .map_err(|e| format!("failed to read profile file {path}: {e}"))?;
            let report = profiler::ProfileReport::parse_folded_stacks(path, &raw);
            let text = report.render_text_report(30);
            let samples = report.total_samples;
            editor.profiler.last_profile = Some(report);
            editor.create_buffer_from_str("*profile-report*", &text);
            editor.frame_dirty = true;
            editor.show_message(
                MessageKind::Info,
                format!("profile loaded ({samples} samples)"),
            );
            Ok(())
        },
    );
}
