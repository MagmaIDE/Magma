//! Projection of `Editor::last_task_result` into the IntelliJ-style Output panel.

use std::path::Path;

use kernel::state::Editor;
use kernel::task::TaskItemKind;

use crate::{TaskResultRow, TaskRunTab};

pub struct OutputSummary {
    pub outcome: String,
    pub headline: String,
    pub summary: String,
    pub kind: String,
    pub runs: Vec<TaskRunTab>,
    pub items: Vec<TaskResultRow>,
}

pub fn output_summary(ed: &Editor) -> OutputSummary {
    let active_idx = ed.task_history.active;
    let runs: Vec<TaskRunTab> = ed
        .task_history
        .runs
        .iter()
        .enumerate()
        .map(|(i, run)| TaskRunTab {
            name: if run.task_name.is_empty() {
                run.title.as_str().into()
            } else {
                run.task_name.as_str().into()
            },
            outcome: run.outcome.as_str().into(),
            active: active_idx == Some(i),
        })
        .collect();

    let Some(res) = ed
        .task_history
        .active_run()
        .or(ed.last_task_result.as_ref())
    else {
        return OutputSummary {
            outcome: String::new(),
            headline: String::new(),
            summary: String::new(),
            kind: String::new(),
            runs,
            items: Vec::new(),
        };
    };
    let root = ed.project_manager.project.root.as_deref();
    let items = res
        .items
        .iter()
        .map(|item| {
            let badge = match item.kind {
                TaskItemKind::Error => "ERR",
                TaskItemKind::Warning => "WARN",
                TaskItemKind::TestPass => "PASS",
                TaskItemKind::TestFail => "FAIL",
                TaskItemKind::TestSkip => "SKIP",
                TaskItemKind::Info => "INFO",
            };
            let path = item.path.clone().unwrap_or_default();
            let line = item.line.unwrap_or(0) as i32;
            let location = if !path.is_empty() && line > 0 {
                format!("{}:{line}", display_rel(&path, root))
            } else if !path.is_empty() {
                display_rel(&path, root)
            } else {
                String::new()
            };
            TaskResultRow {
                kind: item.kind.as_str().into(),
                badge: badge.into(),
                title: item.title.as_str().into(),
                subtitle: item.subtitle.as_str().into(),
                location: location.into(),
                path: path.into(),
                line,
                details: item.details.as_str().into(),
            }
        })
        .collect();

    OutputSummary {
        outcome: res.outcome.as_str().into(),
        headline: res.title.clone(),
        summary: res.summary.clone(),
        kind: res.kind.clone(),
        runs,
        items,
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
