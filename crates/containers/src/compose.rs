//! Docker Compose file detection, YAML parsing, and container matching.

use std::collections::BTreeMap;
use std::path::Path;

use crate::{ComposeProject, ComposeService, ContainerInfo};

const COMPOSE_CANDIDATES: &[&str] = &[
    "compose.yaml",
    "compose.yml",
    "docker-compose.yaml",
    "docker-compose.yml",
    "compose.override.yaml",
    "compose.override.yml",
    "docker-compose.override.yaml",
    "docker-compose.override.yml",
];

/// Discover compose files in `project_root` (plus common `docker/` subdir) and
/// merge their service definitions.
pub fn detect_compose(project_root: &Path) -> Option<ComposeProject> {
    let mut found = Vec::new();
    collect_in_dir(project_root, &mut found);
    let docker_subdir = project_root.join("docker");
    if found.is_empty() && docker_subdir.is_dir() {
        collect_in_dir(&docker_subdir, &mut found);
    }
    if found.is_empty() {
        return None;
    }

    let mut merged: BTreeMap<String, ComposeService> = BTreeMap::new();
    let mut explicit_name: Option<String> = None;

    for file_path in &found {
        let Ok(content) = std::fs::read_to_string(file_path) else {
            continue;
        };
        let (name, services) = parse_compose_yaml(&content, file_path);
        if explicit_name.is_none() && name.is_some() {
            explicit_name = name;
        }
        for svc in services {
            merged
                .entry(svc.name.clone())
                .and_modify(|existing| merge_service(existing, &svc))
                .or_insert(svc);
        }
    }

    let working_dir = Path::new(&found[0])
        .parent()
        .unwrap_or(project_root)
        .to_string_lossy()
        .into_owned();

    let project_name = explicit_name.unwrap_or_else(|| {
        Path::new(&working_dir)
            .file_name()
            .map(|n| normalize_project_name(&n.to_string_lossy()))
            .unwrap_or_else(|| "project".to_string())
    });

    Some(ComposeProject {
        project_name,
        working_dir,
        files: found,
        services: merged.into_values().collect(),
    })
}

fn collect_in_dir(dir: &Path, out: &mut Vec<String>) {
    for name in COMPOSE_CANDIDATES {
        let path = dir.join(name);
        if path.is_file() {
            out.push(path.to_string_lossy().into_owned());
        }
    }
}

fn merge_service(dst: &mut ComposeService, src: &ComposeService) {
    if src.image.is_some() {
        dst.image = src.image.clone();
    }
    if src.build.is_some() {
        dst.build = src.build.clone();
    }
    if src.container_name.is_some() {
        dst.container_name = src.container_name.clone();
    }
    if !src.ports.is_empty() {
        dst.ports.extend(src.ports.iter().cloned());
    }
    if !src.volumes.is_empty() {
        dst.volumes.extend(src.volumes.iter().cloned());
    }
    if !src.depends_on.is_empty() {
        dst.depends_on.extend(src.depends_on.iter().cloned());
    }
    if !src.profiles.is_empty() {
        dst.profiles.extend(src.profiles.iter().cloned());
    }
    if src.restart.is_some() {
        dst.restart = src.restart.clone();
    }
    if src.command.is_some() {
        dst.command = src.command.clone();
    }
}

