//! Docker, Docker Compose, and Kubernetes backend models and CLI runners.
//!
//! Pure Rust data layer with no editor or UI dependencies:
//! - `compose` — project compose file discovery, YAML parsing, and service matching
//! - `docker`  — Docker CLI querying and lifecycle actions
//! - `k8s`     — `kubectl` querying, manifest detection, and resource actions

pub mod compose;
pub mod docker;
pub mod k8s;

use serde::{Deserialize, Serialize};

/// A single Docker container reported by `docker ps -a`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerInfo {
    pub id: String,
    pub short_id: String,
    pub name: String,
    pub image: String,
    pub state: String,
    pub status: String,
    pub ports: String,
    pub created: String,
    pub compose_project: Option<String>,
    pub compose_service: Option<String>,
    pub compose_working_dir: Option<String>,
}

impl ContainerInfo {
    pub fn is_running(&self) -> bool {
        self.state.eq_ignore_ascii_case("running")
    }

    pub fn is_paused(&self) -> bool {
        self.state.eq_ignore_ascii_case("paused")
    }
}

/// A local Docker image reported by `docker images`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageInfo {
    pub id: String,
    pub repository: String,
    pub tag: String,
    pub size: String,
    pub created: String,
}

impl ImageInfo {
    pub fn display_name(&self) -> String {
        if self.tag.is_empty() || self.tag == "<none>" {
            self.repository.clone()
        } else {
            format!("{}:{}", self.repository, self.tag)
        }
    }
}

/// A Docker volume reported by `docker volume ls`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeInfo {
    pub name: String,
    pub driver: String,
    pub mountpoint: String,
}

/// A Docker network reported by `docker network ls`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkInfo {
    pub id: String,
    pub name: String,
    pub driver: String,
    pub scope: String,
}

/// A service definition parsed from a Docker Compose file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposeService {
    pub name: String,
    pub image: Option<String>,
    pub build: Option<String>,
    pub container_name: Option<String>,
    pub ports: Vec<String>,
    pub volumes: Vec<String>,
    pub depends_on: Vec<String>,
    pub profiles: Vec<String>,
    pub restart: Option<String>,
    pub command: Option<String>,
    pub source_file: String,
}

/// All compose files and merged services detected in a project root.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposeProject {
    pub project_name: String,
    pub working_dir: String,
    pub files: Vec<String>,
    pub services: Vec<ComposeService>,
}

/// Full Docker snapshot fetched asynchronously.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DockerSnapshot {
    pub available: bool,
    pub error: Option<String>,
    pub containers: Vec<ContainerInfo>,
    pub images: Vec<ImageInfo>,
    pub volumes: Vec<VolumeInfo>,
    pub networks: Vec<NetworkInfo>,
}

/// A Kubernetes Pod summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct K8sPod {
    pub name: String,
    pub namespace: String,
    pub phase: String,
    pub ready: String,
    pub restarts: u32,
    pub age: String,
    pub node: String,
    pub ip: String,
    pub containers: Vec<String>,
}

/// A Kubernetes Deployment summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct K8sDeployment {
    pub name: String,
    pub namespace: String,
    pub ready: u32,
    pub desired: u32,
    pub available: u32,
    pub age: String,
}

/// A Kubernetes Service summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct K8sService {
    pub name: String,
    pub namespace: String,
    pub service_type: String,
    pub cluster_ip: String,
    pub ports: String,
    pub age: String,
}

/// A Kubernetes ConfigMap, Secret, Job, or Ingress summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct K8sResource {
    pub kind: String,
    pub name: String,
    pub namespace: String,
    pub detail: String,
    pub status: String,
    pub age: String,
}

/// A Kubernetes YAML manifest file detected in the open project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct K8sManifest {
    pub path: String,
    pub rel_path: String,
    pub kinds: Vec<String>,
}

/// Full Kubernetes snapshot fetched asynchronously.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct K8sSnapshot {
    pub available: bool,
    pub error: Option<String>,
    pub current_context: String,
    pub contexts: Vec<String>,
    pub namespaces: Vec<String>,
    pub active_namespace: String,
    pub pods: Vec<K8sPod>,
    pub deployments: Vec<K8sDeployment>,
    pub services: Vec<K8sService>,
    pub extras: Vec<K8sResource>,
}
