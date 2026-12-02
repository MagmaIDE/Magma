//! Janet API for Docker, Docker Compose, and Kubernetes container management.

use evil_janet::*;
use kernel::containers::ops;
use kernel::extension::Capability;

use super::{conv, extension_api, with_editor};

/// `(containers/detect-project)` → table
///
/// Scan the open project for Docker Compose files and Kubernetes manifests.
unsafe extern "C-unwind" fn c_detect_project(_argc: i32, _argv: *mut Janet) -> Janet {
    if !extension_api::check_capability(&Capability::Filesystem) {
        conv::signal_err("containers/detect-project requires the Filesystem capability");
    }
    with_editor(|ed| unsafe {
        ops::detect_project(ed);
        let tbl = janet_table(4);
        let files_arr = janet_array(4);
        let svcs_arr = janet_array(8);
        if let Some(ref proj) = ed.containers.compose {
            for f in &proj.files {
                janet_array_push(files_arr, conv::string(f));
            }
            for s in &proj.services {
                janet_array_push(svcs_arr, conv::string(&s.name));
            }
            janet_table_put(
                tbl,
                conv::keyword("project"),
                conv::string(&proj.project_name),
            );
        }
        let manifests_arr = janet_array(4);
        for m in &ed.containers.k8s_manifests {
            janet_array_push(manifests_arr, conv::string(&m.rel_path));
        }
        janet_table_put(
            tbl,
            conv::keyword("compose-files"),
            janet_wrap_array(files_arr),
        );
        janet_table_put(tbl, conv::keyword("services"), janet_wrap_array(svcs_arr));
        janet_table_put(
            tbl,
            conv::keyword("k8s-manifests"),
            janet_wrap_array(manifests_arr),
        );
        janet_wrap_table(tbl)
    })
}

/// `(containers/refresh-docker)` → `:ok`
unsafe extern "C-unwind" fn c_refresh_docker(_argc: i32, _argv: *mut Janet) -> Janet {
    if !extension_api::check_capability(&Capability::ProcessExecution) {
        conv::signal_err("containers/refresh-docker requires the ProcessExecution capability");
    }
    with_editor(|ed| {
        ops::refresh_docker(ed);
        conv::keyword("ok")
    })
}

/// `(containers/refresh-k8s)` → `:ok`
unsafe extern "C-unwind" fn c_refresh_k8s(_argc: i32, _argv: *mut Janet) -> Janet {
    if !extension_api::check_capability(&Capability::ProcessExecution) {
        conv::signal_err("containers/refresh-k8s requires the ProcessExecution capability");
    }
    with_editor(|ed| {
        ops::refresh_k8s(ed);
        conv::keyword("ok")
    })
}

/// `(containers/compose-action action &opt service)` → `:ok`
unsafe extern "C-unwind" fn c_compose_action(argc: i32, argv: *mut Janet) -> Janet {
    if !extension_api::check_capability(&Capability::ProcessExecution) {
        conv::signal_err("containers/compose-action requires the ProcessExecution capability");
    }
    let Some(action) = (unsafe { conv::get_str(argc, argv, 0) }) else {
        conv::signal_err("containers/compose-action requires an action string");
    };
    let service = unsafe { conv::get_str(argc, argv, 1) };
    with_editor(|ed| {
        ops::run_compose_action(ed, &action, service.as_deref());
        conv::keyword("ok")
    })
}

/// `(containers/container-action id action &opt name)` → `:ok`
unsafe extern "C-unwind" fn c_container_action(argc: i32, argv: *mut Janet) -> Janet {
    if !extension_api::check_capability(&Capability::ProcessExecution) {
        conv::signal_err("containers/container-action requires the ProcessExecution capability");
    }
    let Some(id) = (unsafe { conv::get_str(argc, argv, 0) }) else {
        conv::signal_err("containers/container-action requires a container id");
    };
    let Some(action) = (unsafe { conv::get_str(argc, argv, 1) }) else {
        conv::signal_err("containers/container-action requires an action string");
    };
    let name = unsafe { conv::get_str(argc, argv, 2) }.unwrap_or_else(|| id.clone());
    with_editor(|ed| {
        ops::run_container_action(ed, &id, &name, &action);
        conv::keyword("ok")
    })
}

/// `(containers/k8s-set-context context)` → `:ok`
unsafe extern "C-unwind" fn c_k8s_set_context(argc: i32, argv: *mut Janet) -> Janet {
    if !extension_api::check_capability(&Capability::ProcessExecution) {
        conv::signal_err("containers/k8s-set-context requires the ProcessExecution capability");
    }
    let Some(ctx) = (unsafe { conv::get_str(argc, argv, 0) }) else {
        conv::signal_err("containers/k8s-set-context requires a context name");
    };
    with_editor(|ed| {
        ops::set_k8s_context(ed, &ctx);
        conv::keyword("ok")
    })
}

/// `(containers/k8s-set-namespace namespace)` → `:ok`
unsafe extern "C-unwind" fn c_k8s_set_namespace(argc: i32, argv: *mut Janet) -> Janet {
    if !extension_api::check_capability(&Capability::ProcessExecution) {
        conv::signal_err("containers/k8s-set-namespace requires the ProcessExecution capability");
    }
    let Some(ns) = (unsafe { conv::get_str(argc, argv, 0) }) else {
        conv::signal_err("containers/k8s-set-namespace requires a namespace name");
    };
    with_editor(|ed| {
        ops::set_k8s_namespace(ed, &ns);
        conv::keyword("ok")
    })
}

