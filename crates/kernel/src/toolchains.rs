//! Plugin-registered toolchains — declared build systems with detection
//! markers and named actions (build, test, run, …).
//!
//! A toolchain declaration doubles as a project-type detector: its marker
//! files recognize existing projects the same way `project::detect`'s
//! built-in table does, and its actions seed run configurations.  Declaring
//! a project type never requires the toolchain binary to be installed —
//! availability is checked separately through `project::toolchain::find`.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::run_config::{RunConfig, RunOptionSpec};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolchainAction {
    pub program: String,
    pub args: Vec<String>,
    /// Project-relative working directory; None means the project root.
    pub cwd: Option<String>,
    pub env: HashMap<String, String>,
    /// Name of another action to complete first before launching this one.
    pub build_before_run: Option<String>,
    /// Whether a debug session can launch from this action.
    pub debuggable: bool,
}

/// A manifest-pinned payload the editor can fetch when the toolchain's
/// program is missing: `{:url :sha256 :format :bin}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolchainInstall {
    pub url: String,
    pub sha256: String,
    pub format: String,
    pub bin: String,
}

#[derive(Debug, Clone)]
pub struct ToolchainInfo {
    /// Namespaced id, `<plugin>.<name>` (e.g. `"rust.cargo"`).
    pub id: String,
    /// The language projects of this toolchain detect as.
    pub language: String,
    /// Marker files (relative to a project root) recognizing this
    /// toolchain's project type.
    pub detect_markers: Vec<String>,
    /// Named actions in registration order (BTreeMap keyed by action name
    /// keeps iteration deterministic; the names are conventional:
    /// build, test, run, clean, format, lint, …).
    pub actions: BTreeMap<String, ToolchainAction>,
    /// Ordered lifecycle phase names referencing keys in `actions`.  When
    /// empty, `ordered_actions` falls back to the canonical lifecycle order.
    pub lifecycle: Vec<String>,
    /// Debug adapter id this project type debugs with, consulted by the
    /// `debug-config` command when the built-in candidates do not apply.
    pub debug_adapter: Option<String>,
    /// The plugin that registered this toolchain.
    pub owner: String,
    /// Where to fetch the toolchain from when its program is missing.
    pub install: Option<ToolchainInstall>,
    /// Typed run-config options declared by this toolchain to customize its
    /// build and run actions.
    pub options: Vec<RunOptionSpec>,
}

impl ToolchainInfo {
    /// True when at least one marker file exists at `root`.  A leading `*`
    /// matches any root entry with that suffix (e.g. `"*.nimble"`, `"*.tf"`).
    pub fn matches_root(&self, root: &Path) -> bool {
        !self.detect_markers.is_empty()
            && self.detect_markers.iter().any(|m| marker_matches(root, m))
    }

    /// Actions in lifecycle order: explicit `lifecycle` entries first (or
    /// canonical build-lifecycle order when empty), followed by any remaining
    /// actions in deterministic alphabetical order.
    pub fn ordered_actions(&self) -> Vec<(&str, &ToolchainAction)> {
        const DEFAULT_ORDER: &[&str] = &[
            "clean",
            "init",
            "configure",
            "check",
            "build",
            "test",
            "run",
            "run-release",
            "lint",
            "format",
            "plan",
        ];
        let mut out = Vec::with_capacity(self.actions.len());
        let mut seen = std::collections::HashSet::new();
        if !self.lifecycle.is_empty() {
            for name in &self.lifecycle {
                if let Some((k, v)) = self.actions.get_key_value(name)
                    && seen.insert(k.as_str())
                {
                    out.push((k.as_str(), v));
                }
            }
        } else {
            for &name in DEFAULT_ORDER {
                if let Some((k, v)) = self.actions.get_key_value(name)
                    && seen.insert(k.as_str())
                {
                    out.push((k.as_str(), v));
                }
            }
        }
        for (k, v) in &self.actions {
            if seen.insert(k.as_str()) {
                out.push((k.as_str(), v));
            }
        }
        out
    }
}

fn marker_matches(root: &Path, marker: &str) -> bool {
    if let Some(suffix) = marker.strip_prefix('*') {
        std::fs::read_dir(root)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|name| name.ends_with(suffix))
            })
    } else {
        root.join(marker).exists()
    }
}

