use std::fs;

use kernel::containers::{ContainersEvent, ops};
use kernel::runtime::{BackgroundEvent, process_background_event};

use super::helpers::make_editor;

#[test]
fn detects_compose_and_k8s_manifests_in_project() {
    let dir = std::env::temp_dir().join(format!("magma_containers_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("k8s")).unwrap();

    fs::write(
        dir.join("compose.yaml"),
        "name: shop\nservices:\n  api:\n    image: node:20\n    ports:\n      - \"3000:3000\"\n  db:\n    image: postgres:16\n",
    )
    .unwrap();
    fs::write(
        dir.join("k8s/deploy.yaml"),
        "apiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: shop-api\n",
    )
    .unwrap();

    let mut ed = make_editor();
    ed.project_manager.project.root = Some(dir.clone());
    ops::detect_project(&mut ed);

    let compose = ed.containers.compose.as_ref().expect("compose detected");
    assert_eq!(compose.project_name, "shop");
    assert_eq!(compose.services.len(), 2);
    assert_eq!(compose.services[0].name, "api");
    assert_eq!(compose.services[1].name, "db");

    assert_eq!(ed.containers.k8s_manifests.len(), 1);
    assert_eq!(ed.containers.k8s_manifests[0].kinds, vec!["Deployment"]);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn handles_docker_and_k8s_background_events() {
    let mut ed = make_editor();
    let snap = containers::DockerSnapshot {
        available: true,
        error: None,
        containers: vec![containers::ContainerInfo {
            id: "1234567890abcdef".into(),
            short_id: "1234567890ab".into(),
            name: "shop-api-1".into(),
            image: "node:20".into(),
            state: "running".into(),
            status: "Up 1m".into(),
            ports: "3000->3000".into(),
            created: "1m ago".into(),
            compose_project: Some("shop".into()),
            compose_service: Some("api".into()),
            compose_working_dir: None,
        }],
        images: Vec::new(),
        volumes: Vec::new(),
        networks: Vec::new(),
    };
    process_background_event(
        &mut ed,
        BackgroundEvent::Containers(ContainersEvent::DockerSnapshot(snap)),
    );
    assert!(ed.containers.docker.available);
    assert_eq!(ed.containers.running_container_count(), 1);

    process_background_event(
        &mut ed,
        BackgroundEvent::Containers(ContainersEvent::ActionDone {
            summary: "docker inspect shop-api-1".into(),
            output: Some("{\"Id\":\"1234\"}".into()),
            open_buffer_title: Some("*docker-inspect: shop-api-1.json*".into()),
            error: None,
            refresh_docker: false,
            refresh_k8s: false,
        }),
    );
    assert_eq!(
        ed.containers.last_message.as_deref(),
        Some("docker inspect shop-api-1")
    );
    let found_buf = ed.buffers.iter().any(|(_, arc)| {
        let b = arc.lock().unwrap_or_else(|e| e.into_inner());
        b.name == "*docker-inspect: shop-api-1.json*" && b.read_only && b.ephemeral
    });
    assert!(
        found_buf,
        "inspect output should open in an ephemeral read-only buffer"
    );
}
