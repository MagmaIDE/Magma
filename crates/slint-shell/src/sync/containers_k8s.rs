//! Kubernetes tab projection for the Containers right dock.

use slint::{ModelRc, SharedString, VecModel};

use crate::{AppState, AppWindow, ContainerRow};

use super::containers::{join_detail, section_row};

pub(super) fn sync_k8s_tab(app: &AppWindow, state: &mut AppState) {
    let c = &state.editor.containers;
    app.set_containers_busy(c.k8s_busy);

    let (status_text, status_kind) = if c.k8s.available {
        (c.k8s.current_context.clone(), "ok")
    } else if c.k8s.error.is_some() {
        ("cluster offline".into(), "error")
    } else {
        ("click refresh".into(), "muted")
    };
    app.set_containers_status(status_text.into());
    app.set_containers_status_kind(status_kind.into());

    let ctx_model: Vec<SharedString> = c.k8s.contexts.iter().map(Into::into).collect();
    app.set_containers_k8s_contexts(ModelRc::new(VecModel::from(ctx_model)));
    app.set_containers_k8s_context(c.k8s.current_context.as_str().into());

    let ns_model: Vec<SharedString> = c.k8s.namespaces.iter().map(Into::into).collect();
    app.set_containers_k8s_namespaces(ModelRc::new(VecModel::from(ns_model)));
    let active_ns = if c.k8s.active_namespace.is_empty() {
        "default"
    } else {
        c.k8s.active_namespace.as_str()
    };
    app.set_containers_k8s_namespace(active_ns.into());

    let filter = state.containers_filter.trim().to_ascii_lowercase();
    let matches_filter = |haystack: &str| {
        filter.is_empty() || haystack.to_ascii_lowercase().contains(&filter)
    };

    let mut rows = Vec::new();

    if !c.k8s_manifests.is_empty() {
        let expanded = !state.containers_collapsed.contains("ksec:manifests");
        let manifests: Vec<_> = c
            .k8s_manifests
            .iter()
            .filter(|m| matches_filter(&format!("{} {}", m.rel_path, m.kinds.join(" "))))
            .collect();
        rows.push(section_row(
            "ksec:manifests",
            "Project Manifests",
            "",
            &manifests.len().to_string(),
            expanded,
        ));
        if expanded {
            for m in manifests {
                rows.push(ContainerRow {
                    key: format!("kman:{}", m.path).into(),
                    depth: 1,
                    kind: "k8s-manifest".into(),
                    label: m.rel_path.as_str().into(),
                    detail: m.kinds.join(", ").into(),
                    badge: "".into(),
                    status: "".into(),
                    running: false,
                    paused: false,
                    expanded: false,
                    project_related: true,
                });
            }
        }
    }

    if c.k8s.available || !c.k8s.pods.is_empty() {
        let expanded = !state.containers_collapsed.contains("ksec:pods");
        let pods: Vec<_> = c
            .k8s
            .pods
            .iter()
            .filter(|p| matches_filter(&format!("{} {} {}", p.name, p.namespace, p.phase)))
            .collect();
        rows.push(section_row(
            "ksec:pods",
            "Pods",
            active_ns,
            &pods.len().to_string(),
            expanded,
        ));
        if expanded {
            for p in pods {
                let status = match p.phase.as_str() {
                    "Running" => "ok",
                    "Pending" | "ContainerCreating" | "Init:0/1" => "warn",
                    "Succeeded" | "Completed" => "muted",
                    _ => "error",
                };
                let detail = if p.restarts > 0 {
                    format!("{} • {} restarts", p.ready, p.restarts)
                } else {
                    format!("{} • {}", p.ready, p.namespace)
                };
                rows.push(ContainerRow {
                    key: format!("kpod:{}|{}", p.namespace, p.name).into(),
                    depth: 1,
                    kind: "k8s-pod".into(),
                    label: p.name.as_str().into(),
                    detail: detail.into(),
                    badge: p.phase.as_str().into(),
                    status: status.into(),
                    running: p.phase == "Running",
                    paused: false,
                    expanded: false,
                    project_related: false,
                });
            }
        }
    }

    if !c.k8s.deployments.is_empty() {
        let expanded = !state.containers_collapsed.contains("ksec:deployments");
        let deps: Vec<_> = c
            .k8s
            .deployments
            .iter()
            .filter(|d| matches_filter(&format!("{} {}", d.name, d.namespace)))
            .collect();
        rows.push(section_row(
            "ksec:deployments",
            "Deployments",
            "",
            &deps.len().to_string(),
            expanded,
        ));
        if expanded {
            for d in deps {
                let status = if d.ready == d.desired && d.desired > 0 {
                    "ok"
                } else if d.desired == 0 {
                    "muted"
                } else {
                    "warn"
                };
                rows.push(ContainerRow {
                    key: format!("kdep:{}|{}|{}", d.namespace, d.name, d.desired).into(),
                    depth: 1,
                    kind: "k8s-deploy".into(),
                    label: d.name.as_str().into(),
                    detail: d.namespace.as_str().into(),
                    badge: format!("{}/{}", d.ready, d.desired).into(),
                    status: status.into(),
                    running: d.ready > 0,
                    paused: false,
                    expanded: false,
                    project_related: false,
                });
            }
        }
    }

    if !c.k8s.services.is_empty() {
        let expanded = !state.containers_collapsed.contains("ksec:services");
        let svcs: Vec<_> = c
            .k8s
            .services
            .iter()
            .filter(|s| matches_filter(&format!("{} {} {}", s.name, s.service_type, s.ports)))
            .collect();
        rows.push(section_row(
            "ksec:services",
            "Services",
            "",
            &svcs.len().to_string(),
            expanded,
        ));
        if expanded {
            for s in svcs {
                rows.push(ContainerRow {
                    key: format!("ksvc:{}|{}", s.namespace, s.name).into(),
                    depth: 1,
                    kind: "k8s-svc".into(),
                    label: s.name.as_str().into(),
                    detail: join_detail(&s.service_type, &s.ports).into(),
                    badge: s.cluster_ip.as_str().into(),
                    status: "ok".into(),
                    running: true,
                    paused: false,
                    expanded: false,
                    project_related: false,
                });
            }
        }
    }

    if !c.k8s.extras.is_empty() {
        let expanded = !state.containers_collapsed.contains("ksec:extras");
        let extras: Vec<_> = c
            .k8s
            .extras
            .iter()
            .filter(|r| matches_filter(&format!("{} {} {}", r.kind, r.name, r.detail)))
            .collect();
        rows.push(section_row(
            "ksec:extras",
            "Ingresses, ConfigMaps & Jobs",
            "",
            &extras.len().to_string(),
            expanded,
        ));
        if expanded {
            for r in extras {
                let status = match r.status.as_str() {
                    "Failed" => "error",
                    "Running" | "Active" | "Succeeded" => "ok",
                    _ => "muted",
                };
                rows.push(ContainerRow {
                    key: format!(
                        "kres:{}|{}|{}",
                        r.kind.to_ascii_lowercase(),
                        r.namespace,
                        r.name
                    )
                    .into(),
                    depth: 1,
                    kind: "k8s-extra".into(),
                    label: r.name.as_str().into(),
                    detail: format!("{} • {}", r.kind, r.detail).into(),
                    badge: r.status.as_str().into(),
                    status: status.into(),
                    running: false,
                    paused: false,
                    expanded: false,
                    project_related: false,
                });
            }
        }
    }

    if rows.is_empty() {
        if let Some(ref err) = c.k8s.error {
            app.set_containers_empty_title("Kubernetes cluster unavailable".into());
            app.set_containers_empty_detail(err.as_str().into());
        } else {
            app.set_containers_empty_title("No Kubernetes workloads".into());
            app.set_containers_empty_detail(
                "Select a context and namespace, click Refresh, or add manifests under k8s/."
                    .into(),
            );
        }
    }

    state
        .m_containers_rows
        .set(rows, |m| app.set_containers_rows(m));
}
