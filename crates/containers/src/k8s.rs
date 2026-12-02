//! Kubernetes (`kubectl`) CLI runner, JSON parsers, and project manifest detector.

use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::{K8sDeployment, K8sManifest, K8sPod, K8sResource, K8sService, K8sSnapshot};

/// Fetch cluster contexts, namespaces, and workloads for `namespace` ("" or "all" = all namespaces).
pub fn fetch_snapshot(namespace: &str) -> K8sSnapshot {
    let current_context = match run_kubectl(&["config", "current-context"]) {
        Ok(ctx) => ctx.trim().to_string(),
        Err(err) => {
            return K8sSnapshot {
                available: false,
                error: Some(err),
                ..Default::default()
            };
        }
    };

    let contexts: Vec<String> = run_kubectl(&["config", "get-contexts", "-o", "name"])
        .map(|s| {
            s.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();

    let mut namespaces = vec!["all".to_string()];
    if let Ok(ns_json) = run_kubectl(&["get", "namespaces", "-o", "json"]) {
        namespaces.extend(parse_namespaces_json(&ns_json));
    }

    let active_namespace = if namespace.is_empty() {
        "default".to_string()
    } else {
        namespace.to_string()
    };

    let ns_args: Vec<&str> = if active_namespace == "all" {
        vec!["--all-namespaces"]
    } else {
        vec!["-n", &active_namespace]
    };

    let pods = run_kubectl_ns(&["get", "pods", "-o", "json"], &ns_args)
        .map(|s| parse_pods_json(&s))
        .unwrap_or_default();
    let deployments = run_kubectl_ns(&["get", "deployments", "-o", "json"], &ns_args)
        .map(|s| parse_deployments_json(&s))
        .unwrap_or_default();
    let services = run_kubectl_ns(&["get", "services", "-o", "json"], &ns_args)
        .map(|s| parse_services_json(&s))
        .unwrap_or_default();

    let mut extras = Vec::new();
    for (res_arg, kind_label) in [
        ("ingresses", "Ingress"),
        ("configmaps", "ConfigMap"),
        ("jobs", "Job"),
    ] {
        if let Ok(raw) = run_kubectl_ns(&["get", res_arg, "-o", "json"], &ns_args) {
            extras.extend(parse_generic_json(&raw, kind_label));
        }
    }

    K8sSnapshot {
        available: true,
        error: None,
        current_context,
        contexts,
        namespaces,
        active_namespace,
        pods,
        deployments,
        services,
        extras,
    }
}

pub fn use_context(context: &str) -> Result<String, String> {
    run_kubectl(&["config", "use-context", context])
}

/// Run a kubectl action on a named resource (`describe`, `yaml`, `delete`, `restart`, `scale:<n>`).
pub fn resource_action(
    kind: &str,
    name: &str,
    namespace: &str,
    action: &str,
) -> Result<String, String> {
    let ns_flag = if namespace.is_empty() || namespace == "all" {
        "default"
    } else {
        namespace
    };
    if let Some(replicas) = action.strip_prefix("scale:") {
        let target = format!("{kind}/{name}");
        let rep = format!("--replicas={replicas}");
        return run_kubectl(&["scale", &target, &rep, "-n", ns_flag]);
    }
    match action {
        "describe" => run_kubectl(&["describe", kind, name, "-n", ns_flag]),
        "yaml" => run_kubectl(&["get", kind, name, "-n", ns_flag, "-o", "yaml"]),
        "delete" => run_kubectl(&["delete", kind, name, "-n", ns_flag]),
        "restart" => {
            let target = format!("{kind}/{name}");
            run_kubectl(&["rollout", "restart", &target, "-n", ns_flag])
        }
        other => Err(format!("unknown kubernetes action: {other}")),
    }
}

/// Apply or delete a manifest file via `kubectl apply -f` / `kubectl delete -f`.
pub fn manifest_action(path: &str, action: &str) -> Result<String, String> {
    match action {
        "apply" => run_kubectl(&["apply", "-f", path]),
        "delete" => run_kubectl(&["delete", "-f", path]),
        other => Err(format!("unknown manifest action: {other}")),
    }
}

/// Detect Kubernetes YAML manifests inside common project directories (`k8s/`, `kubernetes/`,
/// `manifests/`, `deploy/`, and root `*.yaml`/`*.yml` files containing `apiVersion:` + `kind:`).
pub fn detect_manifests(project_root: &Path) -> Vec<K8sManifest> {
    let mut found = Vec::new();
    let dirs = [
        project_root.to_path_buf(),
        project_root.join("k8s"),
        project_root.join("kubernetes"),
        project_root.join("manifests"),
        project_root.join("deploy"),
    ];
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !ext.eq_ignore_ascii_case("yaml") && !ext.eq_ignore_ascii_case("yml") {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            let kinds = extract_k8s_kinds(&content);
            if kinds.is_empty() {
                continue;
            }
            let rel_path = path
                .strip_prefix(project_root)
                .unwrap_or(&path)
                .to_string_lossy()
                .into_owned();
            found.push(K8sManifest {
                path: path.to_string_lossy().into_owned(),
                rel_path,
                kinds,
            });
        }
    }
    found.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    found
}

pub fn extract_k8s_kinds(yaml: &str) -> Vec<String> {
    let mut has_api_version = false;
    let mut kinds = Vec::new();
    for line in yaml.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("apiVersion:") {
            has_api_version = true;
        } else if let Some(rest) = trimmed.strip_prefix("kind:") {
            let kind = rest.trim().trim_matches('"').trim_matches('\'');
            if !kind.is_empty() && !kinds.iter().any(|k| k == kind) {
                kinds.push(kind.to_string());
            }
        }
    }
    if has_api_version { kinds } else { Vec::new() }
}

