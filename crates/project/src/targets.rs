//! Dynamic run-target discovery and monorepo sub-project detection.
//!
//! Reads project manifests (`package.json`, `Makefile`, `justfile`,
//! `Cargo.toml`, `docker-compose.yml`, `pnpm-workspace.yaml`) to surface
//! runnable targets and workspace sub-projects without static per-repo config.

use std::collections::BTreeSet;
use std::path::Path;

use crate::detect::detect_language;
use crate::framework::{FrameworkRule, detect_frameworks};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredTarget {
    pub name: String,
    /// `"script"`, `"make"`, `"just"`, `"cargo-bin"`, `"docker-service"`.
    pub kind: String,
    pub command: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubProject {
    pub path: String,
    pub language: Option<String>,
    pub frameworks: Vec<String>,
}

/// Discover runnable targets from standard manifests at `root`.
pub fn discover_targets(root: &Path) -> Vec<DiscoveredTarget> {
    let mut out = Vec::new();
    discover_package_json_scripts(root, &mut out);
    discover_makefile_targets(root, &mut out);
    discover_justfile_targets(root, &mut out);
    discover_cargo_bins(root, &mut out);
    discover_docker_compose_services(root, &mut out);
    out
}

fn node_runner(root: &Path) -> &'static str {
    if root.join("pnpm-lock.yaml").exists() {
        "pnpm"
    } else if root.join("bun.lockb").exists() || root.join("bun.lock").exists() {
        "bun"
    } else if root.join("yarn.lock").exists() {
        "yarn"
    } else {
        "npm"
    }
}

fn discover_package_json_scripts(root: &Path, out: &mut Vec<DiscoveredTarget>) {
    let Ok(raw) = std::fs::read_to_string(root.join("package.json")) else {
        return;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    let Some(scripts) = val.get("scripts").and_then(|s| s.as_object()) else {
        return;
    };
    let runner = node_runner(root);
    for key in scripts.keys() {
        out.push(DiscoveredTarget {
            name: format!("script:{key}"),
            kind: "script".into(),
            command: runner.into(),
            args: vec!["run".into(), key.clone()],
            cwd: None,
            source: "package.json".into(),
        });
    }
}

fn discover_makefile_targets(root: &Path, out: &mut Vec<DiscoveredTarget>) {
    let Ok(raw) = std::fs::read_to_string(root.join("Makefile")) else {
        return;
    };
    for line in raw.lines() {
        if line.starts_with('\t') || line.starts_with(' ') || line.starts_with('#') {
            continue;
        }
        let Some((lhs, rhs)) = line.split_once(':') else {
            continue;
        };
        if rhs.starts_with('=') {
            continue;
        }
        let target = lhs.trim();
        if target.is_empty()
            || target.starts_with('.')
            || target.contains(' ')
            || target.contains('$')
            || target.contains('%')
        {
            continue;
        }
        out.push(DiscoveredTarget {
            name: format!("make:{target}"),
            kind: "make".into(),
            command: "make".into(),
            args: vec![target.into()],
            cwd: None,
            source: "Makefile".into(),
        });
    }
}

fn discover_justfile_targets(root: &Path, out: &mut Vec<DiscoveredTarget>) {
    let file = ["justfile", "Justfile", ".justfile"]
        .into_iter()
        .find(|f| root.join(f).exists());
    let Some(name) = file else {
        return;
    };
    let Ok(raw) = std::fs::read_to_string(root.join(name)) else {
        return;
    };
    for line in raw.lines() {
        if line.starts_with(' ')
            || line.starts_with('\t')
            || line.starts_with('#')
            || line.starts_with('@')
        {
            continue;
        }
        if line.contains(":=") {
            continue;
        }
        let Some((lhs, _)) = line.split_once(':') else {
            continue;
        };
        let recipe = lhs.split_whitespace().next().unwrap_or("");
        if recipe.is_empty()
            || recipe.starts_with('_')
            || matches!(recipe, "set" | "alias" | "export" | "import" | "mod")
        {
            continue;
        }
        out.push(DiscoveredTarget {
            name: format!("just:{recipe}"),
            kind: "just".into(),
            command: "just".into(),
            args: vec![recipe.into()],
            cwd: None,
            source: name.into(),
        });
    }
}

fn discover_cargo_bins(root: &Path, out: &mut Vec<DiscoveredTarget>) {
    let Ok(raw) = std::fs::read_to_string(root.join("Cargo.toml")) else {
        return;
    };
    let mut in_bin = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_bin = trimmed == "[[bin]]";
            continue;
        }
        if in_bin && let Some(rest) = trimmed.strip_prefix("name") {
            let rest = rest.trim_start();
            if let Some(val) = rest.strip_prefix('=') {
                let bin = val.trim().trim_matches('"').trim_matches('\'');
                if !bin.is_empty() {
                    out.push(DiscoveredTarget {
                        name: format!("cargo-bin:{bin}"),
                        kind: "cargo-bin".into(),
                        command: "cargo".into(),
                        args: vec!["run".into(), "--bin".into(), bin.into()],
                        cwd: None,
                        source: "Cargo.toml".into(),
                    });
                }
            }
        }
    }
}