/// Registration-order registry: earlier registrations win detection ties,
/// and plugin load order is the documented precedence.
#[derive(Debug, Default)]
pub struct ToolchainRegistry {
    toolchains: Vec<ToolchainInfo>,
}

impl ToolchainRegistry {
    pub fn register(&mut self, info: ToolchainInfo) -> Result<(), String> {
        if !valid_id(&info.id) {
            return Err(format!(
                "toolchain id {:?} is invalid: ids are `<plugin>.<name>` in lowercase letters, digits, '.', '-' and '_'",
                info.id
            ));
        }
        if info.language.is_empty() {
            return Err(format!("toolchain {}: :language is required", info.id));
        }
        if info.detect_markers.is_empty() {
            return Err(format!(
                "toolchain {}: at least one :detect marker file is required",
                info.id
            ));
        }
        if info.actions.is_empty() {
            return Err(format!(
                "toolchain {}: at least one :action is required",
                info.id
            ));
        }
        for (name, action) in &info.actions {
            if action.program.is_empty() {
                return Err(format!(
                    "toolchain {}: action {:?} has no :program",
                    info.id, name
                ));
            }
        }
        if let Some(existing) = self.get(&info.id)
            && existing.owner != info.owner
        {
            return Err(format!(
                "toolchain id {} is already registered by plugin {}",
                info.id, existing.owner
            ));
        }
        match self.toolchains.iter_mut().find(|t| t.id == info.id) {
            Some(slot) => *slot = info,
            None => self.toolchains.push(info),
        }
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&ToolchainInfo> {
        self.toolchains.iter().find(|t| t.id == id)
    }

    pub fn list(&self) -> &[ToolchainInfo] {
        &self.toolchains
    }

    pub fn count(&self) -> usize {
        self.toolchains.len()
    }

    /// The first registered toolchain whose markers exist at `root`.
    /// Built-in detection (project::detect) takes precedence over this —
    /// callers consult it only when the static table did not match, or to
    /// merge extra actions for an already-detected language.
    pub fn detect(&self, root: &Path) -> Option<&ToolchainInfo> {
        self.toolchains.iter().find(|t| t.matches_root(root))
    }

    /// Every registered toolchain whose markers exist at `root`, in
    /// registration order (monorepo-friendly: e.g. Cargo + npm + Make).
    pub fn detect_all(&self, root: &Path) -> Vec<&ToolchainInfo> {
        self.toolchains
            .iter()
            .filter(|t| t.matches_root(root))
            .collect()
    }

    /// Remove every toolchain registered by `owner`; returns how many.
    pub fn remove_owner(&mut self, owner: &str) -> usize {
        let before = self.toolchains.len();
        self.toolchains.retain(|t| t.owner != owner);
        before - self.toolchains.len()
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_'))
        && id.contains('.')
}

/// Detect the project type at `root` — built-in markers first, then
/// registered toolchains in registration order — and seed run
/// configurations from saved config, built-in defaults, and toolchain
/// actions filling the gaps.  Returns the detected language, if any.
pub fn detect_and_seed(
    root: &Path,
    toolchains: &[ToolchainInfo],
    configs: &mut crate::run_config::RunConfigManager,
) -> Option<String> {
    let static_language = crate::project::detect::detect_language(root);
    let toolchain = toolchains.iter().find(|t| t.matches_root(root));
    let language = static_language
        .map(str::to_string)
        .or_else(|| toolchain.map(|t| t.language.clone()));
    if let Some(lang) = &language {
        configs.load_or_defaults(root, lang);
    }
    if let Some(tc) = toolchain {
        merge_run_configs(&mut configs.configs, tc, configs.loaded_from_disk);
    }
    if configs.active.is_none() && !configs.configs.is_empty() {
        configs.active = ["run", "build"]
            .into_iter()
            .find(|name| configs.named(name).is_some())
            .map(str::to_string)
            .or_else(|| configs.configs.first().map(|c| c.name.clone()));
    }
    language
}

/// Directories holding downloaded toolchain binaries, newest version
/// first.  Task spawns prepend these to the child's PATH so run-config
/// actions find fetched toolchains without the user's shell PATH.
pub fn managed_bin_dirs() -> Vec<std::path::PathBuf> {
    let root = crate::state::persist::state_dir()
        .join("downloads")
        .join("toolchains");
    let Ok(toolchains) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut dirs: Vec<(std::time::SystemTime, std::path::PathBuf)> = Vec::new();
    for tc in toolchains.flatten() {
        let Ok(versions) = std::fs::read_dir(tc.path()) else {
            continue;
        };
        for v in versions.flatten() {
            let path = v.path();
            let modified = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            dirs.push((modified, path));
        }
    }
    dirs.sort_by_key(|b| std::cmp::Reverse(b.0));
    dirs.into_iter().map(|(_, p)| p).collect()
}

/// Core action names seeded into the Run Configurations list; auxiliary
/// lifecycle actions (clean, format, lint, doc, bench, …) stay in the Build
/// Tools panel unless the user explicitly promotes them.
const SEEDED_RUN_CONFIG_ACTIONS: &[&str] = &["build", "test", "run"];

/// Merge a toolchain's core run/build/test actions into a project's run
/// configurations without clobbering anything: saved configs keep priority,
/// and only `build`, `test`, `run` (plus any `build_before_run` prerequisite
/// they reference) are seeded.  When a toolchain defines none of those three
/// (e.g. a validate/plan-only CLI), its first action is seeded so the toolbar
/// still has an active configuration.  Saved user edits are never touched.
pub fn merge_run_configs(
    configs: &mut Vec<RunConfig>,
    toolchain: &ToolchainInfo,
    saved_from_disk: bool,
) {
    let mut wanted: std::collections::HashSet<&str> = toolchain
        .actions
        .keys()
        .map(String::as_str)
        .filter(|name| SEEDED_RUN_CONFIG_ACTIONS.contains(name))
        .collect();
    // Pull in any `build_before_run` prerequisite referenced by a seeded action
    // (e.g. CMake's `configure` chained before `build`) so launching works.
    let deps: Vec<&str> = wanted
        .iter()
        .filter_map(|name| toolchain.actions.get(*name)?.build_before_run.as_deref())
        .collect();
    for dep in deps {
        if toolchain.actions.contains_key(dep) {
            wanted.insert(dep);
        }
    }
    if wanted.is_empty()
        && let Some((first, _)) = toolchain.actions.iter().next()
    {
        wanted.insert(first.as_str());
    }

    for (name, action) in &toolchain.actions {
        if !wanted.contains(name.as_str()) {
            continue;
        }
        if let Some(existing) = configs.iter_mut().find(|c| &c.name == name) {
            if existing.toolchain.is_none() {
                existing.toolchain = Some(toolchain.id.clone());
            }
            if !saved_from_disk {
                if action.debuggable {
                    existing.debuggable = true;
                }
                if existing.build_before_run.is_none() && action.build_before_run.is_some() {
                    existing.build_before_run = action.build_before_run.clone();
                }
            }
            continue;
        }
        configs.push(RunConfig {
            name: name.clone(),
            command: action.program.clone(),
            args: action.args.clone(),
            cwd: action.cwd.clone(),
            env: action.env.clone(),
            build_before_run: action.build_before_run.clone(),
            debuggable: action.debuggable,
            toolchain: Some(toolchain.id.clone()),
            options: HashMap::new(),
        });
    }
}

#[cfg(test)]
mod managed_bin_dir_tests {
    use super::*;

    #[test]
    fn managed_bin_dirs_lists_download_slots_newest_first() {
        // MAGMA_DIR redirects the state dir; set it around the call so the
        // test never touches the real one.  Env is process-global — single
        // threaded here by the harness, and the value is a throwaway dir.
        let dir = std::env::temp_dir().join(format!("magma_tc_bins_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // state_dir() is <MAGMA_DIR>/magma.
        let old = dir.join("magma/downloads/toolchains/zz.tc/aaa");
        let new = dir.join("magma/downloads/toolchains/zz.tc/zzz");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        // SAFETY: test-only env mutation; the harness runs this single-threaded.
        unsafe { std::env::set_var("MAGMA_DIR", &dir) };
        let dirs = managed_bin_dirs();
        unsafe { std::env::remove_var("MAGMA_DIR") };
        assert!(
            dirs.contains(&new) && dirs.contains(&old),
            "both version slots must be listed: {dirs:?}"
        );
        let new_idx = dirs.iter().position(|p| p == &new).unwrap();
        let old_idx = dirs.iter().position(|p| p == &old).unwrap();
        assert!(
            new_idx < old_idx,
            "newest version must lead the PATH order: {dirs:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