fn run_kubectl_ns(base: &[&str], ns_args: &[&str]) -> Result<String, String> {
    let mut args = Vec::with_capacity(base.len() + ns_args.len());
    args.extend_from_slice(base);
    args.extend_from_slice(ns_args);
    run_kubectl(&args)
}

fn run_kubectl(args: &[&str]) -> Result<String, String> {
    let output = Command::new("kubectl").args(args).output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "kubectl CLI not found in PATH".to_string()
        } else {
            format!("failed to invoke kubectl: {e}")
        }
    })?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Err(if !stderr.is_empty() { stderr } else { stdout })
    }
}

pub fn parse_namespaces_json(raw: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    v.get("items")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.pointer("/metadata/name").and_then(Value::as_str))
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_pods_json(raw: &str) -> Vec<K8sPod> {
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(items) = v.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| {
            let name = ptr_str(item, "/metadata/name");
            let namespace = ptr_str(item, "/metadata/namespace");
            let mut phase = ptr_str(item, "/status/phase");
            let node = ptr_str(item, "/spec/nodeName");
            let ip = ptr_str(item, "/status/podIP");
            let age = ptr_str(item, "/metadata/creationTimestamp");

            let statuses = item
                .pointer("/status/containerStatuses")
                .and_then(Value::as_array);
            let mut ready_count = 0usize;
            let mut total_count = 0usize;
            let mut restarts = 0u32;
            let mut containers = Vec::new();

            if let Some(cs) = statuses {
                total_count = cs.len();
                for c in cs {
                    if let Some(cname) = c.get("name").and_then(Value::as_str) {
                        containers.push(cname.to_string());
                    }
                    if c.get("ready").and_then(Value::as_bool).unwrap_or(false) {
                        ready_count += 1;
                    }
                    restarts += c.get("restartCount").and_then(Value::as_u64).unwrap_or(0) as u32;
                    if let Some(reason) = c.pointer("/state/waiting/reason").and_then(Value::as_str)
                    {
                        phase = reason.to_string();
                    }
                }
            } else if let Some(specs) = item.pointer("/spec/containers").and_then(Value::as_array) {
                total_count = specs.len();
                for c in specs {
                    if let Some(cname) = c.get("name").and_then(Value::as_str) {
                        containers.push(cname.to_string());
                    }
                }
            }

            K8sPod {
                name,
                namespace,
                phase,
                ready: format!("{ready_count}/{total_count}"),
                restarts,
                age: short_timestamp(&age),
                node,
                ip,
                containers,
            }
        })
        .collect()
}

pub fn parse_deployments_json(raw: &str) -> Vec<K8sDeployment> {
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(items) = v.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| K8sDeployment {
            name: ptr_str(item, "/metadata/name"),
            namespace: ptr_str(item, "/metadata/namespace"),
            desired: item
                .pointer("/spec/replicas")
                .and_then(Value::as_u64)
                .unwrap_or(1) as u32,
            ready: item
                .pointer("/status/readyReplicas")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32,
            available: item
                .pointer("/status/availableReplicas")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32,
            age: short_timestamp(&ptr_str(item, "/metadata/creationTimestamp")),
        })
        .collect()
}

