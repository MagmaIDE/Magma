//! Plugin marketplace state and background operations (registry fetch,
//! git install, git update, and uninstall).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::runtime::BackgroundEvent;
use crate::state::Editor;

/// Async outcomes delivered from background plugin marketplace tasks.
#[derive(Debug, Clone)]
pub enum PluginMarketplaceEvent {
    RegistryLoaded {
        result: Result<Vec<install::PluginCatalogEntry>, String>,
    },
    Installed {
        key: String,
        root_dir: PathBuf,
        dest_dir: PathBuf,
        result: Result<(), String>,
    },
    Updated {
        name: String,
        result: Result<String, String>,
    },
    Uninstalled {
        name: String,
        result: Result<(), String>,
    },
}

/// Foreground state for the in-editor Plugin Marketplace UI.
#[derive(Debug, Default)]
pub struct PluginMarketplaceState {
    pub entries: Vec<install::PluginCatalogEntry>,
    pub loading: bool,
    pub loaded: bool,
    pub error: Option<String>,
    /// Plugin name (or repo URL) -> current status label ("Installing...", "Updating...", "Removing...").
    pub busy: HashMap<String, String>,
    pub status_message: Option<String>,
    pub status_is_error: bool,
    /// Monotonic counter bumped on every mutation so UI projections know when to refresh.
    pub epoch: u64,
}

impl PluginMarketplaceState {
    pub fn bump(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
    }

    pub fn set_status(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_message = Some(msg.into());
        self.status_is_error = is_error;
        self.bump();
    }

    pub fn clear_status(&mut self) {
        self.status_message = None;
        self.status_is_error = false;
        self.bump();
    }

    pub fn registry_url(options: &HashMap<String, String>) -> String {
        options
            .get("plugins-registry-url")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| install::DEFAULT_REGISTRY_URL.to_string())
    }

    pub fn user_plugins_root(options: &HashMap<String, String>) -> Option<PathBuf> {
        if let Some(configured) = options
            .get("plugins-root")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            return Some(PathBuf::from(configured));
        }
        std::env::var("HOME")
            .ok()
            .filter(|h| !h.is_empty())
            .map(|h| PathBuf::from(h).join(".config/magma/plugins"))
    }

    /// True if `plugin_root` lives inside the user's writable plugins directory.
    pub fn is_removable_path(plugin_root: &str, options: &HashMap<String, String>) -> bool {
        let Some(user_root) = Self::user_plugins_root(options) else {
            return false;
        };
        let p = Path::new(plugin_root);
        if let (Ok(cp), Ok(cr)) = (std::fs::canonicalize(p), std::fs::canonicalize(&user_root)) {
            cp != cr && cp.starts_with(&cr)
        } else {
            p != user_root && p.starts_with(&user_root)
        }
    }

    pub fn is_git_repo(plugin_root: &str) -> bool {
        !plugin_root.is_empty() && Path::new(plugin_root).join(".git").exists()
    }
}

/// Trigger a refresh of the remote (or `file://`) plugin registry catalog.
pub fn start_refresh(ed: &mut Editor) {
    if ed.plugin_marketplace.loading {
        return;
    }
    let url = PluginMarketplaceState::registry_url(&ed.options);
    ed.plugin_marketplace.loading = true;
    ed.plugin_marketplace.error = None;
    ed.plugin_marketplace.bump();

    if let Some(bg) = ed.background.clone() {
        let bg_ev = bg.clone();
        bg.spawn_blocking(move || {
            let result = install::fetch_registry(&url).map(|c| c.plugins);
            bg_ev.send_event(BackgroundEvent::PluginMarketplace(
                PluginMarketplaceEvent::RegistryLoaded { result },
            ));
        });
    } else {
        let result = install::fetch_registry(&url).map(|c| c.plugins);
        crate::runtime::handlers::plugin_marketplace::apply(
            ed,
            PluginMarketplaceEvent::RegistryLoaded { result },
        );
    }
}

