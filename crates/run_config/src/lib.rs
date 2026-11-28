//! Run configurations — named, editable launch definitions scoped to a
//! project.  A config spawns a program with arguments, a working directory,
//! and an environment; `build_before_run` names another config to complete
//! first.
//!
//! This crate owns the config shape and the detection-seeded defaults.  The
//! manager that loads/saves them, launches tasks, and chains a build step
//! lives in the editor and needs the task scheduler and the background
//! handle.

pub mod options;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use options::{
    OptionApply, RunOptionKind, RunOptionSpec, apply_options, format_command_preview,
    split_shell_args,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunConfig {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// Working directory; relative paths resolve against the project root.
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    /// Name of another config to run to completion first; this config only
    /// launches when that one exits 0.
    #[serde(default)]
    pub build_before_run: Option<String>,
    /// Whether a debug session can launch from this config.
    #[serde(default)]
    pub debuggable: bool,
    /// Optional toolchain id (e.g. `"rust.cargo"`) whose option schema
    /// parameterizes this configuration.
    #[serde(default)]
    pub toolchain: Option<String>,
    /// Per-config option values keyed by `RunOptionSpec::key`.
    #[serde(default)]
    pub options: HashMap<String, String>,
}

impl RunConfig {
    /// Resolve the effective `(args, env)` after applying `specs` for this
    /// config's `options`.
    pub fn resolve_invocation(
        &self,
        specs: &[&RunOptionSpec],
    ) -> (Vec<String>, HashMap<String, String>) {
        apply_options(&self.args, &self.env, &self.options, specs)
    }

    /// The DAP `launch` request arguments for this configuration, with a
    /// relative `cwd` resolved against the project `root`.
    pub fn to_launch_args(&self, root: &Path) -> serde_json::Value {
        self.to_launch_args_with_options(root, &[])
    }

    /// Like `to_launch_args`, after applying `specs` for this config's options.
    pub fn to_launch_args_with_options(
        &self,
        root: &Path,
        specs: &[&RunOptionSpec],
    ) -> serde_json::Value {
        let (args, env) = self.resolve_invocation(specs);
        let mut obj = serde_json::json!({
            "request": "launch",
            "program": self.command,
            "args": args,
            "cwd": resolve_cwd(self, root).to_string_lossy(),
            "name": self.name,
        });
        if !env.is_empty() {
            obj["env"] = serde_json::json!(env);
        }
        obj
    }
}

/// Resolve a config's working directory against the project root.  An
/// absent or blank `cwd` means the root itself; an absolute `cwd` is used
/// as-is.
pub fn resolve_cwd(cfg: &RunConfig, root: &Path) -> PathBuf {
    match cfg.cwd.as_deref().map(str::trim) {
        None | Some("") => root.to_path_buf(),
        Some(cwd) => {
            let p = Path::new(cwd);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                root.join(p)
            }
        }
    }
}

fn mk(name: &str, command: &str, args: &[&str], debuggable: bool) -> RunConfig {
    RunConfig {
        name: name.to_string(),
        command: command.to_string(),
        args: args.iter().map(|s| s.to_string()).collect(),
        cwd: None,
        env: HashMap::new(),
        build_before_run: None,
        debuggable,
        toolchain: None,
        options: HashMap::new(),
    }
}

/// Default build/test/run configs for a detected language.  Commands that
/// build themselves (`cargo run`, `npm start`, `make run`) do not chain a
/// build-first step.
pub fn defaults_for(language: &str) -> Vec<RunConfig> {
    match language {
        "rust" => vec![
            mk("build", "cargo", &["build"], false),
            mk("test", "cargo", &["test"], false),
            mk("run", "cargo", &["run"], true),
        ],
        "go" => vec![
            mk("build", "go", &["build", "./..."], false),
            mk("test", "go", &["test", "./..."], false),
            mk("run", "go", &["run", "."], false),
        ],
        "node" => vec![
            mk("build", "npm", &["run", "build"], false),
            mk("test", "npm", &["test"], false),
            mk("run", "npm", &["start"], false),
        ],
        "make" => vec![
            mk("build", "make", &[], false),
            mk("test", "make", &["test"], false),
            mk("run", "make", &["run"], false),
        ],
        "python" => vec![
            mk("test", "python", &["-m", "pytest"], false),
            mk("run", "python", &["-m", "main"], false),
        ],
        "cmake" => vec![
            mk("build", "cmake", &["--build", "build"], false),
            mk("test", "ctest", &["--test-dir", "build"], false),
        ],
        "maven" => vec![
            mk("build", "mvn", &["compile"], false),
            mk("test", "mvn", &["test"], false),
            mk("run", "mvn", &["exec:java"], false),
        ],
        "gradle" => vec![
            mk("build", "gradle", &["build"], false),
            mk("test", "gradle", &["test"], false),
            mk("run", "gradle", &["run"], false),
        ],
        _ => Vec::new(),
    }
}
