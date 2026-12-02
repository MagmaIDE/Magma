//! Docker CLI runner and JSON-lines parsers.

use std::process::Command;

use serde_json::Value;

use crate::{ComposeProject, ContainerInfo, DockerSnapshot, ImageInfo, NetworkInfo, VolumeInfo};

/// Query Docker daemon for containers, images, volumes, and networks.
pub fn fetch_snapshot() -> DockerSnapshot {
    let containers_out = match run_docker(&["ps", "-a", "--no-trunc", "--format", "{{json .}}"]) {
        Ok(out) => out,
        Err(err) => {
            return DockerSnapshot {
                available: false,
                error: Some(err),
                ..Default::default()
            };
        }
    };

    let containers = parse_containers_jsonl(&containers_out);
    let images = run_docker(&["images", "--format", "{{json .}}"])
        .map(|s| parse_images_jsonl(&s))
        .unwrap_or_default();
    let volumes = run_docker(&["volume", "ls", "--format", "{{json .}}"])
        .map(|s| parse_volumes_jsonl(&s))
        .unwrap_or_default();
    let networks = run_docker(&["network", "ls", "--format", "{{json .}}"])
        .map(|s| parse_networks_jsonl(&s))
        .unwrap_or_default();

    DockerSnapshot {
        available: true,
        error: None,
        containers,
        images,
        volumes,
        networks,
    }
}

/// Run a container lifecycle action (`start`, `stop`, `restart`, `pause`, `unpause`, `rm`).
pub fn container_action(id: &str, action: &str) -> Result<String, String> {
    let args: Vec<&str> = match action {
        "start" => vec!["start", id],
        "stop" => vec!["stop", id],
        "restart" => vec!["restart", id],
        "pause" => vec!["pause", id],
        "unpause" => vec!["unpause", id],
        "rm" | "remove" | "delete" => vec!["rm", "-f", id],
        "inspect" => vec!["inspect", id],
        other => return Err(format!("unknown container action: {other}")),
    };
    run_docker(&args)
}

/// Run an image action (`rmi`, `pull`, `prune`).
pub fn image_action(target: &str, action: &str) -> Result<String, String> {
    let args: Vec<&str> = match action {
        "rm" | "rmi" | "delete" => vec!["rmi", target],
        "pull" => vec!["pull", target],
        "prune" => vec!["image", "prune", "-f"],
        other => return Err(format!("unknown image action: {other}")),
    };
    run_docker(&args)
}

/// Run a volume action (`rm`, `prune`).
pub fn volume_action(name: &str, action: &str) -> Result<String, String> {
    let args: Vec<&str> = match action {
        "rm" | "delete" => vec!["volume", "rm", name],
        "prune" => vec!["volume", "prune", "-f"],
        other => return Err(format!("unknown volume action: {other}")),
    };
    run_docker(&args)
}

/// Run a network action (`inspect`, `rm`).
pub fn network_action(id: &str, action: &str) -> Result<String, String> {
    let args: Vec<&str> = match action {
        "inspect" => vec!["network", "inspect", id],
        "rm" | "delete" => vec!["network", "rm", id],
        other => return Err(format!("unknown network action: {other}")),
    };
    run_docker(&args)
}

/// Build the `docker compose -f ... <action> [service]` argv vector.
pub fn compose_argv(
    project: &ComposeProject,
    action: &str,
    service: Option<&str>,
) -> Result<Vec<String>, String> {
    let mut args = vec!["compose".to_string()];
    for f in &project.files {
        args.push("-f".to_string());
        args.push(f.clone());
    }
    match action {
        "up" => {
            args.push("up".into());
            args.push("-d".into());
        }
        "up-build" => {
            args.push("up".into());
            args.push("-d".into());
            args.push("--build".into());
        }
        "down" => args.push("down".into()),
        "start" => args.push("start".into()),
        "stop" => args.push("stop".into()),
        "restart" => args.push("restart".into()),
        "build" => args.push("build".into()),
        "pull" => args.push("pull".into()),
        other => return Err(format!("unknown compose action: {other}")),
    }
    if let Some(svc) = service.filter(|s| !s.is_empty()) {
        args.push(svc.to_string());
    }
    Ok(args)
}

/// Execute a Docker Compose lifecycle action for a project or single service.
pub fn run_compose_action(
    project: &ComposeProject,
    action: &str,
    service: Option<&str>,
) -> Result<String, String> {
    let args = compose_argv(project, action, service)?;
    let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    run_docker_in(&arg_refs, Some(&project.working_dir))
}

