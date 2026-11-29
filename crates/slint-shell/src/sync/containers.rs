//! Containers right-dock projection: Docker Compose services, Docker containers,
//! images, volumes, networks, and Kubernetes cluster workloads + project manifests.

use std::path::Path;

use kernel::containers::ops;

use crate::{AppState, AppWindow, ContainerRow};

pub(super) fn sync(app: &AppWindow, state: &mut AppState) {
    let plugin_loaded = state
        .editor
        .plugin_registry
        .get("docker")
        .is_some_and(|p| p.loaded);

    app.set_containers_visible(plugin_loaded);
    if !plugin_loaded {
        state.containers_open = false;
        app.set_containers_open(false);
        return;
    }

    // Re-detect compose / k8s manifests when the open project root changes.
    let current_root = state
        .editor
        .project_manager
        .project
        .root
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned());
    if state.editor.containers.detected_root != current_root {
        ops::detect_project(&mut state.editor);
    }

    app.set_containers_open(state.containers_open);
    app.set_containers_tab(state.containers_tab);
    app.set_containers_project_only(state.containers_project_only);
    app.set_containers_filter_active(state.containers_filter_active);
    app.set_containers_selected_key(state.containers_selected_key.as_str().into());

    let c = &state.editor.containers;
    let running_count = c.running_container_count();
    let docker_badge = if running_count > 0 {
        running_count.to_string()
    } else if !c.docker.containers.is_empty() {
        c.docker.containers.len().to_string()
    } else {
        String::new()
    };
    let k8s_badge = if !c.k8s.pods.is_empty() {
        c.k8s.pods.len().to_string()
    } else {
        String::new()
    };
    app.set_containers_docker_badge(docker_badge.into());
    app.set_containers_k8s_badge(k8s_badge.into());

    let (has_compose, compose_label) = match &c.compose {
        Some(proj) => {
            let fname = proj
                .files
                .first()
                .and_then(|f| Path::new(f).file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| proj.project_name.clone());
            (true, format!("{} ({})", fname, proj.services.len()))
        }
        None => (false, String::new()),
    };
    app.set_containers_has_compose(has_compose);
    app.set_containers_compose_label(compose_label.into());

    let (notice_text, notice_error) = if let Some(ref err) = c.last_error {
        (err.clone(), true)
    } else if let Some(ref msg) = c.last_message {
        (msg.clone(), false)
    } else {
        (String::new(), false)
    };
    app.set_containers_notice(notice_text.into());
    app.set_containers_notice_error(notice_error);

    if state.containers_tab == 0 {
        sync_docker_tab(app, state);
    } else {
        super::containers_k8s::sync_k8s_tab(app, state);
    }
}

