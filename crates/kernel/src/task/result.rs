//! Structured task output model produced by plugin parsers (or the generic
//! fallback when no plugin claims a task).

use std::path::Path;

use crate::semantic::provider::DiagnosticSeverity;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskOutcome {
    Running,
    Success,
    Warning,
    Failed,
}

impl TaskOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskOutcome::Running => "running",
            TaskOutcome::Success => "success",
            TaskOutcome::Warning => "warning",
            TaskOutcome::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskItemKind {
    Error,
    Warning,
    TestPass,
    TestFail,
    TestSkip,
    Info,
}

impl TaskItemKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskItemKind::Error => "error",
            TaskItemKind::Warning => "warning",
            TaskItemKind::TestPass => "test-pass",
            TaskItemKind::TestFail => "test-fail",
            TaskItemKind::TestSkip => "test-skip",
            TaskItemKind::Info => "info",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskResultItem {
    pub kind: TaskItemKind,
    pub title: String,
    pub subtitle: String,
    pub path: Option<String>,
    pub line: Option<usize>,
    pub details: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskResult {
    pub task_id: u64,
    pub task_name: String,
    pub command: String,
    pub outcome: TaskOutcome,
    pub kind: String,
    pub title: String,
    pub summary: String,
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    pub items: Vec<TaskResultItem>,
    pub raw_output: String,
}

pub const MAX_TASK_HISTORY: usize = 30;

/// Bounded history of task runs shown as selectable tabs in the Task dock.
#[derive(Debug, Default)]
pub struct TaskHistory {
    pub runs: Vec<TaskResult>,
    pub active: Option<usize>,
}

impl TaskHistory {
    pub fn active_run(&self) -> Option<&TaskResult> {
        self.active.and_then(|i| self.runs.get(i))
    }

    pub fn push_stream_line(
        &mut self,
        task_id: u64,
        task_name: &str,
        task_cmd: &str,
        line: &str,
        max_bytes: usize,
    ) {
        if let Some(pos) = self
            .runs
            .iter()
            .rposition(|r| r.task_id == task_id && r.outcome == TaskOutcome::Running)
        {
            let run = &mut self.runs[pos];
            run.raw_output.push_str(line);
            clamp_tail(&mut run.raw_output, max_bytes);
            return;
        }
        if self.runs.len() >= MAX_TASK_HISTORY {
            self.runs.remove(0);
        }
        let mut raw = line.to_string();
        clamp_tail(&mut raw, max_bytes);
        self.runs.push(TaskResult {
            task_id,
            task_name: task_name.to_string(),
            command: task_cmd.to_string(),
            outcome: TaskOutcome::Running,
            kind: "task".to_string(),
            title: format!("Running {task_name}…"),
            summary: String::new(),
            exit_code: None,
            duration_ms: 0,
            items: Vec::new(),
            raw_output: raw,
        });
        self.active = Some(self.runs.len() - 1);
    }

    pub fn record_completed(&mut self, task_id: u64, mut result: TaskResult) {
        result.task_id = task_id;
        if let Some(pos) = self
            .runs
            .iter()
            .rposition(|r| r.task_id == task_id && r.outcome == TaskOutcome::Running)
        {
            self.runs[pos] = result;
            self.active = Some(pos);
            return;
        }
        if self.runs.len() >= MAX_TASK_HISTORY {
            self.runs.remove(0);
        }
        self.runs.push(result);
        self.active = Some(self.runs.len() - 1);
    }

    pub fn select(&mut self, index: usize) -> bool {
        if index < self.runs.len() {
            self.active = Some(index);
            true
        } else {
            false
        }
    }

    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.runs.len() {
            return false;
        }
        self.runs.remove(index);
        self.active = if self.runs.is_empty() {
            None
        } else {
            match self.active {
                Some(a) if a > index => Some(a - 1),
                Some(a) if a == index => Some(index.min(self.runs.len() - 1)),
                Some(a) => Some(a.min(self.runs.len() - 1)),
                None => Some(self.runs.len() - 1),
            }
        };
        true
    }

    pub fn clear(&mut self) {
        self.runs.clear();
        self.active = None;
    }
}

fn clamp_tail(output: &mut String, max_bytes: usize) {
    if output.len() <= max_bytes {
        return;
    }
    let mut cut = output.len() - max_bytes;
    while !output.is_char_boundary(cut) {
        cut += 1;
    }
    if let Some(nl) = output[cut..].find('\n') {
        cut += nl + 1;
    }
    output.drain(0..cut);
}

