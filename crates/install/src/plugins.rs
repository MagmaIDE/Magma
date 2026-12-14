//! Plugin registry catalog fetching and git-based plugin install/update/uninstall.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const DEFAULT_REGISTRY_URL: &str =
    "https://raw.githubusercontent.com/MagmaIDE/plugin-registry/main/registry.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginCatalog {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub plugins: Vec<PluginCatalogEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginCatalogEntry {
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub author: String,
    pub repo: String,
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub core: bool,
}

pub fn parse_registry(json: &str) -> Result<PluginCatalog, String> {
    let mut catalog: PluginCatalog =
        serde_json::from_str(json).map_err(|e| format!("invalid registry JSON: {e}"))?;
    catalog.plugins.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(catalog)
}

pub fn fetch_registry(url: &str) -> Result<PluginCatalog, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("plugin registry URL is empty".into());
    }
    if let Some(path) = trimmed.strip_prefix("file://") {
        let body = fs::read_to_string(path)
            .map_err(|e| format!("cannot read registry file {path}: {e}"))?;
        return parse_registry(&body);
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .build();
    let resp = agent
        .get(trimmed)
        .call()
        .map_err(|e| format!("failed to fetch plugin registry: {e}"))?;
    let body = resp
        .into_string()
        .map_err(|e| format!("failed to read plugin registry response: {e}"))?;
    parse_registry(&body)
}

pub fn derive_dir_name(source: &str, name_hint: Option<&str>) -> Result<String, String> {
    let raw = if let Some(hint) = name_hint.map(str::trim).filter(|s| !s.is_empty()) {
        hint.to_string()
    } else {
        let norm = source.trim().replace('\\', "/");
        let trimmed = norm.trim_end_matches('/');
        let seg = trimmed
            .rsplit('/')
            .next()
            .unwrap_or("")
            .trim_end_matches(".git");
        seg.to_string()
    };
    if raw.is_empty()
        || raw == "."
        || raw == ".."
        || raw.contains('/')
        || raw.contains('\\')
        || raw.contains('\0')
    {
        return Err(format!("invalid plugin directory name '{raw}'"));
    }
    Ok(raw)
}

pub fn install_plugin_from_git(
    source: &str,
    plugins_root: &Path,
    name_hint: Option<&str>,
) -> Result<PathBuf, String> {
    let source = source.trim();
    if source.is_empty() {
        return Err("plugin repository URL is empty".into());
    }
    let dir_name = derive_dir_name(source, name_hint)?;
    fs::create_dir_all(plugins_root)
        .map_err(|e| format!("cannot create plugins directory {}: {e}", plugins_root.display()))?;
    let dest = plugins_root.join(&dir_name);
    if dest.exists() {
        return Err(format!("plugin already installed at {}", dest.display()));
    }
    let out = Command::new("git")
        .args(["clone", "--depth", "1", source])
        .arg(&dest)
        .output()
        .map_err(|e| format!("failed to run git clone: {e}"))?;
    if !out.status.success() {
        let _ = fs::remove_dir_all(&dest);
        let stderr = String::from_utf8_lossy(&out.stderr);
        let msg = stderr.trim();
        let detail = if msg.is_empty() {
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        } else {
            msg.chars().take(240).collect()
        };
        return Err(format!("git clone failed: {detail}"));
    }
    if !dest.join("manifest.janet").is_file() {
        let _ = fs::remove_dir_all(&dest);
        return Err("cloned repository does not contain a manifest.janet".into());
    }
    Ok(dest)
}

