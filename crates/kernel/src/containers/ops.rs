//! Async operations for Docker, Docker Compose, and Kubernetes.

use std::path::PathBuf;

pub use super::k8s_ops::{
    refresh_k8s, run_k8s_action, run_k8s_manifest_action, set_k8s_context, set_k8s_namespace,
};
use crate::containers::ContainersEvent;
use crate::runtime::BackgroundEvent;
use crate::state::Editor;

/// Detect Docker Compose files and Kubernetes manifests in the open project.
pub fn detect_project(ed: &mut Editor) {
    let root = ed.project_manager.project.root.clone();
    let root_str = root.as_ref().map(|p| p.to_string_lossy().into_owned());
    ed.containers.detected_root = root_str;
    match root {
        Some(path) => {
            ed.containers.compose = containers::compose::detect_compose(&path);
            ed.containers.k8s_manifests = containers::k8s::detect_manifests(&path);
        }
        None => {
            ed.containers.compose = None;
            ed.containers.k8s_manifests.clear();
        }
    }
    ed.containers.bump();
    ed.frame_dirty = true;
}

/// Refresh Docker containers, images, volumes, and networks asynchronously.
pub fn refresh_docker(ed: &mut Editor) {
    let Some(bg) = ed.background.clone() else {
        return;
    };
    ed.containers.docker_busy = true;
    ed.containers.bump();
    ed.frame_dirty = true;
    let sender = bg.sender.clone();
    bg.spawn_blocking(move || {
        let snap = containers::docker::fetch_snapshot();
        logging::LogErr::log_warn(sender.send(BackgroundEvent::Containers(
            ContainersEvent::DockerSnapshot(snap),
        )));
    });
}

/// Execute a container action (`start`, `stop`, `restart`, `pause`, `unpause`, `rm`, `inspect`, `logs`, `exec`).
pub fn run_container_action(ed: &mut Editor, id: &str, name: &str, action: &str) {
    match action {
        "logs" => {
            spawn_in_terminal(
                ed,
                "docker",
                &[
                    "logs".into(),
                    "-f".into(),
                    "--tail".into(),
                    "200".into(),
                    id.to_string(),
                ],
                None,
            );
            return;
        }
        "exec" => {
            spawn_in_terminal(
                ed,
                "docker",
                &[
                    "exec".into(),
                    "-it".into(),
                    id.to_string(),
                    "sh".into(),
                    "-c".into(),
                    "command -v bash >/dev/null 2>&1 && exec bash || exec sh".into(),
                ],
                None,
            );
            return;
        }
        _ => {}
    }

    let Some(bg) = ed.background.clone() else {
        return;
    };
    ed.containers.docker_busy = true;
    ed.containers.bump();
    ed.frame_dirty = true;

    let id_s = id.to_string();
    let name_s = name.to_string();
    let act_s = action.to_string();
    let is_inspect = act_s == "inspect";
    let sender = bg.sender.clone();

    bg.spawn_blocking(move || {
        let res = containers::docker::container_action(&id_s, &act_s);
        let ev = match res {
            Ok(out) => ContainersEvent::ActionDone {
                summary: format!("docker {act_s} {name_s}"),
                output: if is_inspect { Some(out) } else { None },
                open_buffer_title: if is_inspect {
                    Some(format!("*docker-inspect: {name_s}.json*"))
                } else {
                    None
                },
                error: None,
                refresh_docker: !is_inspect,
                refresh_k8s: false,
            },
            Err(err) => ContainersEvent::ActionDone {
                summary: format!("docker {act_s} {name_s} failed"),
                output: None,
                open_buffer_title: None,
                error: Some(err),
                refresh_docker: false,
                refresh_k8s: false,
            },
        };
        logging::LogErr::log_warn(sender.send(BackgroundEvent::Containers(ev)));
    });
}