/// Input passed to registered plugin task-output parsers.
#[derive(Debug, Clone)]
pub struct TaskParseInput {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u64,
    pub cwd: Option<String>,
}

pub fn format_duration(duration_ms: u64) -> String {
    if duration_ms < 1000 {
        format!("{duration_ms}ms")
    } else if duration_ms < 60_000 {
        format!("{:.2}s", duration_ms as f64 / 1000.0)
    } else {
        let secs = duration_ms / 1000;
        format!("{}m {}s", secs / 60, secs % 60)
    }
}

/// Normalize relative item paths against the task working directory.
pub fn resolve_item_paths(result: &mut TaskResult, cwd: Option<&Path>) {
    let Some(root) = cwd else { return };
    for item in &mut result.items {
        if let Some(ref mut p) = item.path
            && !p.is_empty()
            && !Path::new(p.as_str()).is_absolute()
        {
            *p = root.join(p.as_str()).to_string_lossy().into_owned();
        }
    }
}

/// Generic fallback parser when no plugin parser matches the task.
pub fn fallback_parse(input: &TaskParseInput, cwd: &Path) -> TaskResult {
    let combined = format!("{}{}", input.stdout, input.stderr);
    let findings = super::diag_parse::parse_tool_output(&input.command, &combined, cwd);

    let mut items: Vec<TaskResultItem> = findings
        .into_iter()
        .map(|f| {
            let kind = match f.diag.severity {
                DiagnosticSeverity::Error => TaskItemKind::Error,
                DiagnosticSeverity::Warning => TaskItemKind::Warning,
                _ => TaskItemKind::Info,
            };
            TaskResultItem {
                kind,
                title: f.diag.message.trim().to_string(),
                subtitle: String::new(),
                path: Some(f.path),
                line: Some(f.diag.line + 1),
                details: String::new(),
            }
        })
        .collect();

    let dur = format_duration(input.duration_ms);
    let label = if input.name.is_empty() {
        "Task"
    } else {
        input.name.as_str()
    };

    if input.exit_code == 0 {
        let warn_count = items
            .iter()
            .filter(|i| i.kind == TaskItemKind::Warning)
            .count();
        let summary = if warn_count > 0 {
            format!(
                "{warn_count} {} · {dur}",
                if warn_count == 1 {
                    "warning"
                } else {
                    "warnings"
                }
            )
        } else {
            dur
        };
        return TaskResult {
            task_id: 0,
            task_name: input.name.clone(),
            command: full_command(&input.command, &input.args),
            outcome: TaskOutcome::Success,
            kind: "task".to_string(),
            title: format!("{label} succeeded"),
            summary,
            exit_code: Some(0),
            duration_ms: input.duration_ms,
            items,
            raw_output: combined,
        };
    }

    if items.is_empty() {
        let source = if !input.stderr.trim().is_empty() {
            input.stderr.trim()
        } else {
            input.stdout.trim()
        };
        if let Some(first_line) = source.lines().find(|l| !l.trim().is_empty()) {
            let details = if source.lines().count() > 1 {
                source.to_string()
            } else {
                String::new()
            };
            items.push(TaskResultItem {
                kind: TaskItemKind::Error,
                title: first_line.trim().to_string(),
                subtitle: format!("exit {}", input.exit_code),
                path: None,
                line: None,
                details,
            });
        }
    }

    let err_count = items
        .iter()
        .filter(|i| matches!(i.kind, TaskItemKind::Error | TaskItemKind::TestFail))
        .count();
    let summary = if err_count > 0 {
        format!(
            "{err_count} {} · {dur}",
            if err_count == 1 { "error" } else { "errors" }
        )
    } else {
        format!("Exited with code {} · {dur}", input.exit_code)
    };

    TaskResult {
        task_id: 0,
        task_name: input.name.clone(),
        command: full_command(&input.command, &input.args),
        outcome: TaskOutcome::Failed,
        kind: "task".to_string(),
        title: format!("{label} failed"),
        summary,
        exit_code: Some(input.exit_code),
        duration_ms: input.duration_ms,
        items,
        raw_output: combined,
    }
}

pub fn full_command(command: &str, args: &[String]) -> String {
    if args.is_empty() {
        command.to_string()
    } else {
        format!("{command} {}", args.join(" "))
    }
}
