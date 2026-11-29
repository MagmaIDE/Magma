//! Kubernetes async operations: refresh, context/namespace switching, resource & manifest actions.

use crate::containers::ContainersEvent;
use crate::containers::ops::spawn_in_terminal;
use crate::runtime::BackgroundEvent;
use crate::state::Editor;

/// Refresh Kubernetes contexts, namespaces, pods, deployments, and services asynchronously.
pub fn refresh_k8s(ed: &mut Editor) {
    let Some(bg) = ed.background.clone() else {
        return;
    };
    ed.containers.k8s_busy = true;
    ed.containers.bump();
    ed.frame_dirty = true;
    let ns = ed.containers.k8s.active_namespace.clone();
    let sender = bg.sender.clone();
    bg.spawn_blocking(move || {
        let snap = containers::k8s::fetch_snapshot(&ns);
        logging::LogErr::log_warn(
            sender.send(BackgroundEvent::Containers(ContainersEvent::K8sSnapshot(snap))),
        );
    });
}

/// Switch the active `kubectl` context and refresh the K8s snapshot.
pub fn set_k8s_context(ed: &mut Editor, context: &str) {
    let Some(bg) = ed.background.clone() else {
        return;
    };
    ed.containers.k8s_busy = true;
    ed.containers.bump();
    ed.frame_dirty = true;
    let ctx = context.to_string();
    let sender = bg.sender.clone();
    bg.spawn_blocking(move || {
        let ev = match containers::k8s::use_context(&ctx) {
            Ok(_) => ContainersEvent::ActionDone {
                summary: format!("kubectl context → {ctx}"),
                output: None,
                open_buffer_title: None,
                error: None,
                refresh_docker: false,
                refresh_k8s: true,
            },
            Err(err) => ContainersEvent::ActionDone {
                summary: "kubectl context switch failed".into(),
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

/// Change the active K8s namespace filter and refresh the snapshot.
pub fn set_k8s_namespace(ed: &mut Editor, namespace: &str) {
    ed.containers.k8s.active_namespace = namespace.to_string();
    ed.containers.bump();
    refresh_k8s(ed);
}

/// Execute a Kubernetes action on a pod, deployment, service, or extra resource.
pub fn run_k8s_action(ed: &mut Editor, kind: &str, name: &str, namespace: &str, action: &str) {
    let ns = if namespace.is_empty() || namespace == "all" {
        "default"
    } else {
        namespace
    };
    match action {
        "logs" => {
            spawn_in_terminal(
                ed,
                "kubectl",
                &[
                    "logs".into(),
                    "-f".into(),
                    "--tail=200".into(),
                    name.to_string(),
                    "-n".into(),
                    ns.to_string(),
                ],
                None,
            );
            return;
        }
        "exec" => {
            spawn_in_terminal(
                ed,
                "kubectl",
                &[
                    "exec".into(),
                    "-it".into(),
                    name.to_string(),
                    "-n".into(),
                    ns.to_string(),
                    "--".into(),
                    "sh".into(),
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
    ed.containers.k8s_busy = true;
    ed.containers.bump();
    ed.frame_dirty = true;

    let kind_s = kind.to_string();
    let name_s = name.to_string();
    let ns_s = ns.to_string();
    let act_s = action.to_string();
    let opens_buf = act_s == "describe" || act_s == "yaml";
    let sender = bg.sender.clone();

    bg.spawn_blocking(move || {
        let res = containers::k8s::resource_action(&kind_s, &name_s, &ns_s, &act_s);
        let ev = match res {
            Ok(out) => ContainersEvent::ActionDone {
                summary: format!("kubectl {act_s} {kind_s}/{name_s}"),
                output: if opens_buf { Some(out) } else { None },
                open_buffer_title: if act_s == "yaml" {
                    Some(format!("*k8s-yaml: {kind_s}-{name_s}.yaml*"))
                } else if act_s == "describe" {
                    Some(format!("*k8s-describe: {kind_s}-{name_s}*"))
                } else {
                    None
                },
                error: None,
                refresh_docker: false,
                refresh_k8s: !opens_buf,
            },
            Err(err) => ContainersEvent::ActionDone {
                summary: format!("kubectl {act_s} {kind_s}/{name_s} failed"),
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

/// Apply or delete a project Kubernetes manifest file.
pub fn run_k8s_manifest_action(ed: &mut Editor, path: &str, action: &str) {
    let Some(bg) = ed.background.clone() else {
        return;
    };
    ed.containers.k8s_busy = true;
    ed.containers.bump();
    ed.frame_dirty = true;
    let path_s = path.to_string();
    let act_s = action.to_string();
    let sender = bg.sender.clone();
    bg.spawn_blocking(move || {
        let res = containers::k8s::manifest_action(&path_s, &act_s);
        let ev = match res {
            Ok(_) => ContainersEvent::ActionDone {
                summary: format!("kubectl {act_s} -f {path_s}"),
                output: None,
                open_buffer_title: None,
                error: None,
                refresh_docker: false,
                refresh_k8s: true,
            },
            Err(err) => ContainersEvent::ActionDone {
                summary: format!("kubectl {act_s} failed"),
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
