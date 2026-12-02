//! Build Tools right-dock wiring: toggle, reload, stop, expand/collapse,
//! run/debug lifecycle actions, and promote an action to `.magma/run-configs.json`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use kernel::command::args::ArgValue;
use kernel::command::execute_command;
use kernel::run_config::RunConfig;
use kernel::task::TaskStatus;
use slint::ComponentHandle;

use crate::{AppState, AppWindow, sync::refresh};

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_build_toggle(move || {
            let mut s = state.borrow_mut();
            s.build_open = !s.build_open;
            if s.build_open {
                s.agent_open = false;
                s.db_open = false;
                s.containers_open = false;
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_build_toolbar(move |action| {
            let mut s = state.borrow_mut();
            match action.as_str() {
                "reload" => reload_tools(&mut s),
                "stop" => stop_running(&mut s),
                "collapse" => {
                    if let Some(root) = s.editor.project_manager.project.root.clone() {
                        let ids: Vec<String> = s
                            .editor
                            .toolchains
                            .detect_all(&root)
                            .into_iter()
                            .map(|t| t.id.clone())
                            .collect();
                        for id in ids {
                            s.build_collapsed.insert(id);
                        }
                    }
                }
                _ => {}
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_build_row_clicked(move |key| {
            let mut s = state.borrow_mut();
            if let Some(id) = key.strip_prefix("tool:")
                && !s.build_collapsed.remove(id)
            {
                s.build_collapsed.insert(id.to_string());
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_build_row_run(move |key| {
            let mut s = state.borrow_mut();
            run_action(&mut s, &key);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_build_row_debug(move |key| {
            let mut s = state.borrow_mut();
            debug_action(&mut s, &key);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_build_row_save(move |key| {
            let mut s = state.borrow_mut();
            save_action(&mut s, &key);
            refresh(&weak, &mut s);
        });
    }
}

fn parse_action_key(key: &str) -> Option<(&str, &str)> {
    let rest = key.strip_prefix("action:")?;
    rest.rsplit_once(':')
}

fn build_run_config(
    s: &AppState,
    tc_id: &str,
    action_name: &str,
) -> Option<(RunConfig, Option<String>)> {
    let tc = s.editor.toolchains.get(tc_id)?;
    let action = tc.actions.get(action_name)?;
    let existing_same = s
        .editor
        .project_manager
        .run_configs
        .named(action_name)
        .is_some_and(|c| c.command == action.program && c.args == action.args);
    let name = if existing_same
        || s.editor
            .project_manager
            .run_configs
            .named(action_name)
            .is_none()
    {
        action_name.to_string()
    } else {
        format!("{tc_id}:{action_name}")
    };
    let cfg = RunConfig {
        name,
        command: action.program.clone(),
        args: action.args.clone(),
        cwd: action.cwd.clone(),
        env: action.env.clone(),
        build_before_run: action.build_before_run.clone(),
        debuggable: action.debuggable,
        toolchain: Some(tc.id.clone()),
        options: HashMap::new(),
    };
    Some((cfg, tc.debug_adapter.clone()))
}

fn ensure_dep_registered(s: &mut AppState, tc_id: &str, dep: &str) {
    if s.editor.project_manager.run_configs.named(dep).is_some() {
        return;
    }
    if let Some((dep_cfg, _)) = build_run_config(s, tc_id, dep) {
        s.editor.project_manager.run_configs.upsert(dep_cfg);
    }
}

fn run_action(s: &mut AppState, key: &str) {
    let Some((tc_id, action_name)) = parse_action_key(key) else {
        return;
    };
    let Some((cfg, _)) = build_run_config(s, tc_id, action_name) else {
        return;
    };
    if let Some(dep) = cfg.build_before_run.clone() {
        ensure_dep_registered(s, tc_id, &dep);
    }
    let name = cfg.name.clone();
    s.editor.project_manager.run_configs.upsert(cfg);
    let mut args = HashMap::new();
    args.insert("name".to_string(), ArgValue::String(name));
    match execute_command(&mut s.editor, "run-config", &args) {
        Ok(()) => {
            s.message.clear();
            s.bottom = 2;
        }
        Err(e) => s.message = e,
    }
}

fn debug_action(s: &mut AppState, key: &str) {
    let Some((tc_id, action_name)) = parse_action_key(key) else {
        return;
    };
    let Some((cfg, adapter)) = build_run_config(s, tc_id, action_name) else {
        return;
    };
    let name = cfg.name.clone();
    s.editor.project_manager.run_configs.upsert(cfg);
    let mut args = HashMap::new();
    args.insert("name".to_string(), ArgValue::String(name));
    if let Some(a) = adapter {
        args.insert("adapter".to_string(), ArgValue::String(a));
    }
    match execute_command(&mut s.editor, "debug-config", &args) {
        Ok(()) => {
            s.message.clear();
            s.rail = 2;
            s.sidebar_open = true;
        }
        Err(e) => s.message = e,
    }
}

fn save_action(s: &mut AppState, key: &str) {
    let Some((tc_id, action_name)) = parse_action_key(key) else {
        return;
    };
    let Some((cfg, _)) = build_run_config(s, tc_id, action_name) else {
        return;
    };
    match kernel::run_config::upsert_config(&mut s.editor, None, cfg) {
        Ok(name) => s.message = format!("Saved run configuration '{name}'"),
        Err(e) => s.message = e,
    }
}

fn reload_tools(s: &mut AppState) {
    let Some(root) = s.editor.project_manager.project.root.clone() else {
        return;
    };
    let toolchains = s.editor.toolchains.list().to_vec();
    let language = kernel::toolchains::detect_and_seed(
        &root,
        &toolchains,
        &mut s.editor.project_manager.run_configs,
    );
    if let Some(lang) = language {
        s.editor.project_manager.project.language = lang;
    }
    s.editor.project_manager.sync_active_to_registry();
    s.message = "Reloaded build tools".to_string();
}

fn stop_running(s: &mut AppState) {
    let running_id = s
        .editor
        .task_scheduler
        .tasks
        .values()
        .find(|t| t.status == TaskStatus::Running)
        .map(|t| t.id);
    if let Some(id) = running_id {
        s.editor.project_manager.run_configs.pending = None;
        s.editor.task_scheduler.cancel(id);
        s.message = "Stopped build task".to_string();
    }
}