pub fn update_plugin_git(plugin_dir: &Path) -> Result<String, String> {
    if !plugin_dir.join(".git").exists() {
        return Err("plugin is not a git repository".into());
    }
    let out = Command::new("git")
        .arg("-C")
        .arg(plugin_dir)
        .args(["pull", "--ff-only"])
        .output()
        .map_err(|e| format!("failed to run git pull: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "git pull failed: {}",
            stderr.trim().chars().take(240).collect::<String>()
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(if stdout.is_empty() {
        "Updated".into()
    } else {
        stdout.lines().next().unwrap_or("Updated").to_string()
    })
}

pub fn uninstall_plugin_dir(plugin_dir: &Path, plugins_root: &Path) -> Result<(), String> {
    if !plugin_dir.exists() {
        return Err(format!("plugin directory not found: {}", plugin_dir.display()));
    }
    let canon_root = fs::canonicalize(plugins_root)
        .map_err(|e| format!("cannot resolve plugins root {}: {e}", plugins_root.display()))?;
    let canon_dir = fs::canonicalize(plugin_dir)
        .map_err(|e| format!("cannot resolve plugin path {}: {e}", plugin_dir.display()))?;
    if canon_dir == canon_root || !canon_dir.starts_with(&canon_root) {
        return Err(format!(
            "refusing to delete plugin outside user plugins directory ({})",
            canon_root.display()
        ));
    }
    fs::remove_dir_all(&canon_dir)
        .map_err(|e| format!("failed to remove {}: {e}", canon_dir.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("magma_plugin_install_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn init_fake_plugin_repo(dir: &Path, name: &str, version: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(
            dir.join("manifest.janet"),
            format!(r#"(plugin/define {{:name "{name}" :version "{version}" :entry "main.janet"}})"#),
        )
        .unwrap();
        fs::write(dir.join("main.janet"), "# entry\n").unwrap();
        let run = |args: &[&str]| {
            let status = Command::new("git")
                .args(args)
                .current_dir(dir)
                .env("GIT_AUTHOR_NAME", "test")
                .env("GIT_AUTHOR_EMAIL", "test@example.com")
                .env("GIT_COMMITTER_NAME", "test")
                .env("GIT_COMMITTER_EMAIL", "test@example.com")
                .status()
                .unwrap();
            assert!(status.success(), "git {args:?} failed");
        };
        run(&["init", "-b", "main"]);
        run(&["add", "-A"]);
        run(&["commit", "-m", "init"]);
    }

    #[test]
    fn parse_and_fetch_file_registry_sorts_entries() {
        let dir = tmp_dir("reg");
        let reg_path = dir.join("registry.json");
        fs::write(
            &reg_path,
            r#"{
              "version": 1,
              "plugins": [
                {"name": "zig", "version": "0.1.0", "category": "language", "repo": "https://example.com/zig.git"},
                {"name": "ayu", "version": "0.2.0", "category": "theme", "repo": "https://example.com/ayu.git", "core": true}
              ]
            }"#,
        )
        .unwrap();
        let url = format!("file://{}", reg_path.display());
        let catalog = fetch_registry(&url).unwrap();
        assert_eq!(catalog.version, 1);
        assert_eq!(catalog.plugins.len(), 2);
        assert_eq!(catalog.plugins[0].name, "ayu");
        assert!(catalog.plugins[0].core);
        assert_eq!(catalog.plugins[1].name, "zig");
    }

    #[test]
    fn derive_dir_name_rejects_traversal() {
        assert_eq!(
            derive_dir_name("https://github.com/MagmaIDE/plugin-rust.git", Some("rust")).unwrap(),
            "rust"
        );
        assert_eq!(
            derive_dir_name("https://github.com/MagmaIDE/plugin-rust.git", None).unwrap(),
            "plugin-rust"
        );
        assert!(derive_dir_name("https://example.com/x.git", Some("../evil")).is_err());
        assert!(derive_dir_name("https://example.com/x.git", Some("a/b")).is_err());
    }

    #[test]
    fn install_update_and_uninstall_git_plugin_roundtrip() {
        let dir = tmp_dir("roundtrip");
        let upstream = dir.join("upstream-demo");
        init_fake_plugin_repo(&upstream, "demo", "0.1.0");
        let root = dir.join("plugins");

        let installed =
            install_plugin_from_git(&upstream.to_string_lossy(), &root, Some("demo")).unwrap();
        assert_eq!(installed, root.join("demo"));
        assert!(installed.join("manifest.janet").is_file());

        // Second install fails cleanly.
        assert!(install_plugin_from_git(&upstream.to_string_lossy(), &root, Some("demo")).is_err());

        // Push a new commit to upstream and update.
        fs::write(upstream.join("extra.txt"), "v2").unwrap();
        let status = Command::new("git")
            .args(["add", "-A"])
            .current_dir(&upstream)
            .status()
            .unwrap();
        assert!(status.success());
        let status = Command::new("git")
            .args(["commit", "-m", "v2"])
            .current_dir(&upstream)
            .env("GIT_AUTHOR_NAME", "test")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "test")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .status()
            .unwrap();
        assert!(status.success());

        let msg = update_plugin_git(&installed).unwrap();
        assert!(!msg.is_empty());
        assert!(installed.join("extra.txt").is_file());

        // Refuses to delete paths outside plugins_root.
        assert!(uninstall_plugin_dir(&upstream, &root).is_err());
        assert!(upstream.exists());

        // Deletes path inside plugins_root.
        uninstall_plugin_dir(&installed, &root).unwrap();
        assert!(!installed.exists());
    }
}
