//! Build Tools right-dock projection: all detected toolchains in the open
//! project, their ordered lifecycle phases, and live task status.

use kernel::task::TaskStatus;

use crate::{AppState, AppWindow, BuildToolRow};

pub(super) fn sync(app: &AppWindow, state: &mut AppState) {
    app.set_build_open(state.build_open);

    let ed = &state.editor;
    let running_name = ed
        .task_scheduler
        .tasks
        .values()
        .find(|t| t.status == TaskStatus::Running)
        .map(|t| t.name.clone());

    let Some(root) = ed.project_manager.project.root.as_deref() else {
        state
            .m_build_rows
            .set(Vec::new(), |m| app.set_build_rows(m));
        app.set_build_running(false);
        app.set_build_status("no project".into());
        return;
    };

    let detected = ed.toolchains.detect_all(root);
    let mut rows = Vec::new();
    for tc in &detected {
        let tool_key = format!("tool:{}", tc.id);
        let expanded = !state.build_collapsed.contains(&tc.id);
        let title = tool_title(&tc.id, &tc.language);
        rows.push(BuildToolRow {
            key: tool_key.into(),
            depth: 0,
            kind: "tool".into(),
            label: title.into(),
            detail: tc.id.clone().into(),
            status: "".into(),
            expanded,
            debuggable: false,
            saved: false,
        });
        if !expanded {
            continue;
        }
        for (name, action) in tc.ordered_actions() {
            let scoped_name = format!("{}:{}", tc.id, name);
            let status = ed
                .task_scheduler
                .tasks
                .values()
                .find(|t| t.name == name || t.name == scoped_name)
                .map(|t| match t.status {
                    TaskStatus::Running => "running",
                    TaskStatus::Completed => "ok",
                    TaskStatus::Failed(_) => "failed",
                    _ => "",
                })
                .unwrap_or("");
            let saved = ed
                .project_manager
                .run_configs
                .named(name)
                .is_some_and(|c| c.command == action.program && c.args == action.args)
                || ed.project_manager.run_configs.named(&scoped_name).is_some();
            let detail = if action.args.is_empty() {
                action.program.clone()
            } else {
                format!("{} {}", action.program, action.args.join(" "))
            };
            rows.push(BuildToolRow {
                key: format!("action:{}:{}", tc.id, name).into(),
                depth: 1,
                kind: "action".into(),
                label: name.into(),
                detail: detail.into(),
                status: status.into(),
                expanded: false,
                debuggable: action.debuggable,
                saved,
            });
        }
    }

    let discovered = kernel::project::targets::discover_targets(root);
    if !discovered.is_empty() {
        let expanded = !state.build_collapsed.contains("discovered.targets");
        rows.push(BuildToolRow {
            key: "tool:discovered.targets".into(),
            depth: 0,
            kind: "tool".into(),
            label: "Project Targets".into(),
            detail: format!("{} discovered", discovered.len()).into(),
            status: "".into(),
            expanded,
            debuggable: false,
            saved: false,
        });
        if expanded {
            for target in &discovered {
                let detail = if target.args.is_empty() {
                    target.command.clone()
                } else {
                    format!("{} {}", target.command, target.args.join(" "))
                };
                let saved = ed.project_manager.run_configs.named(&target.name).is_some();
                rows.push(BuildToolRow {
                    key: format!("action:discovered.targets:{}", target.name).into(),
                    depth: 1,
                    kind: "action".into(),
                    label: target.name.as_str().into(),
                    detail: detail.into(),
                    status: "".into(),
                    expanded: false,
                    debuggable: false,
                    saved,
                });
            }
        }
    }

    let status_text = if let Some(name) = &running_name {
        format!("running {name}…")
    } else if detected.is_empty() {
        "none".to_string()
    } else if detected.len() == 1 {
        "1 tool".to_string()
    } else {
        format!("{} tools", detected.len())
    };

    app.set_build_running(running_name.is_some());
    app.set_build_status(status_text.into());
    state.m_build_rows.set(rows, |m| app.set_build_rows(m));
}

fn tool_title(id: &str, language: &str) -> String {
    let suffix = id.split('.').nth(1).unwrap_or(language);
    let mut chars = suffix.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => language.to_string(),
    }
}