fn run_docker(args: &[&str]) -> Result<String, String> {
    run_docker_in(args, None)
}

fn run_docker_in(args: &[&str], cwd: Option<&str>) -> Result<String, String> {
    let mut cmd = Command::new("docker");
    cmd.args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let output = cmd.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "docker CLI not found in PATH".to_string()
        } else {
            format!("failed to invoke docker: {e}")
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

pub fn parse_containers_jsonl(raw: &str) -> Vec<ContainerInfo> {
    let mut out = Vec::new();
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let id = jstr(&v, "ID");
        let short_id = id.chars().take(12).collect();
        let labels = jstr(&v, "Labels");
        let compose_project = label_value(&labels, "com.docker.compose.project");
        let compose_service = label_value(&labels, "com.docker.compose.service");
        let compose_working_dir = label_value(&labels, "com.docker.compose.project.working_dir");
        let name = jstr(&v, "Names").trim_start_matches('/').to_string();
        out.push(ContainerInfo {
            id,
            short_id,
            name,
            image: jstr(&v, "Image"),
            state: jstr(&v, "State"),
            status: jstr(&v, "Status"),
            ports: jstr(&v, "Ports"),
            created: jstr(&v, "RunningFor"),
            compose_project,
            compose_service,
            compose_working_dir,
        });
    }
    out
}

pub fn parse_images_jsonl(raw: &str) -> Vec<ImageInfo> {
    let mut out = Vec::new();
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        out.push(ImageInfo {
            id: jstr(&v, "ID"),
            repository: jstr(&v, "Repository"),
            tag: jstr(&v, "Tag"),
            size: jstr(&v, "Size"),
            created: jstr(&v, "CreatedSince"),
        });
    }
    out
}

pub fn parse_volumes_jsonl(raw: &str) -> Vec<VolumeInfo> {
    let mut out = Vec::new();
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        out.push(VolumeInfo {
            name: jstr(&v, "Name"),
            driver: jstr(&v, "Driver"),
            mountpoint: jstr(&v, "Mountpoint"),
        });
    }
    out
}

pub fn parse_networks_jsonl(raw: &str) -> Vec<NetworkInfo> {
    let mut out = Vec::new();
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        out.push(NetworkInfo {
            id: jstr(&v, "ID"),
            name: jstr(&v, "Name"),
            driver: jstr(&v, "Driver"),
            scope: jstr(&v, "Scope"),
        });
    }
    out
}

fn jstr(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn label_value(labels: &str, key: &str) -> Option<String> {
    for part in labels.split(',') {
        if let Some((k, v)) = part.split_once('=')
            && k.trim() == key
            && !v.is_empty()
        {
            return Some(v.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_docker_ps_json_lines() {
        let raw = r#"{"ID":"a1b2c3d4e5f67890","Names":"demo-web-1","Image":"nginx:alpine","State":"running","Status":"Up 5 minutes","Ports":"0.0.0.0:8080->80/tcp","RunningFor":"5 minutes ago","Labels":"com.docker.compose.project=demo,com.docker.compose.service=web,com.docker.compose.project.working_dir=/tmp/demo"}"#;
        let list = parse_containers_jsonl(raw);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].short_id, "a1b2c3d4e5f6");
        assert_eq!(list[0].name, "demo-web-1");
        assert!(list[0].is_running());
        assert_eq!(list[0].compose_project.as_deref(), Some("demo"));
        assert_eq!(list[0].compose_service.as_deref(), Some("web"));
        assert_eq!(list[0].compose_working_dir.as_deref(), Some("/tmp/demo"));
    }

    #[test]
    fn parses_images_volumes_and_networks() {
        let imgs = parse_images_jsonl(
            r#"{"ID":"sha256:123","Repository":"postgres","Tag":"16","Size":"412MB","CreatedSince":"2 weeks ago"}"#,
        );
        assert_eq!(imgs.len(), 1);
        assert_eq!(imgs[0].display_name(), "postgres:16");

        let vols =
            parse_volumes_jsonl(r#"{"Name":"pgdata","Driver":"local","Mountpoint":"/var/lib"}"#);
        assert_eq!(vols.len(), 1);
        assert_eq!(vols[0].name, "pgdata");

        let nets = parse_networks_jsonl(
            r#"{"ID":"net1","Name":"bridge","Driver":"bridge","Scope":"local"}"#,
        );
        assert_eq!(nets.len(), 1);
        assert_eq!(nets[0].name, "bridge");
    }
}