/// Start cloning a plugin repository into the user's plugins directory.
pub fn start_install(
    ed: &mut Editor,
    source: String,
    name_hint: Option<String>,
) -> Result<(), String> {
    let source = source.trim().to_string();
    if source.is_empty() {
        return Err("Enter a plugin Git repository URL".into());
    }
    let root = PluginMarketplaceState::user_plugins_root(&ed.options)
        .ok_or_else(|| "No plugins directory configured (set plugins-root or $HOME)".to_string())?;
    let dir_name = install::derive_dir_name(&source, name_hint.as_deref())?;
    let key = name_hint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| dir_name.clone());

    if ed.plugin_marketplace.busy.contains_key(&key) {
        return Ok(());
    }
    let dest = root.join(&dir_name);
    if dest.exists() {
        let err = format!("Already installed at {}", dest.display());
        ed.plugin_marketplace.set_status(&err, true);
        return Err(err);
    }

    ed.plugin_marketplace
        .busy
        .insert(key.clone(), "Installing...".into());
    ed.plugin_marketplace
        .set_status(format!("Installing {key}..."), false);

    if let Some(bg) = ed.background.clone() {
        let bg_ev = bg.clone();
        let root_clone = root.clone();
        let hint_clone = name_hint.clone();
        bg.spawn_blocking(move || {
            let res =
                install::install_plugin_from_git(&source, &root_clone, hint_clone.as_deref());
            let (dest_dir, result) = match res {
                Ok(p) => (p, Ok(())),
                Err(e) => (dest, Err(e)),
            };
            bg_ev.send_event(BackgroundEvent::PluginMarketplace(
                PluginMarketplaceEvent::Installed {
                    key,
                    root_dir: root_clone,
                    dest_dir,
                    result,
                },
            ));
        });
    } else {
        let res = install::install_plugin_from_git(&source, &root, name_hint.as_deref());
        let (dest_dir, result) = match res {
            Ok(p) => (p, Ok(())),
            Err(e) => (dest, Err(e)),
        };
        crate::runtime::handlers::plugin_marketplace::apply(
            ed,
            PluginMarketplaceEvent::Installed {
                key,
                root_dir: root,
                dest_dir,
                result,
            },
        );
    }
    Ok(())
}

/// Start `git pull --ff-only` on an installed git-backed plugin.
pub fn start_update(ed: &mut Editor, name: String) -> Result<(), String> {
    if ed.plugin_marketplace.busy.contains_key(&name) {
        return Ok(());
    }
    let Some(record) = ed.plugin_registry.get(&name) else {
        return Err(format!("plugin not found: {name}"));
    };
    let dir = PathBuf::from(&record.root);
    if !dir.join(".git").exists() {
        let err = format!("{name} was not installed via git");
        ed.plugin_marketplace.set_status(&err, true);
        return Err(err);
    }
    ed.plugin_marketplace
        .busy
        .insert(name.clone(), "Updating...".into());
    ed.plugin_marketplace
        .set_status(format!("Updating {name}..."), false);

    if let Some(bg) = ed.background.clone() {
        let bg_ev = bg.clone();
        bg.spawn_blocking(move || {
            let result = install::update_plugin_git(&dir);
            bg_ev.send_event(BackgroundEvent::PluginMarketplace(
                PluginMarketplaceEvent::Updated { name, result },
            ));
        });
    } else {
        let result = install::update_plugin_git(&dir);
        crate::runtime::handlers::plugin_marketplace::apply(
            ed,
            PluginMarketplaceEvent::Updated { name, result },
        );
    }
    Ok(())
}

/// Unload an installed plugin and delete its directory from the user plugins root.
pub fn start_uninstall(ed: &mut Editor, name: String) -> Result<(), String> {
    if ed.plugin_marketplace.busy.contains_key(&name) {
        return Ok(());
    }
    let root_path = PluginMarketplaceState::user_plugins_root(&ed.options)
        .ok_or_else(|| "No user plugins directory configured".to_string())?;
    let Some(record) = ed.plugin_registry.get(&name) else {
        return Err(format!("plugin not found: {name}"));
    };
    let plugin_dir = PathBuf::from(&record.root);
    if !PluginMarketplaceState::is_removable_path(&record.root, &ed.options) {
        let err = format!(
            "cannot uninstall {name}: outside user plugins directory ({})",
            root_path.display()
        );
        ed.plugin_marketplace.set_status(&err, true);
        return Err(err);
    }

    // Tear down active contributions on the foreground thread before removing files.
    if record.loaded {
        let escaped = escape_janet_str(&name);
        if let Some(mut rt) = ed.runtime.take() {
            let _ = rt.eval_result(ed, &format!(r#"(plugin/unload "{escaped}")"#));
            ed.runtime = Some(rt);
        }
    }

    ed.plugin_marketplace
        .busy
        .insert(name.clone(), "Removing...".into());
    ed.plugin_marketplace
        .set_status(format!("Uninstalling {name}..."), false);

    if let Some(bg) = ed.background.clone() {
        let bg_ev = bg.clone();
        bg.spawn_blocking(move || {
            let result = install::uninstall_plugin_dir(&plugin_dir, &root_path);
            bg_ev.send_event(BackgroundEvent::PluginMarketplace(
                PluginMarketplaceEvent::Uninstalled { name, result },
            ));
        });
    } else {
        let result = install::uninstall_plugin_dir(&plugin_dir, &root_path);
        crate::runtime::handlers::plugin_marketplace::apply(
            ed,
            PluginMarketplaceEvent::Uninstalled { name, result },
        );
    }
    Ok(())
}

pub(crate) fn escape_janet_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}
