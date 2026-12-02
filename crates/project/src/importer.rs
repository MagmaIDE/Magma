//! Project importers — build `WorkspaceSnapshot`s from filesystem layout,
//! language markers, frameworks, monorepo workspaces, and toolchains.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::detect::detect_language;
use crate::framework::{FrameworkRule, detect_frameworks};
use crate::targets::discover_subprojects;
use crate::toolchain::find_extended;
use crate::workspace_model::{
    ContentRoot, Facet, ModuleEntity, ModuleId, RootKind, ToolchainEntity, ToolchainId,
    WorkspaceSnapshot,
};

pub trait ProjectImporter: Send + Sync {
    fn id(&self) -> &'static str;
    fn import(&self, root: &Path, custom_rules: &[FrameworkRule]) -> WorkspaceSnapshot;
}

#[derive(Debug, Default)]
pub struct DefaultProjectImporter;

impl ProjectImporter for DefaultProjectImporter {
    fn id(&self) -> &'static str {
        "default"
    }

    fn import(&self, root: &Path, custom_rules: &[FrameworkRule]) -> WorkspaceSnapshot {
        let mut toolchains: Vec<ToolchainEntity> = Vec::new();
        let mut toolchain_by_lang: HashMap<String, ToolchainId> = HashMap::new();

        let mut resolve_sdk = |lang: &str| -> Option<ToolchainId> {
            if lang.is_empty() {
                return None;
            }
            if let Some(&id) = toolchain_by_lang.get(lang) {
                return Some(id);
            }
            let bin_name = primary_toolchain_binary(lang)?;
            let binary_path = find_extended(bin_name)?;
            let id = ToolchainId(toolchains.len() as u32);
            toolchains.push(ToolchainEntity {
                id,
                name: bin_name.to_string(),
                kind: lang.to_string(),
                binary_path,
                version: None,
            });
            toolchain_by_lang.insert(lang.to_string(), id);
            Some(id)
        };

        let mut modules = Vec::new();
        let root_lang = detect_language(root).unwrap_or("").to_string();
        let root_name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.to_string_lossy().into_owned());
        let root_facets = detect_frameworks(root, custom_rules)
            .into_iter()
            .map(|m| Facet {
                id: m.id,
                name: m.name,
                kind: m.kind,
                source: m.source,
            })
            .collect();

        modules.push(ModuleEntity {
            id: ModuleId(0),
            name: root_name,
            root: root.to_path_buf(),
            language: root_lang.clone(),
            content_roots: infer_content_roots(root),
            sdk: resolve_sdk(&root_lang),
            facets: root_facets,
            deps: vec![],
        });

        for sub in discover_subprojects(root, custom_rules) {
            let sub_root = root.join(&sub.path);
            let sub_lang = sub.language.unwrap_or_default();
            let sub_facets = detect_frameworks(&sub_root, custom_rules)
                .into_iter()
                .map(|m| Facet {
                    id: m.id,
                    name: m.name,
                    kind: m.kind,
                    source: m.source,
                })
                .collect();
            let id = ModuleId(modules.len() as u32);
            modules.push(ModuleEntity {
                id,
                name: sub.path,
                root: sub_root.clone(),
                language: sub_lang.clone(),
                content_roots: infer_content_roots(&sub_root),
                sdk: resolve_sdk(&sub_lang),
                facets: sub_facets,
                deps: vec![],
            });
        }

        WorkspaceSnapshot {
            generation: 0,
            root: root.to_path_buf(),
            modules,
            libraries: vec![],
            toolchains,
        }
    }
}

fn primary_toolchain_binary(language: &str) -> Option<&'static str> {
    match language {
        "rust" => Some("cargo"),
        "go" => Some("go"),
        "node" => Some("node"),
        "python" => Some("python3"),
        "cmake" => Some("cmake"),
        "make" => Some("make"),
        "maven" => Some("mvn"),
        "gradle" => Some("gradle"),
        _ => None,
    }
}

pub fn infer_content_roots(module_root: &Path) -> Vec<ContentRoot> {
    let mut roots = Vec::new();
    let candidates: &[(&str, RootKind)] = &[
        ("src", RootKind::Source),
        ("lib", RootKind::Source),
        ("app", RootKind::Source),
        ("tests", RootKind::Test),
        ("test", RootKind::Test),
        ("__tests__", RootKind::Test),
        ("resources", RootKind::Resource),
        ("assets", RootKind::Resource),
        ("target", RootKind::Excluded),
        ("node_modules", RootKind::Excluded),
        ("dist", RootKind::Excluded),
        ("build", RootKind::Excluded),
        (".git", RootKind::Excluded),
    ];
    for &(rel, kind) in candidates {
        let p: PathBuf = module_root.join(rel);
        if p.is_dir() {
            roots.push(ContentRoot { path: p, kind });
        }
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_importer_discovers_monorepo_modules_roots_and_facets() {
        let tmp = std::env::temp_dir().join(format!("magma_ws_import_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("src")).unwrap();
        std::fs::create_dir_all(tmp.join("target")).unwrap();
        std::fs::create_dir_all(tmp.join("crates/core/src")).unwrap();
        std::fs::create_dir_all(tmp.join("crates/core/tests")).unwrap();
        std::fs::write(
            tmp.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/*\"]\n",
        )
        .unwrap();
        std::fs::write(
            tmp.join("crates/core/Cargo.toml"),
            "[package]\nname = \"core\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();

        let ws = DefaultProjectImporter.import(&tmp, &[]);
        assert_eq!(ws.modules.len(), 2);
        assert_eq!(ws.modules[0].language, "rust");
        assert_eq!(ws.modules[1].name, "crates/core");
        assert_eq!(ws.modules[1].language, "rust");
        assert_eq!(
            ws.root_kind_for_path(&tmp.join("crates/core/tests/foo.rs")),
            Some(RootKind::Test)
        );
        assert!(ws.is_excluded(&tmp.join("target/debug/bin")));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