fn sync_docker_tab(app: &AppWindow, state: &mut AppState) {
    let c = &state.editor.containers;
    app.set_containers_busy(c.docker_busy);

    let (status_text, status_kind) = if c.docker.available {
        let r = c.running_container_count();
        let total = c.docker.containers.len();
        (
            format!("{r}/{total} running"),
            if r > 0 { "ok" } else { "muted" },
        )
    } else if c.docker.error.is_some() {
        ("docker offline".into(), "error")
    } else {
        ("click refresh".into(), "muted")
    };
    app.set_containers_status(status_text.into());
    app.set_containers_status_kind(status_kind.into());

    let filter = state.containers_filter.trim().to_ascii_lowercase();
    let matches_filter = |haystack: &str| {
        filter.is_empty() || haystack.to_ascii_lowercase().contains(&filter)
    };

    let mut rows = Vec::new();

    // 1. Project Compose Services
    if let Some(ref proj) = c.compose {
        let expanded = !state.containers_collapsed.contains("sec:compose");
        rows.push(section_row(
            "sec:compose",
            "Compose Services",
            &proj.project_name,
            &proj.services.len().to_string(),
            expanded,
        ));
        if expanded {
            for svc in &proj.services {
                let matched = containers::compose::match_container(proj, svc, &c.docker.containers);
                let img = svc
                    .image
                    .as_deref()
                    .or(svc.build.as_deref())
                    .unwrap_or("");
                let ports = if !svc.ports.is_empty() {
                    svc.ports.join(", ")
                } else {
                    matched.map(|m| m.ports.as_str()).unwrap_or("").to_string()
                };
                let detail = join_detail(img, &ports);
                if !matches_filter(&format!("{} {}", svc.name, detail)) {
                    continue;
                }
                let (status, badge, running, paused) = match matched {
                    Some(m) if m.is_running() => ("ok", "running", true, false),
                    Some(m) if m.is_paused() => ("warn", "paused", false, true),
                    Some(_) => ("error", "stopped", false, false),
                    None => ("muted", "not created", false, false),
                };
                rows.push(ContainerRow {
                    key: format!("svc:{}", svc.name).into(),
                    depth: 1,
                    kind: "compose-svc".into(),
                    label: svc.name.as_str().into(),
                    detail: detail.into(),
                    badge: badge.into(),
                    status: status.into(),
                    running,
                    paused,
                    expanded: false,
                    project_related: true,
                });
            }
        }
    }

    // 2. Containers
    let filtered_containers: Vec<_> = c
        .docker
        .containers
        .iter()
        .filter(|ctr| {
            if state.containers_project_only {
                if let Some(ref proj) = c.compose {
                    if !containers::compose::belongs_to_project(proj, ctr) {
                        return false;
                    }
                }
            }
            matches_filter(&format!("{} {} {}", ctr.name, ctr.image, ctr.ports))
        })
        .collect();

    if c.docker.available || !filtered_containers.is_empty() {
        let expanded = !state.containers_collapsed.contains("sec:containers");
        rows.push(section_row(
            "sec:containers",
            "Containers",
            if state.containers_project_only {
                "project"
            } else {
                "all"
            },
            &filtered_containers.len().to_string(),
            expanded,
        ));
        if expanded {
            for ctr in filtered_containers {
                let project_related = c
                    .compose
                    .as_ref()
                    .is_some_and(|p| containers::compose::belongs_to_project(p, ctr));
                let status = if ctr.is_running() {
                    "ok"
                } else if ctr.is_paused() {
                    "warn"
                } else {
                    "muted"
                };
                let detail = join_detail(&ctr.image, &ctr.ports);
                rows.push(ContainerRow {
                    key: format!("ctr:{}|{}", ctr.id, ctr.name).into(),
                    depth: 1,
                    kind: "container".into(),
                    label: ctr.name.as_str().into(),
                    detail: detail.into(),
                    badge: ctr.state.as_str().into(),
                    status: status.into(),
                    running: ctr.is_running(),
                    paused: ctr.is_paused(),
                    expanded: false,
                    project_related,
                });
            }
        }
    }

    // 3. Images
    if !state.containers_project_only && !c.docker.images.is_empty() {
        let expanded = !state.containers_collapsed.contains("sec:images");
        let imgs: Vec<_> = c
            .docker
            .images
            .iter()
            .filter(|img| matches_filter(&img.display_name()))
            .collect();
        rows.push(section_row(
            "sec:images",
            "Images",
            "",
            &imgs.len().to_string(),
            expanded,
        ));
        if expanded {
            for img in imgs {
                let name = img.display_name();
                rows.push(ContainerRow {
                    key: format!("img:{}|{}", img.id, name).into(),
                    depth: 1,
                    kind: "image".into(),
                    label: name.into(),
                    detail: img.created.as_str().into(),
                    badge: img.size.as_str().into(),
                    status: "".into(),
                    running: false,
                    paused: false,
                    expanded: false,
                    project_related: false,
                });
            }
        }
    }

    // 4. Volumes
    if !state.containers_project_only && !c.docker.volumes.is_empty() {
        let expanded = !state.containers_collapsed.contains("sec:volumes");
        let vols: Vec<_> = c
            .docker
            .volumes
            .iter()
            .filter(|v| matches_filter(&v.name))
            .collect();
        rows.push(section_row(
            "sec:volumes",
            "Volumes",
            "",
            &vols.len().to_string(),
            expanded,
        ));
        if expanded {
            for vol in vols {
                rows.push(ContainerRow {
                    key: format!("vol:{}", vol.name).into(),
                    depth: 1,
                    kind: "volume".into(),
                    label: vol.name.as_str().into(),
                    detail: vol.driver.as_str().into(),
                    badge: "".into(),
                    status: "".into(),
                    running: false,
                    paused: false,
                    expanded: false,
                    project_related: false,
                });
            }
        }
    }

    // 5. Networks
    if !state.containers_project_only && !c.docker.networks.is_empty() {
        let expanded = !state.containers_collapsed.contains("sec:networks");
        let nets: Vec<_> = c
            .docker
            .networks
            .iter()
            .filter(|n| matches_filter(&n.name))
            .collect();
        rows.push(section_row(
            "sec:networks",
            "Networks",
            "",
            &nets.len().to_string(),
            expanded,
        ));
        if expanded {
            for net in nets {
                rows.push(ContainerRow {
                    key: format!("net:{}|{}", net.id, net.name).into(),
                    depth: 1,
                    kind: "network".into(),
                    label: net.name.as_str().into(),
                    detail: format!("{} ({})", net.driver, net.scope).into(),
                    badge: "".into(),
                    status: "".into(),
                    running: false,
                    paused: false,
                    expanded: false,
                    project_related: false,
                });
            }
        }
    }

    if rows.is_empty() {
        if let Some(ref err) = c.docker.error {
            app.set_containers_empty_title("Docker daemon unavailable".into());
            app.set_containers_empty_detail(err.as_str().into());
        } else {
            app.set_containers_empty_title("No Docker resources".into());
            app.set_containers_empty_detail(
                "Click Refresh or open a project with a compose.yaml / docker-compose.yml file."
                    .into(),
            );
        }
    }

    state
        .m_containers_rows
        .set(rows, |m| app.set_containers_rows(m));
}

pub(super) fn section_row(
    key: &str,
    label: &str,
    detail: &str,
    badge: &str,
    expanded: bool,
) -> ContainerRow {
    ContainerRow {
        key: key.into(),
        depth: 0,
        kind: "section".into(),
        label: label.into(),
        detail: detail.into(),
        badge: badge.into(),
        status: "".into(),
        running: false,
        paused: false,
        expanded,
        project_related: false,
    }
}

pub(super) fn join_detail(a: &str, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => String::new(),
        (false, true) => a.to_string(),
        (true, false) => b.to_string(),
        (false, false) => format!("{a} • {b}"),
    }
}