fn discover_docker_compose_services(root: &Path, out: &mut Vec<DiscoveredTarget>) {
    let file = [
        "docker-compose.yml",
        "docker-compose.yaml",
        "compose.yml",
        "compose.yaml",
    ]
    .into_iter()
    .find(|f| root.join(f).exists());
    let Some(name) = file else {
        return;
    };
    let Ok(raw) = std::fs::read_to_string(root.join(name)) else {
        return;
    };
    let mut in_services = false;
    let mut service_indent: Option<usize> = None;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if indent == 0 {
            in_services = trimmed == "services:";
            service_indent = None;
            continue;
        }
        if !in_services {
            continue;
        }
        let target_indent = *service_indent.get_or_insert(indent);
        if indent == target_indent
            && let Some(svc) = trimmed.strip_suffix(':')
        {
            let svc = svc.trim();
            if !svc.is_empty() {
                out.push(DiscoveredTarget {
                    name: format!("docker:{svc}"),
                    kind: "docker-service".into(),
                    command: "docker".into(),
                    args: vec!["compose".into(), "up".into(), svc.into()],
                    cwd: None,
                    source: name.into(),
                });
            }
        }
    }
}

/// Discover monorepo sub-project roots declared by Cargo, npm/yarn, or pnpm workspaces.
pub fn discover_subprojects(root: &Path, custom_rules: &[FrameworkRule]) -> Vec<SubProject> {
    let mut patterns = BTreeSet::new();
    collect_cargo_members(root, &mut patterns);
    collect_package_json_workspaces(root, &mut patterns);
    collect_pnpm_workspaces(root, &mut patterns);

    let mut dirs = BTreeSet::new();
    for pat in patterns {
        expand_workspace_pattern(root, &pat, &mut dirs);
    }

    dirs.into_iter()
        .map(|rel| {
            let full = root.join(&rel);
            let language = detect_language(&full).map(str::to_string);
            let frameworks = detect_frameworks(&full, custom_rules)
                .into_iter()
                .map(|m| m.id)
                .collect();
            SubProject {
                path: rel,
                language,
                frameworks,
            }
        })
        .collect()
}

fn collect_cargo_members(root: &Path, out: &mut BTreeSet<String>) {
    let Ok(raw) = std::fs::read_to_string(root.join("Cargo.toml")) else {
        return;
    };
    let mut in_workspace = false;
    let mut in_members = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_workspace = trimmed == "[workspace]";
            in_members = false;
            continue;
        }
        if !in_workspace {
            continue;
        }
        if trimmed.starts_with("members") && trimmed.contains('[') {
            in_members = true;
        }
        if in_members {
            for part in trimmed.split('"').skip(1).step_by(2) {
                if !part.is_empty() {
                    out.insert(part.to_string());
                }
            }
            if trimmed.contains(']') {
                in_members = false;
            }
        }
    }
}

fn collect_package_json_workspaces(root: &Path, out: &mut BTreeSet<String>) {
    let Ok(raw) = std::fs::read_to_string(root.join("package.json")) else {
        return;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    let arr = val.get("workspaces").and_then(|w| {
        w.as_array()
            .or_else(|| w.get("packages").and_then(|p| p.as_array()))
    });
    if let Some(list) = arr {
        for item in list.iter().filter_map(|v| v.as_str()) {
            if !item.starts_with('!') {
                out.insert(item.to_string());
            }
        }
    }
}

fn collect_pnpm_workspaces(root: &Path, out: &mut BTreeSet<String>) {
    let Ok(raw) = std::fs::read_to_string(root.join("pnpm-workspace.yaml")) else {
        return;
    };
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix('-') {
            let item = rest.trim().trim_matches('\'').trim_matches('"');
            if !item.is_empty() && !item.starts_with('!') {
                out.insert(item.to_string());
            }
        }
    }
}

fn expand_workspace_pattern(root: &Path, pattern: &str, out: &mut BTreeSet<String>) {
    let clean = pattern.trim_end_matches('/');
    if let Some(base) = clean.strip_suffix("/*") {
        let dir = root.join(base);
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                if entry.path().is_dir()
                    && let Some(name) = entry.file_name().to_str()
                    && !name.starts_with('.')
                {
                    out.insert(format!("{base}/{name}"));
                }
            }
        }
    } else if root.join(clean).is_dir() {
        out.insert(clean.to_string());
    }
}
