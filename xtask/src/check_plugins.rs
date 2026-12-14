//! Plugin audit & validation: `cargo xtask check-plugins`.
//!
//! Validates every plugin under `plugins/` against manifest capability rules,
//! Janet file-size limits (<= 200 lines per AGENTS.md), and `grammars.lock.toml`
//! alignment, and prints a language-plugin asset coverage summary.

use std::collections::BTreeSet;
use std::path::Path;

const MAX_JANET_LINES: usize = 200;

#[derive(Default)]
pub struct AuditReport {
    pub total_plugins: usize,
    pub language_plugins: usize,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub coverage: Coverage,
}

#[derive(Default)]
pub struct Coverage {
    pub syntax: usize,
    pub folds: usize,
    pub snippets: usize,
    pub task_parser: usize,
    pub templates: usize,
    pub lsp: usize,
    pub toolchain: usize,
    pub formatter: usize,
}

pub fn check_manifest_capabilities(plugin: &str, manifest: &str) -> Vec<String> {
    let mut errs = Vec::new();
    if !manifest.contains(":name") {
        errs.push(format!("{plugin}/manifest.janet: missing :name"));
    }
    if manifest.contains(":lsp") && !manifest.contains(":process-execution") {
        errs.push(format!(
            "{plugin}/manifest.janet: declares :lsp without :process-execution capability"
        ));
    }
    errs
}

fn load_locked_grammars(root: &Path) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    let lock_path = root.join("grammars.lock.toml");
    let Ok(text) = std::fs::read_to_string(lock_path) else {
        return set;
    };
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("[grammars.")
            && let Some(name) = rest.strip_suffix(']')
        {
            set.insert(name.to_string());
        }
    }
    set
}

pub fn audit_plugins(root: &Path, plugins_override: Option<&Path>) -> AuditReport {
    let mut report = AuditReport::default();
    let locked = load_locked_grammars(root);
    let plugins_dir = plugins_override
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.join("plugins"));
    if !plugins_dir.is_dir() {
        report.warnings.push(format!(
            "no plugins directory at {} (pass --plugins-dir <path> to audit external plugins)",
            plugins_dir.display()
        ));
        return report;
    }
    let Ok(entries) = std::fs::read_dir(&plugins_dir) else {
        report
            .errors
            .push(format!("cannot read {}", plugins_dir.display()));
        return report;
    };

    let mut dirs: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();

    for dir in dirs {
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        report.total_plugins += 1;

        let manifest_path = dir.join("manifest.janet");
        let Ok(manifest) = std::fs::read_to_string(&manifest_path) else {
            report.errors.push(format!("{name}: missing manifest.janet"));
            continue;
        };
        report
            .errors
            .extend(check_manifest_capabilities(&name, &manifest));

        let main_path = dir.join("main.janet");
        let main_src = std::fs::read_to_string(&main_path).unwrap_or_default();
        if !main_path.is_file() {
            report.errors.push(format!("{name}: missing main.janet"));
        }

        // Enforce <= 200 lines on every top-level .janet file in the plugin.
        if let Ok(files) = std::fs::read_dir(&dir) {
            for f in files.flatten() {
                let p = f.path();
                if p.extension().and_then(|e| e.to_str()) == Some("janet")
                    && let Ok(src) = std::fs::read_to_string(&p)
                {
                    let lines = src.lines().count();
                    if lines > MAX_JANET_LINES {
                        let fname = p
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        report.errors.push(format!(
                            "{name}/{fname}: {lines} lines exceeds {MAX_JANET_LINES}-line Janet limit"
                        ));
                    }
                }
            }
        }

        if manifest.contains(":languages") {
            report.language_plugins += 1;
            if dir.join("syntax.scm").is_file() {
                report.coverage.syntax += 1;
            }
            if dir.join("folds.scm").is_file() {
                report.coverage.folds += 1;
            }
            if dir.join("snippets.janet").is_file() {
                report.coverage.snippets += 1;
            }
            if dir.join("task_parser.janet").is_file() {
                report.coverage.task_parser += 1;
            }
            if dir.join("project-templates").is_dir() {
                report.coverage.templates += 1;
            }
            if manifest.contains(":lsp") {
                report.coverage.lsp += 1;
            }
            if manifest.contains(":toolchain") {
                report.coverage.toolchain += 1;
            }
            if main_src.contains("formatter/register") || main_src.contains(":formatter") {
                report.coverage.formatter += 1;
            }
            if dir.join("grammars").is_dir() && !locked.is_empty() && !locked.contains(&name) {
                report.warnings.push(format!(
                    "{name}: ships grammars/ directory not listed in grammars.lock.toml"
                ));
            }
        }
    }
    report
}

pub fn run(root: &Path, plugins_override: Option<&Path>) -> i32 {
    let report = audit_plugins(root, plugins_override);
    let n = report.language_plugins;
    println!(
        "Plugin audit: {} total ({} language plugins)",
        report.total_plugins, n
    );
    println!(
        "Coverage: lsp={}/{} syntax={}/{} folds={}/{} snippets={}/{} toolchain={}/{} formatter={}/{} templates={}/{} task_parser={}/{}",
        report.coverage.lsp,
        n,
        report.coverage.syntax,
        n,
        report.coverage.folds,
        n,
        report.coverage.snippets,
        n,
        report.coverage.toolchain,
        n,
        report.coverage.formatter,
        n,
        report.coverage.templates,
        n,
        report.coverage.task_parser,
        n
    );
    for w in &report.warnings {
        eprintln!("WARN: {w}");
    }
    for e in &report.errors {
        eprintln!("ERROR: {e}");
    }
    if report.errors.is_empty() { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_missing_process_execution_for_lsp() {
        let bad = r#"(plugin/define {:name "foo" :lsp {"foo" {:markers ["x"]}} :capabilities [:editor-access]})"#;
        let errs = check_manifest_capabilities("foo", bad);
        assert_eq!(errs.len(), 1);
        assert!(errs[0].contains(":process-execution"));
    }

    #[test]
    fn accepts_valid_lsp_manifest() {
        let ok = r#"(plugin/define {:name "foo" :lsp {"foo" {:markers ["x"]}} :capabilities [:process-execution]})"#;
        assert!(check_manifest_capabilities("foo", ok).is_empty());
    }
}
