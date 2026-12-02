//! Containers right-dock action wiring: Docker, Compose, and Kubernetes callbacks.

use std::cell::RefCell;
use std::rc::Rc;

use kernel::command::args::ArgValue;
use kernel::command::execute_command;
use kernel::containers::ops;
use slint::ComponentHandle;

use crate::{AppState, AppWindow, sync::refresh};

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_containers_toggle(move || {
            let mut s = state.borrow_mut();
            s.containers_open = !s.containers_open;
            if s.containers_open {
                s.agent_open = false;
                s.db_open = false;
                s.build_open = false;
                trigger_initial_refresh(&mut s);
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_containers_tab_changed(move |tab| {
            let mut s = state.borrow_mut();
            s.containers_tab = tab;
            s.containers_selected_key.clear();
            if tab == 0 && !s.editor.containers.docker.available && !s.editor.containers.docker_busy
            {
                ops::refresh_docker(&mut s.editor);
            } else if tab == 1
                && !s.editor.containers.k8s.available
                && !s.editor.containers.k8s_busy
            {
                ops::refresh_k8s(&mut s.editor);
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_containers_toolbar(move |action| {
            let mut s = state.borrow_mut();
            match action.as_str() {
                "refresh" => {
                    ops::detect_project(&mut s.editor);
                    if s.containers_tab == 0 {
                        ops::refresh_docker(&mut s.editor);
                    } else {
                        ops::refresh_k8s(&mut s.editor);
                    }
                }
                "filter" => {
                    s.containers_filter_active = !s.containers_filter_active;
                    if !s.containers_filter_active {
                        s.containers_filter.clear();
                        if let Some(a) = weak.upgrade() {
                            a.set_containers_filter("".into());
                        }
                    }
                }
                "project-only" => {
                    s.containers_project_only = !s.containers_project_only;
                }
                "prune-images" => {
                    ops::run_docker_resource_action(&mut s.editor, "image", "", "prune");
                }
                "collapse" => {
                    let keys = if s.containers_tab == 0 {
                        [
                            "sec:compose",
                            "sec:containers",
                            "sec:images",
                            "sec:volumes",
                            "sec:networks",
                        ]
                    } else {
                        [
                            "ksec:manifests",
                            "ksec:pods",
                            "ksec:deployments",
                            "ksec:services",
                            "ksec:extras",
                        ]
                    };
                    for k in keys {
                        s.containers_collapsed.insert(k.to_string());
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
        app.on_containers_compose_action(move |action| {
            let mut s = state.borrow_mut();
            if action == "open-file" {
                if let Some(file) = s
                    .editor
                    .containers
                    .compose
                    .as_ref()
                    .and_then(|p| p.files.first())
                    .cloned()
                {
                    open_file_in_editor(&mut s, &file);
                }
            } else {
                ops::run_compose_action(&mut s.editor, &action, None);
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_containers_row_clicked(move |key| {
            let mut s = state.borrow_mut();
            if key.starts_with("sec:") || key.starts_with("ksec:") {
                if !s.containers_collapsed.remove(key.as_str()) {
                    s.containers_collapsed.insert(key.to_string());
                }
            } else {
                s.containers_selected_key = key.to_string();
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_containers_row_action(move |key, action| {
            let mut s = state.borrow_mut();
            dispatch_row_action(&mut s, &key, &action);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_containers_filter_edited(move || {
            let Some(a) = weak.upgrade() else { return };
            let mut s = state.borrow_mut();
            s.containers_filter = a.get_containers_filter().to_string();
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_containers_k8s_context_changed(move |ctx| {
            let mut s = state.borrow_mut();
            ops::set_k8s_context(&mut s.editor, &ctx);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_containers_k8s_namespace_changed(move |ns| {
            let mut s = state.borrow_mut();
            ops::set_k8s_namespace(&mut s.editor, &ns);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_containers_dismiss_notice(move || {
            let mut s = state.borrow_mut();
            s.editor.containers.clear_notice();
            refresh(&weak, &mut s);
        });
    }
}

pub(crate) fn trigger_initial_refresh(s: &mut AppState) {
    ops::detect_project(&mut s.editor);
    if s.containers_tab == 0 {
        if !s.editor.containers.docker_busy {
            ops::refresh_docker(&mut s.editor);
        }
    } else if !s.editor.containers.k8s_busy {
        ops::refresh_k8s(&mut s.editor);
    }
}

fn dispatch_row_action(s: &mut AppState, key: &str, action: &str) {
    if let Some(svc) = key.strip_prefix("svc:") {
        ops::run_compose_action(&mut s.editor, action, Some(svc));
        return;
    }
    if let Some(rest) = key.strip_prefix("ctr:") {
        if let Some((id, name)) = rest.split_once('|') {
            ops::run_container_action(&mut s.editor, id, name, action);
        }
        return;
    }
    if let Some(rest) = key.strip_prefix("img:") {
        if let Some((id, name)) = rest.split_once('|') {
            let target = if action == "pull" { name } else { id };
            ops::run_docker_resource_action(&mut s.editor, "image", target, action);
        }
        return;
    }
    if let Some(name) = key.strip_prefix("vol:") {
        ops::run_docker_resource_action(&mut s.editor, "volume", name, action);
        return;
    }
    if let Some(rest) = key.strip_prefix("net:") {
        if let Some((id, _)) = rest.split_once('|') {
            ops::run_docker_resource_action(&mut s.editor, "network", id, action);
        }
        return;
    }
    if let Some(rest) = key.strip_prefix("kpod:") {
        if let Some((ns, name)) = rest.split_once('|') {
            ops::run_k8s_action(&mut s.editor, "pod", name, ns, action);
        }
        return;
    }
    if let Some(rest) = key.strip_prefix("kdep:") {
        let parts: Vec<&str> = rest.split('|').collect();
        if parts.len() == 3 {
            let (ns, name, current) = (parts[0], parts[1], parts[2].parse::<u32>().unwrap_or(1));
            let mapped = match action {
                "scale-up" => format!("scale:{}", current.saturating_add(1)),
                "scale-down" => format!("scale:{}", current.saturating_sub(1)),
                other => other.to_string(),
            };
            ops::run_k8s_action(&mut s.editor, "deployment", name, ns, &mapped);
        }
        return;
    }
    if let Some(rest) = key.strip_prefix("ksvc:") {
        if let Some((ns, name)) = rest.split_once('|') {
            ops::run_k8s_action(&mut s.editor, "service", name, ns, action);
        }
        return;
    }
    if let Some(rest) = key.strip_prefix("kres:") {
        let parts: Vec<&str> = rest.split('|').collect();
        if parts.len() == 3 {
            ops::run_k8s_action(&mut s.editor, parts[0], parts[2], parts[1], action);
        }
        return;
    }
    if let Some(path) = key.strip_prefix("kman:") {
        if action == "open" {
            open_file_in_editor(s, path);
        } else {
            ops::run_k8s_manifest_action(&mut s.editor, path, action);
        }
    }
}

fn open_file_in_editor(s: &mut AppState, path: &str) {
    let args =
        std::collections::HashMap::from([("path".to_string(), ArgValue::String(path.to_string()))]);
    let _ = execute_command(&mut s.editor, "edit", &args);
}
