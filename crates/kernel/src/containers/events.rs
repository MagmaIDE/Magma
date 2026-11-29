//! Background events emitted by asynchronous Docker and Kubernetes operations.

use containers::{DockerSnapshot, K8sSnapshot};

#[derive(Debug, Clone)]
pub enum ContainersEvent {
    DockerSnapshot(DockerSnapshot),
    K8sSnapshot(K8sSnapshot),
    ActionDone {
        summary: String,
        output: Option<String>,
        open_buffer_title: Option<String>,
        error: Option<String>,
        refresh_docker: bool,
        refresh_k8s: bool,
    },
}