/// Execute a Docker Compose action on the detected project or a single service.
pub fn run_compose_action(ed: &mut Editor, action: &str, service: Option<&str>) {
    let Some(project) = ed.containers.compose.clone() else {
        ed.containers.last_error = Some("No Docker Compose file detected in project".into());
        ed.containers.bump();
        ed.frame_dirty = true;
        return;
    };
    let cwd = PathBuf::from(&project.working_dir);
    match action {
        "logs" => {
            let mut args = vec!["compose".to_string()];
            for f in &project.files {
                args.push("-f".into());
                args.push(f.clone());
            }
            args.extend(["logs".into(), "-f".into(), "--tail".into(), "200".into()]);
            if let Some(svc) = service.filter(|s| !s.is_empty()) {
                args.push(svc.to_string());
            }
            spawn_in_terminal(ed, "docker", &args, Some(cwd));
            return;
        }
        "exec" => {
            if let Some(svc) = service.filter(|s| !s.is_empty()) {
                let mut args = vec!["compose".to_string()];
                for f in &project.files {
                    args.push("-f".into());
                    args.push(f.clone());
                }
                args.extend([
                    "exec".into(),
                    svc.to_string(),
                    "sh".into(),
                    "-c".into(),
                    "command -v bash >/dev/null 2>&1 && exec bash || exec sh".into(),
                ]);
                spawn_in_terminal(ed, "docker", &args, Some(cwd));
            }
            return;
        }
        _ => {}
    }

    let Some(bg) = ed.background.clone() else {
        return;
    };
    ed.containers.docker_busy = true;
    ed.containers.bump();
    ed.frame_dirty = true;

    let act_s = action.to_string();
    let svc_s = service.map(String::from);
    let sender = bg.sender.clone();

    bg.spawn_blocking(move || {
        let res = containers::docker::run_compose_action(&project, &act_s, svc_s.as_deref());
        let target = svc_s.as_deref().unwrap_or(&project.project_name);
        let ev = match res {
            Ok(_) => ContainersEvent::ActionDone {
                summary: format!("compose {act_s} {target}"),
                output: None,
                open_buffer_title: None,
                error: None,
                refresh_docker: true,
                refresh_k8s: false,
            },
            Err(err) => ContainersEvent::ActionDone {
                summary: format!("compose {act_s} {target} failed"),
                output: None,
                open_buffer_title: None,
                error: Some(err),
                refresh_docker: false,
                refresh_k8s: false,
            },
        };
        logging::LogErr::log_warn(sender.send(BackgroundEvent::Containers(ev)));
    });
}

/// Execute an image, volume, or network action.
pub fn run_docker_resource_action(ed: &mut Editor, kind: &str, target: &str, action: &str) {
    let Some(bg) = ed.background.clone() else {
        return;
    };
    ed.containers.docker_busy = true;
    ed.containers.bump();
    ed.frame_dirty = true;

    let kind_s = kind.to_string();
    let target_s = target.to_string();
    let act_s = action.to_string();
    let is_inspect = act_s == "inspect";
    let sender = bg.sender.clone();

    bg.spawn_blocking(move || {
        let res = match kind_s.as_str() {
            "image" => containers::docker::image_action(&target_s, &act_s),
            "volume" => containers::docker::volume_action(&target_s, &act_s),
            "network" => containers::docker::network_action(&target_s, &act_s),
            other => Err(format!("unknown docker resource kind: {other}")),
        };
        let ev = match res {
            Ok(out) => ContainersEvent::ActionDone {
                summary: format!("docker {kind_s} {act_s} {target_s}"),
                output: if is_inspect { Some(out) } else { None },
                open_buffer_title: if is_inspect {
                    Some(format!("*docker-{kind_s}: {target_s}.json*"))
                } else {
                    None
                },
                error: None,
                refresh_docker: !is_inspect,
                refresh_k8s: false,
            },
            Err(err) => ContainersEvent::ActionDone {
                summary: format!("docker {kind_s} {act_s} failed"),
                output: None,
                open_buffer_title: None,
                error: Some(err),
                refresh_docker: false,
                refresh_k8s: false,
            },
        };
        logging::LogErr::log_warn(sender.send(BackgroundEvent::Containers(ev)));
    });
}

/// Open a read-only ephemeral buffer containing `content` and focus it.
pub fn open_output_buffer(ed: &mut Editor, title: &str, content: &str) {
    let existing = ed
        .buffers
        .iter()
        .find(|(_, arc)| arc.lock().unwrap_or_else(|e| e.into_inner()).name == title)
        .map(|(k, _)| k);
    let key = existing.unwrap_or_else(|| ed.create_buffer(title));
    if let Some(arc) = ed.buffers.get_mut(key) {
        let mut buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        buf.read_only = false;
        buf.ephemeral = true;
        let len = buf.len();
        if len > 0 {
            buf.delete(0, len);
        }
        buf.insert(0, content);
        buf.mark_saved();
        buf.read_only = true;
    }
    if let Some(wid) = ed.view_tree.focused_window() {
        ed.view_tree.set_buffer(wid, key);
    }
    ed.frame_dirty = true;
}

pub(super) fn spawn_in_terminal(ed: &mut Editor, cmd: &str, args: &[String], cwd: Option<PathBuf>) {
    let Some(bg) = ed.background.as_ref() else {
        ed.containers.last_error = Some("No background runtime for terminal".into());
        ed.containers.bump();
        return;
    };
    let work_dir = cwd
        .or_else(|| ed.project_manager.project.root.clone())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    match ed
        .io
        .terminals
        .spawn(cmd, args, &work_dir, bg.sender.clone())
    {
        Ok(id) => {
            crate::terminal::set_focused(ed, Some(id));
            ed.ui_requests.push("terminal".to_string());
            ed.frame_dirty = true;
        }
        Err(err) => {
            ed.containers.last_error = Some(err);
            ed.containers.bump();
            ed.frame_dirty = true;
        }
    }
}