/// Normalize a directory name the same way Docker Compose derives project names.
pub fn normalize_project_name(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Parse top-level `name:` and `services:` blocks from a Docker Compose YAML file.
pub fn parse_compose_yaml(content: &str, source_file: &str) -> (Option<String>, Vec<ComposeService>) {
    let mut project_name = None;
    let mut services = Vec::new();

    let mut in_services = false;
    let mut services_indent: usize = 0;
    let mut service_indent: Option<usize> = None;
    let mut current: Option<ComposeService> = None;
    let mut active_field: Option<(String, usize)> = None;

    for raw_line in content.lines() {
        let trimmed_start = raw_line.trim_start_matches(' ');
        if trimmed_start.is_empty() || trimmed_start.starts_with('#') {
            continue;
        }
        let indent = raw_line.len() - trimmed_start.len();
        let line = strip_inline_comment(trimmed_start).trim_end();
        if line.is_empty() {
            continue;
        }

        if indent == 0 {
            if let Some(svc) = current.take() {
                services.push(svc);
            }
            active_field = None;
            service_indent = None;
            in_services = false;

            if let Some((key, val)) = split_yaml_kv(line) {
                match key {
                    "name" if !val.is_empty() => project_name = Some(unquote(val)),
                    "services" => {
                        in_services = true;
                        services_indent = indent;
                    }
                    _ => {}
                }
            }
            continue;
        }

        if !in_services || indent <= services_indent {
            continue;
        }

        // First indented line inside `services:` establishes the service-key indent.
        let svc_ind = *service_indent.get_or_insert(indent);
        if indent == svc_ind {
            if let Some(svc) = current.take() {
                services.push(svc);
            }
            active_field = None;
            if let Some((key, _)) = split_yaml_kv(line) {
                if !key.starts_with("x-") {
                    current = Some(ComposeService {
                        name: unquote(key),
                        source_file: source_file.to_string(),
                        ..Default::default()
                    });
                }
            }
            continue;
        }

        let Some(svc) = current.as_mut() else {
            continue;
        };

        // Nested items under a multi-line field (ports, volumes, depends_on, build, profiles).
        if let Some((ref field_name, field_ind)) = active_field {
            if indent > field_ind {
                apply_nested_line(svc, field_name, line);
                continue;
            }
            active_field = None;
        }

        if let Some((key, val)) = split_yaml_kv(line) {
            let val = val.trim();
            match key {
                "image" if !val.is_empty() => svc.image = Some(unquote(val)),
                "container_name" if !val.is_empty() => svc.container_name = Some(unquote(val)),
                "restart" if !val.is_empty() => svc.restart = Some(unquote(val)),
                "command" if !val.is_empty() => svc.command = Some(unquote(val)),
                "build" => {
                    if !val.is_empty() {
                        svc.build = Some(unquote(val));
                    } else {
                        active_field = Some(("build".to_string(), indent));
                    }
                }
                "ports" => {
                    if val.starts_with('[') {
                        svc.ports.extend(parse_inline_list(val));
                    } else {
                        active_field = Some(("ports".to_string(), indent));
                    }
                }
                "volumes" => {
                    if val.starts_with('[') {
                        svc.volumes.extend(parse_inline_list(val));
                    } else {
                        active_field = Some(("volumes".to_string(), indent));
                    }
                }
                "depends_on" => {
                    if val.starts_with('[') {
                        svc.depends_on.extend(parse_inline_list(val));
                    } else {
                        active_field = Some(("depends_on".to_string(), indent));
                    }
                }
                "profiles" => {
                    if val.starts_with('[') {
                        svc.profiles.extend(parse_inline_list(val));
                    } else {
                        active_field = Some(("profiles".to_string(), indent));
                    }
                }
                _ => {}
            }
        }
    }

    if let Some(svc) = current {
        services.push(svc);
    }

    (project_name, services)
}

fn apply_nested_line(svc: &mut ComposeService, field: &str, line: &str) {
    let trimmed = line.trim();
    if let Some(item) = trimmed.strip_prefix('-') {
        let val = unquote(item.trim());
        if val.is_empty() {
            return;
        }
        match field {
            "ports" => svc.ports.push(val),
            "volumes" => svc.volumes.push(val),
            "depends_on" => svc.depends_on.push(val),
            "profiles" => svc.profiles.push(val),
            _ => {}
        }
    } else if let Some((k, v)) = split_yaml_kv(trimmed) {
        match field {
            "build" if k == "context" && !v.is_empty() => svc.build = Some(unquote(v)),
            "depends_on" if !k.is_empty() => svc.depends_on.push(unquote(k)),
            _ => {}
        }
    }
}

fn split_yaml_kv(line: &str) -> Option<(&str, &str)> {
    let idx = line.find(':')?;
    let key = line[..idx].trim();
    let rest = line[idx + 1..].trim();
    if key.is_empty() || key.starts_with('-') {
        return None;
    }
    Some((key, rest))
}

fn strip_inline_comment(s: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let bytes = s.as_bytes();
    for i in 0..bytes.len() {
        match bytes[i] {
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single => in_double = !in_double,
            b'#' if !in_single && !in_double && (i == 0 || bytes[i - 1] == b' ') => {
                return &s[..i];
            }
            _ => {}
        }
    }
    s
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

fn parse_inline_list(s: &str) -> Vec<String> {
    let inner = s.trim().trim_start_matches('[').trim_end_matches(']');
    inner
        .split(',')
        .map(unquote)
        .filter(|v| !v.is_empty())
        .collect()
}

/// Match a compose service against the live Docker container list.
pub fn match_container<'a>(
    project: &ComposeProject,
    service: &ComposeService,
    containers: &'a [ContainerInfo],
) -> Option<&'a ContainerInfo> {
    if let Some(ref cname) = service.container_name {
        if let Some(c) = containers.iter().find(|c| c.name == *cname) {
            return Some(c);
        }
    }
    containers.iter().find(|c| {
        let svc_match = c.compose_service.as_deref() == Some(service.name.as_str());
        if !svc_match {
            return false;
        }
        let dir_match = c.compose_working_dir.as_deref() == Some(project.working_dir.as_str());
        let proj_match = c.compose_project.as_deref() == Some(project.project_name.as_str());
        dir_match || proj_match
    })
}

