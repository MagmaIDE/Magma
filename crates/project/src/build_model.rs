//! Structured Cargo build-system model: workspace/package/target metadata
//! and JSON compiler diagnostic parsing (`cargo --message-format=json`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CargoTargetKind {
    Lib,
    Bin,
    Test,
    Bench,
    Example,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CargoTarget {
    pub name: String,
    pub kind: CargoTargetKind,
    pub src_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CargoPackage {
    pub name: String,
    pub manifest_path: PathBuf,
    pub targets: Vec<CargoTarget>,
    pub dependencies: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CargoBuildModel {
    pub workspace_root: PathBuf,
    pub members: Vec<String>,
    pub packages: Vec<CargoPackage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildDiagnostic {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub severity: String,
    pub code: Option<String>,
    pub message: String,
}

impl CargoBuildModel {
    /// Inspect a Cargo workspace/package root directly from `Cargo.toml`
    /// manifests and standard Cargo target layout (`src/lib.rs`, `src/main.rs`,
    /// `tests/*.rs`).
    pub fn from_root(root: &Path) -> Option<Self> {
        let manifest = root.join("Cargo.toml");
        let text = std::fs::read_to_string(&manifest).ok()?;
        let members = parse_toml_string_array(&text, "members");
        let mut packages = Vec::new();
        if let Some(pkg) = parse_package(root, &manifest, &text) {
            packages.push(pkg);
        }
        for member in &members {
            let member_dir = root.join(member);
            let member_manifest = member_dir.join("Cargo.toml");
            if let Ok(m_text) = std::fs::read_to_string(&member_manifest)
                && let Some(pkg) = parse_package(&member_dir, &member_manifest, &m_text)
            {
                packages.push(pkg);
            }
        }
        Some(Self {
            workspace_root: root.to_path_buf(),
            members,
            packages,
        })
    }

    /// Map a source file path to its owning Cargo package and target.
    pub fn target_for_file(&self, file: &Path) -> Option<(&CargoPackage, &CargoTarget)> {
        for pkg in &self.packages {
            for target in &pkg.targets {
                if target.src_path == file {
                    return Some((pkg, target));
                }
            }
            if let Some(pkg_dir) = pkg.manifest_path.parent()
                && file.starts_with(pkg_dir)
                && let Some(first) = pkg.targets.first()
            {
                return Some((pkg, first));
            }
        }
        None
    }
}

fn parse_package(dir: &Path, manifest: &Path, text: &str) -> Option<CargoPackage> {
    let mut in_package = false;
    let mut in_deps = false;
    let mut name = None;
    let mut dependencies = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
            in_deps = line == "[dependencies]" || line == "[dev-dependencies]";
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if in_package && let Some(rest) = line.strip_prefix("name") {
            if let Some((_, val)) = rest.split_once('=') {
                name = Some(val.trim().trim_matches('"').to_string());
            }
        } else if in_deps && let Some((dep, _)) = line.split_once('=') {
            let dep_name = dep.trim().to_string();
            if !dep_name.is_empty() && !dependencies.contains(&dep_name) {
                dependencies.push(dep_name);
            }
        }
    }
    let name = name?;
    let mut targets = Vec::new();
    let lib_rs = dir.join("src/lib.rs");
    if lib_rs.is_file() {
        targets.push(CargoTarget {
            name: name.clone(),
            kind: CargoTargetKind::Lib,
            src_path: lib_rs,
        });
    }
    let main_rs = dir.join("src/main.rs");
    if main_rs.is_file() {
        targets.push(CargoTarget {
            name: name.clone(),
            kind: CargoTargetKind::Bin,
            src_path: main_rs,
        });
    }
    if let Ok(entries) = std::fs::read_dir(dir.join("tests")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("rs")
                && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            {
                targets.push(CargoTarget {
                    name: stem.to_string(),
                    kind: CargoTargetKind::Test,
                    src_path: path,
                });
            }
        }
    }
    Some(CargoPackage {
        name,
        manifest_path: manifest.to_path_buf(),
        targets,
        dependencies,
    })
}

fn parse_toml_string_array(text: &str, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut collecting = false;
    for raw in text.lines() {
        let line = raw.trim();
        if !collecting {
            if let Some(rest) = line.strip_prefix(key)
                && let Some((_, after_eq)) = rest.split_once('=')
                && after_eq.contains('[')
            {
                collecting = true;
                collect_quoted(after_eq, &mut out);
                if after_eq.contains(']') {
                    break;
                }
            }
        } else {
            collect_quoted(line, &mut out);
            if line.contains(']') {
                break;
            }
        }
    }
    out
}

fn collect_quoted(line: &str, out: &mut Vec<String>) {
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut item = String::new();
            for ch in chars.by_ref() {
                if ch == '"' {
                    break;
                }
                item.push(ch);
            }
            if !item.is_empty() {
                out.push(item);
            }
        }
    }
}