/// `(containers/k8s-action kind name namespace action)` → `:ok`
unsafe extern "C-unwind" fn c_k8s_action(argc: i32, argv: *mut Janet) -> Janet {
    if !extension_api::check_capability(&Capability::ProcessExecution) {
        conv::signal_err("containers/k8s-action requires the ProcessExecution capability");
    }
    let Some(kind) = (unsafe { conv::get_str(argc, argv, 0) }) else {
        conv::signal_err("containers/k8s-action requires a resource kind");
    };
    let Some(name) = (unsafe { conv::get_str(argc, argv, 1) }) else {
        conv::signal_err("containers/k8s-action requires a resource name");
    };
    let Some(ns) = (unsafe { conv::get_str(argc, argv, 2) }) else {
        conv::signal_err("containers/k8s-action requires a namespace");
    };
    let Some(action) = (unsafe { conv::get_str(argc, argv, 3) }) else {
        conv::signal_err("containers/k8s-action requires an action");
    };
    with_editor(|ed| {
        ops::run_k8s_action(ed, &kind, &name, &ns, &action);
        conv::keyword("ok")
    })
}

/// `(containers/open-dock &opt tab)` → `:ok`
///
/// Open the Containers right dock, optionally selecting `"docker"` or `"k8s"`.
unsafe extern "C-unwind" fn c_open_dock(argc: i32, argv: *mut Janet) -> Janet {
    if !extension_api::check_capability(&Capability::EditorAccess) {
        conv::signal_err("containers/open-dock requires the EditorAccess capability");
    }
    let tab = unsafe { conv::get_str(argc, argv, 0) }.unwrap_or_default();
    with_editor(|ed| {
        let req = match tab.as_str() {
            "k8s" | "kubernetes" => "containers:k8s",
            "toggle" => "containers:toggle",
            _ => "containers",
        };
        ed.ui_requests.push(req.to_string());
        ed.frame_dirty = true;
        conv::keyword("ok")
    })
}

/// `(containers/status)` → table
unsafe extern "C-unwind" fn c_status(_argc: i32, _argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let c = &ed.containers;
        let tbl = janet_table(10);
        janet_table_put(
            tbl,
            conv::keyword("docker-available"),
            conv::boolean(c.docker.available),
        );
        janet_table_put(
            tbl,
            conv::keyword("containers"),
            conv::integer(c.docker.containers.len() as i32),
        );
        janet_table_put(
            tbl,
            conv::keyword("running"),
            conv::integer(c.running_container_count() as i32),
        );
        janet_table_put(
            tbl,
            conv::keyword("compose-services"),
            conv::integer(c.compose.as_ref().map_or(0, |p| p.services.len()) as i32),
        );
        janet_table_put(
            tbl,
            conv::keyword("k8s-available"),
            conv::boolean(c.k8s.available),
        );
        janet_table_put(
            tbl,
            conv::keyword("k8s-context"),
            conv::string(&c.k8s.current_context),
        );
        janet_table_put(
            tbl,
            conv::keyword("k8s-namespace"),
            conv::string(&c.k8s.active_namespace),
        );
        janet_table_put(
            tbl,
            conv::keyword("pods"),
            conv::integer(c.k8s.pods.len() as i32),
        );
        janet_table_put(
            tbl,
            conv::keyword("deployments"),
            conv::integer(c.k8s.deployments.len() as i32),
        );
        janet_table_put(
            tbl,
            conv::keyword("k8s-manifests"),
            conv::integer(c.k8s_manifests.len() as i32),
        );
        janet_wrap_table(tbl)
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"containers/detect-project".as_ptr() as *const _,
            cfun: Some(c_detect_project),
            documentation: c"Detect Docker Compose files and Kubernetes manifests in the project"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"containers/refresh-docker".as_ptr() as *const _,
            cfun: Some(c_refresh_docker),
            documentation: c"Refresh Docker containers, images, volumes, and networks".as_ptr()
                as *const _,
        },
        JanetReg {
            name: c"containers/refresh-k8s".as_ptr() as *const _,
            cfun: Some(c_refresh_k8s),
            documentation: c"Refresh Kubernetes contexts, namespaces, and workloads".as_ptr()
                as *const _,
        },
        JanetReg {
            name: c"containers/compose-action".as_ptr() as *const _,
            cfun: Some(c_compose_action),
            documentation: c"Run a Docker Compose action on the project or a service".as_ptr()
                as *const _,
        },
        JanetReg {
            name: c"containers/container-action".as_ptr() as *const _,
            cfun: Some(c_container_action),
            documentation: c"Run a lifecycle action on a Docker container".as_ptr() as *const _,
        },
        JanetReg {
            name: c"containers/k8s-set-context".as_ptr() as *const _,
            cfun: Some(c_k8s_set_context),
            documentation: c"Switch the active kubectl context and refresh".as_ptr() as *const _,
        },
        JanetReg {
            name: c"containers/k8s-set-namespace".as_ptr() as *const _,
            cfun: Some(c_k8s_set_namespace),
            documentation: c"Switch the active Kubernetes namespace filter and refresh".as_ptr()
                as *const _,
        },
        JanetReg {
            name: c"containers/k8s-action".as_ptr() as *const _,
            cfun: Some(c_k8s_action),
            documentation: c"Run a kubectl action on a cluster resource".as_ptr() as *const _,
        },
        JanetReg {
            name: c"containers/open-dock".as_ptr() as *const _,
            cfun: Some(c_open_dock),
            documentation: c"Open or toggle the Docker and Kubernetes dock".as_ptr() as *const _,
        },
        JanetReg {
            name: c"containers/status".as_ptr() as *const _,
            cfun: Some(c_status),
            documentation: c"Return a summary table of Docker and Kubernetes state".as_ptr()
                as *const _,
        },
    ]
}
