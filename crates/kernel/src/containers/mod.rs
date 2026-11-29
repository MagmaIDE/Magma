//! Container & Kubernetes tool state and async operations.
//!
//! Holds the live Docker snapshot, detected project Compose definition,
//! Kubernetes cluster snapshot, and project K8s manifests.  All CLI work
//! runs on the background pool and lands back via [`ContainersEvent`].

mod events;
mod k8s_ops;
pub mod ops;

pub use events::ContainersEvent;

use containers::{ComposeProject, DockerSnapshot, K8sManifest, K8sSnapshot};

/// Kernel-owned state for the Docker & Kubernetes dock.
#[derive(Debug, Default)]
pub struct ContainersState {
    pub docker: DockerSnapshot,
    pub docker_busy: bool,
    pub compose: Option<ComposeProject>,
    pub k8s: K8sSnapshot,
    pub k8s_busy: bool,
    pub k8s_manifests: Vec<K8sManifest>,
    pub last_message: Option<String>,
    pub last_error: Option<String>,
    pub detected_root: Option<String>,
    pub generation: u64,
}

impl ContainersState {
    pub fn bump(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn running_container_count(&self) -> usize {
        self.docker
            .containers
            .iter()
            .filter(|c| c.is_running())
            .count()
    }

    pub fn clear_notice(&mut self) {
        self.last_message = None;
        self.last_error = None;
        self.bump();
    }
}