/// Parse one line of `cargo --message-format=json` output into a structured
/// [`BuildDiagnostic`] (no regex scraping).
pub fn parse_cargo_json_diagnostic(line: &str) -> Option<BuildDiagnostic> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    if v.get("reason")?.as_str()? != "compiler-message" {
        return None;
    }
    let msg = v.get("message")?;
    let severity = msg.get("level")?.as_str()?.to_string();
    let message = msg.get("message")?.as_str()?.to_string();
    let code = msg
        .get("code")
        .and_then(|c| c.get("code"))
        .and_then(|c| c.as_str())
        .map(String::from);
    let spans = msg.get("spans")?.as_array()?;
    let primary = spans
        .iter()
        .find(|s| s.get("is_primary").and_then(|b| b.as_bool()) == Some(true))
        .or_else(|| spans.first())?;
    let file = primary.get("file_name")?.as_str()?.to_string();
    let line_num = primary.get("line_start")?.as_u64()? as usize;
    let col = primary.get("column_start")?.as_u64()?.saturating_sub(1) as usize;
    Some(BuildDiagnostic {
        file,
        line: line_num,
        column: col,
        severity,
        code,
        message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_cargo_model_and_maps_targets_to_source_files() {
        let dir = std::env::temp_dir().join(format!("magma_cargo_model_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("crates/core/src")).unwrap();
        std::fs::create_dir_all(dir.join("crates/core/tests")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/core\"]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("crates/core/Cargo.toml"),
            "[package]\nname = \"core\"\n\n[dependencies]\nserde = \"1\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("crates/core/src/lib.rs"), "pub fn ok() {}\n").unwrap();
        std::fs::write(dir.join("crates/core/tests/it.rs"), "#[test] fn t() {}\n").unwrap();

        let model = CargoBuildModel::from_root(&dir).expect("model");
        assert_eq!(model.members, vec!["crates/core"]);
        assert_eq!(model.packages.len(), 1);
        assert_eq!(model.packages[0].dependencies, vec!["serde"]);
        let (pkg, target) = model
            .target_for_file(&dir.join("crates/core/tests/it.rs"))
            .expect("test target");
        assert_eq!(pkg.name, "core");
        assert_eq!(target.kind, CargoTargetKind::Test);
        assert_eq!(target.name, "it");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_cargo_json_compiler_message_without_regex() {
        let line = r#"{"reason":"compiler-message","message":{"level":"error","message":"mismatched types","code":{"code":"E0308"},"spans":[{"file_name":"src/lib.rs","line_start":12,"column_start":5,"is_primary":true}]}}"#;
        let diag = parse_cargo_json_diagnostic(line).expect("diag");
        assert_eq!(diag.file, "src/lib.rs");
        assert_eq!(diag.line, 12);
        assert_eq!(diag.column, 4);
        assert_eq!(diag.severity, "error");
        assert_eq!(diag.code.as_deref(), Some("E0308"));
        assert_eq!(diag.message, "mismatched types");
    }
}