/// True if a container belongs to the detected compose project.
pub fn belongs_to_project(project: &ComposeProject, c: &ContainerInfo) -> bool {
    if c.compose_working_dir.as_deref() == Some(project.working_dir.as_str()) {
        return true;
    }
    if c.compose_project.as_deref() == Some(project.project_name.as_str()) {
        return true;
    }
    project
        .services
        .iter()
        .any(|s| s.container_name.as_deref() == Some(c.name.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_compose_services_and_fields() {
        let yaml = r#"
name: demo-app
services:
  web:
    build:
      context: ./web
    ports:
      - "8080:80"
      - "8443:443"
    depends_on:
      - db
      - redis
    restart: unless-stopped
  db:
    image: postgres:16-alpine # pinned
    container_name: demo_pg
    volumes:
      - pgdata:/var/lib/postgresql/data
  redis:
    image: "redis:7"
    profiles: [cache, dev]
"#;
        let (name, svcs) = parse_compose_yaml(yaml, "compose.yaml");
        assert_eq!(name.as_deref(), Some("demo-app"));
        assert_eq!(svcs.len(), 3);
        assert_eq!(svcs[0].name, "web");
        assert_eq!(svcs[0].build.as_deref(), Some("./web"));
        assert_eq!(svcs[0].ports, vec!["8080:80", "8443:443"]);
        assert_eq!(svcs[0].depends_on, vec!["db", "redis"]);
        assert_eq!(svcs[0].restart.as_deref(), Some("unless-stopped"));
        assert_eq!(svcs[1].image.as_deref(), Some("postgres:16-alpine"));
        assert_eq!(svcs[1].container_name.as_deref(), Some("demo_pg"));
        assert_eq!(svcs[2].profiles, vec!["cache", "dev"]);
    }

    #[test]
    fn matches_container_by_labels_and_name() {
        let project = ComposeProject {
            project_name: "demo".into(),
            working_dir: "/work/demo".into(),
            files: vec!["/work/demo/compose.yaml".into()],
            services: vec![ComposeService {
                name: "api".into(),
                image: Some("node:20".into()),
                ..Default::default()
            }],
        };
        let c = ContainerInfo {
            id: "abc123456789".into(),
            short_id: "abc123456789".into(),
            name: "demo-api-1".into(),
            image: "node:20".into(),
            state: "running".into(),
            status: "Up 2 hours".into(),
            ports: "0.0.0.0:3000->3000/tcp".into(),
            created: "2 hours ago".into(),
            compose_project: Some("demo".into()),
            compose_service: Some("api".into()),
            compose_working_dir: Some("/work/demo".into()),
        };
        let list = [c.clone()];
        let matched = match_container(&project, &project.services[0], &list);
        assert_eq!(matched.map(|m| m.name.as_str()), Some("demo-api-1"));
        assert!(belongs_to_project(&project, &c));
    }
}
