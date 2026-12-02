//! Background-event handler for Docker and Kubernetes snapshots and actions.

use crate::containers::ContainersEvent;
use crate::state::Editor;

use super::super::BackgroundEvent;

pub(super) fn handle(ed: &mut Editor, event: BackgroundEvent) {
    let BackgroundEvent::Containers(ev) = event else {
        return;
    };
    match ev {
        ContainersEvent::DockerSnapshot(snap) => {
            ed.containers.docker_busy = false;
            ed.containers.docker = snap;
            ed.containers.bump();
            ed.frame_dirty = true;
            ed.events.emit(
                "containers-docker-updated",
                [(
                    "count".to_string(),
                    ed.containers.docker.containers.len().to_string(),
                )]
                .into_iter()
                .collect(),
            );
        }
        ContainersEvent::K8sSnapshot(snap) => {
            ed.containers.k8s_busy = false;
            ed.containers.k8s = snap;
            ed.containers.bump();
            ed.frame_dirty = true;
            ed.events.emit(
                "containers-k8s-updated",
                [(
                    "context".to_string(),
                    ed.containers.k8s.current_context.clone(),
                )]
                .into_iter()
                .collect(),
            );
        }
        ContainersEvent::ActionDone {
            summary,
            output,
            open_buffer_title,
            error,
            refresh_docker,
            refresh_k8s,
        } => {
            ed.containers.docker_busy = false;
            ed.containers.k8s_busy = false;
            match error {
                Some(err) => {
                    ed.containers.last_error = Some(err);
                    ed.containers.last_message = None;
                }
                None => {
                    ed.containers.last_error = None;
                    ed.containers.last_message = Some(summary);
                    if let (Some(title), Some(text)) = (open_buffer_title, output) {
                        crate::containers::ops::open_output_buffer(ed, &title, &text);
                    }
                }
            }
            ed.containers.bump();
            ed.frame_dirty = true;
            if refresh_docker {
                crate::containers::ops::refresh_docker(ed);
            }
            if refresh_k8s {
                crate::containers::ops::refresh_k8s(ed);
            }
        }
    }
}