pub fn parse_services_json(raw: &str) -> Vec<K8sService> {
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(items) = v.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| {
            let ports = item
                .pointer("/spec/ports")
                .and_then(Value::as_array)
                .map(|ps| {
                    ps.iter()
                        .filter_map(|p| {
                            let port = p.get("port")?.as_u64()?;
                            let proto = p.get("protocol").and_then(Value::as_str).unwrap_or("TCP");
                            Some(format!("{port}/{proto}"))
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            K8sService {
                name: ptr_str(item, "/metadata/name"),
                namespace: ptr_str(item, "/metadata/namespace"),
                service_type: ptr_str(item, "/spec/type"),
                cluster_ip: ptr_str(item, "/spec/clusterIP"),
                ports,
                age: short_timestamp(&ptr_str(item, "/metadata/creationTimestamp")),
            }
        })
        .collect()
}

pub fn parse_generic_json(raw: &str, kind: &str) -> Vec<K8sResource> {
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(items) = v.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| {
            let detail = match kind {
                "ConfigMap" => {
                    let count = item
                        .get("data")
                        .and_then(Value::as_object)
                        .map_or(0, |m| m.len());
                    format!("{count} keys")
                }
                "Job" => {
                    let succ = item
                        .pointer("/status/succeeded")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    let active = item
                        .pointer("/status/active")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    format!("{succ} done, {active} active")
                }
                "Ingress" => item
                    .pointer("/spec/rules/0/host")
                    .and_then(Value::as_str)
                    .unwrap_or("*")
                    .to_string(),
                _ => String::new(),
            };
            let status = if kind == "Job" {
                if item
                    .pointer("/status/failed")
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
                    > 0
                {
                    "Failed".into()
                } else if item
                    .pointer("/status/succeeded")
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
                    > 0
                {
                    "Succeeded".into()
                } else {
                    "Running".into()
                }
            } else {
                "Active".into()
            };
            K8sResource {
                kind: kind.to_string(),
                name: ptr_str(item, "/metadata/name"),
                namespace: ptr_str(item, "/metadata/namespace"),
                detail,
                status,
                age: short_timestamp(&ptr_str(item, "/metadata/creationTimestamp")),
            }
        })
        .collect()
}

fn ptr_str(v: &Value, ptr: &str) -> String {
    v.pointer(ptr)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn short_timestamp(ts: &str) -> String {
    ts.get(..10).unwrap_or(ts).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pods_deployments_services() {
        let pods = parse_pods_json(
            r#"{"items":[{"metadata":{"name":"api-7f9","namespace":"prod","creationTimestamp":"2026-11-01T12:00:00Z"},"spec":{"nodeName":"node-1"},"status":{"phase":"Running","podIP":"10.0.0.5","containerStatuses":[{"name":"api","ready":true,"restartCount":2}]}}]}"#,
        );
        assert_eq!(pods.len(), 1);
        assert_eq!(pods[0].name, "api-7f9");
        assert_eq!(pods[0].ready, "1/1");
        assert_eq!(pods[0].restarts, 2);

        let deps = parse_deployments_json(
            r#"{"items":[{"metadata":{"name":"web","namespace":"prod"},"spec":{"replicas":3},"status":{"readyReplicas":3,"availableReplicas":3}}]}"#,
        );
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].desired, 3);
        assert_eq!(deps[0].ready, 3);

        let svcs = parse_services_json(
            r#"{"items":[{"metadata":{"name":"web-svc","namespace":"prod"},"spec":{"type":"ClusterIP","clusterIP":"10.96.0.10","ports":[{"port":80,"protocol":"TCP"}]}}]}"#,
        );
        assert_eq!(svcs.len(), 1);
        assert_eq!(svcs[0].ports, "80/TCP");
    }

    #[test]
    fn extracts_k8s_manifest_kinds() {
        let yaml = "apiVersion: apps/v1\nkind: Deployment\n---\napiVersion: v1\nkind: Service\n";
        assert_eq!(extract_k8s_kinds(yaml), vec!["Deployment", "Service"]);
        assert!(extract_k8s_kinds("services:\n  web:\n    image: nginx\n").is_empty());
    }
}
