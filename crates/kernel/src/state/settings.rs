//! Persistent user settings (`settings.json` in the config dir).  Options
//! under secret prefixes are handed to the secrets file
//! (`super::secrets`), never written here.

use std::path::{Path, PathBuf};

const SETTINGS_FILE: &str = "settings.json";
/// Options under these prefixes carry secrets: they are stored in the
/// secrets file, never in the settings file.
const SECRET_PREFIX: &str = "agent.api-key.";
const OAUTH_PREFIX: &str = "agent.oauth.";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PersistedKeybind {
    pub layer: String,
    #[serde(default)]
    pub old_key: String,
    pub new_key: String,
    pub command: String,
}

const SETTINGS_SCHEMA_VERSION: u32 = 1;

fn default_settings_schema_version() -> u32 {
    SETTINGS_SCHEMA_VERSION
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct PersistedSettings {
    #[serde(default = "default_settings_schema_version")]
    schema_version: u32,
    #[serde(default)]
    options: std::collections::HashMap<String, String>,
    #[serde(default)]
    data_sources: Vec<crate::storage::workspace::PersistedDataSource>,
    #[serde(default)]
    keybinds: Vec<PersistedKeybind>,
}

fn is_secret_option(name: &str) -> bool {
    name.starts_with(SECRET_PREFIX) || name.starts_with(OAUTH_PREFIX)
}

/// The user config directory (~/.config/magma), creating it if needed.
pub fn config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("MAGMA_CONFIG_DIR") {
        logging::LogErr::log_err(std::fs::create_dir_all(&dir));
        return PathBuf::from(dir);
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let dir = if home.is_empty() {
        PathBuf::from("~/.config/magma")
    } else {
        PathBuf::from(home).join(".config").join("magma")
    };
    logging::LogErr::log_err(std::fs::create_dir_all(&dir));
    dir
}

/// Merge persisted settings and stored secrets into the editor's options.
/// Runs before the Janet user config so `init.janet` can override.
pub fn load_settings(ed: &mut super::Editor) {
    load_settings_from(&config_dir(), ed);
}

pub fn load_settings_from(dir: &Path, ed: &mut super::Editor) {
    let Ok(content) = std::fs::read_to_string(dir.join(SETTINGS_FILE)) else {
        return;
    };
    let Ok(settings) = serde_json::from_str::<PersistedSettings>(&content) else {
        return;
    };
    for (name, value) in settings.options {
        ed.options.insert(name, value);
    }
    for (account, secret) in super::secrets::load_all(dir) {
        if is_secret_option(&account) {
            ed.options.insert(account, secret);
        }
    }
    // Restored credentials become connections; the model catalogs refresh
    // lazily once the Agent panel is visible.
    ed.agent_connections.sync_from_options(&ed.options);
    if !settings.data_sources.is_empty() {
        ed.db.sources = settings
            .data_sources
            .iter()
            .filter_map(|src| {
                let kind = db::DriverKind::parse(&src.kind)?;
                let host = if src.host.is_empty() {
                    src.path.clone().unwrap_or_default()
                } else {
                    src.host.clone()
                };
                Some(db::DataSource {
                    id: src.id,
                    name: src.name.clone(),
                    kind,
                    host,
                    port: if src.port == 0 {
                        kind.default_port()
                    } else {
                        src.port
                    },
                    database: src.database.clone(),
                    user: src.user.clone(),
                    ssl_mode: db::SslMode::parse(&src.ssl_mode).unwrap_or_default(),
                    trust_cert: src.trust_cert,
                    save_password: src.save_password,
                    url: src.url.clone(),
                })
            })
            .collect();
        ed.db.next_id_after_restore();
    }
    if !settings.keybinds.is_empty() {
        ed.user_keybinds = settings.keybinds;
        apply_user_keybinds(ed);
    }
}

/// Apply persisted user keybinding overrides to the live keymap manager.
pub fn apply_user_keybinds(ed: &mut super::Editor) {
    for kb in &ed.user_keybinds {
        if kb.layer.is_empty() || kb.layer == "global" {
            if !kb.old_key.is_empty() {
                ed.keymaps.unset(&kb.old_key);
            }
            ed.keymaps.set(&kb.new_key, &kb.command);
        } else {
            if !kb.old_key.is_empty() {
                ed.keymaps.unset_layer(&kb.layer, &kb.old_key);
            }
            ed.keymaps.set_layer(&kb.layer, &kb.new_key, &kb.command);
        }
    }
}

/// Snapshot of settings ready to be serialized off the foreground thread.
struct SettingsSnapshot {
    dir: PathBuf,
    options: std::collections::HashMap<String, String>,
    data_sources: Vec<crate::storage::workspace::PersistedDataSource>,
    keybinds: Vec<PersistedKeybind>,
}

fn snapshot_settings(dir: PathBuf, ed: &super::Editor) -> SettingsSnapshot {
    let data_sources = ed
        .db
        .sources
        .iter()
        .map(|src| crate::storage::workspace::PersistedDataSource {
            id: src.id,
            name: src.name.clone(),
            kind: src.kind.as_str().to_string(),
            host: src.host.clone(),
            port: src.port,
            database: src.database.clone(),
            user: src.user.clone(),
            ssl_mode: src.ssl_mode.as_str().to_string(),
            trust_cert: src.trust_cert,
            save_password: src.save_password,
            url: src.url.clone(),
            path: None,
        })
        .collect();
    SettingsSnapshot {
        dir,
        options: ed.options.clone(),
        data_sources,
        keybinds: ed.user_keybinds.clone(),
    }
}

fn write_snapshot(snap: SettingsSnapshot) {
    logging::LogErr::log_err(std::fs::create_dir_all(&snap.dir));
    let mut file_options = std::collections::HashMap::new();
    // Rewriting the whole file: data-source passwords and anything else
    // already stored survive untouched, dropped agent secrets fall away.
    let mut stored_secrets = super::secrets::load_all(&snap.dir);
    stored_secrets.retain(|account, _| !is_secret_option(account));
    for (name, value) in &snap.options {
        if is_secret_option(name) {
            if !value.is_empty() {
                stored_secrets.insert(name.clone(), value.clone());
            }
            continue;
        }
        file_options.insert(name.clone(), value.clone());
    }
    super::secrets::save_all(&snap.dir, &stored_secrets);
    let settings = PersistedSettings {
        schema_version: SETTINGS_SCHEMA_VERSION,
        options: file_options,
        data_sources: snap.data_sources,
        keybinds: snap.keybinds,
    };
    if let Ok(content) = serde_json::to_string_pretty(&settings) {
        write_private(&snap.dir.join(SETTINGS_FILE), &content);
    }
}

/// Write current options and keybinds to the settings file and sync secrets
/// to the secrets file.  Offloads disk I/O to the maintenance lane when a
/// background runtime is active so the UI thread never blocks.
pub fn save_settings(ed: &super::Editor) {
    let snap = snapshot_settings(config_dir(), ed);
    if let Some(bg) = &ed.background {
        bg.spawn_on(bgpool::Lane::Maintenance, Some("save-settings"), move || {
            write_snapshot(snap);
        });
    } else {
        write_snapshot(snap);
    }
}

pub fn save_settings_to(dir: &Path, ed: &super::Editor) {
    write_snapshot(snapshot_settings(dir.to_path_buf(), ed));
}

/// Secrets sit in the same directory; write atomically (temp + fsync + rename)
/// and keep owner-only permissions where the OS supports mode bits.
pub(crate) fn write_private(path: &Path, content: &str) {
    let tmp = path.with_extension("json.tmp");
    #[cfg(unix)]
    {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt;
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
        {
            if let Err(e) = file
                .write_all(content.as_bytes())
                .and_then(|()| file.sync_all())
                .and_then(|()| std::fs::rename(&tmp, path))
            {
                let _ = std::fs::remove_file(&tmp);
                logging::error!("cannot write {}: {e}", path.display());
            }
            return;
        }
    }
    if let Err(e) = fs::atomic_write(&path.to_string_lossy(), content) {
        logging::error!("cannot write {}: {e}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor_with_options(pairs: &[(&str, &str)]) -> super::super::Editor {
        let mut ed =
            super::super::Editor::new(Box::new(crate::storage::disk::DiskFileSystem::new()));
        for (name, value) in pairs {
            ed.options.insert(name.to_string(), value.to_string());
        }
        ed
    }

    #[test]
    fn settings_round_trip_without_secrets() {
        let dir = std::env::temp_dir().join(format!("magma-settings-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ed = editor_with_options(&[("gui-theme", "dracula"), ("scrolloff", "5")]);
        save_settings_to(&dir, &ed);

        let mut restored = editor_with_options(&[]);
        load_settings_from(&dir, &mut restored);
        assert_eq!(
            restored.options.get("gui-theme").map(String::as_str),
            Some("dracula")
        );
        assert_eq!(
            restored.options.get("scrolloff").map(String::as_str),
            Some("5")
        );

        let raw = std::fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap();
        assert!(
            !raw.contains("api-key"),
            "secret accounts must not leak into the file"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn secrets_live_in_their_own_file_and_round_trip() {
        const TEST_ACCOUNT: &str = "agent.api-key.zctestprovider";
        let dir = std::env::temp_dir().join(format!("magma-secrets-file-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ed = editor_with_options(&[(TEST_ACCOUNT, "sk-test"), ("agent.provider", "openai")]);
        save_settings_to(&dir, &ed);

        let raw = std::fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap();
        assert!(!raw.contains("sk-test"), "secret value must not leak into settings");
        assert!(!raw.contains(TEST_ACCOUNT), "secret account must not leak into settings");
        let secrets = std::fs::read_to_string(dir.join("secrets.json")).unwrap();
        assert!(secrets.contains("sk-test"));

        let mut restored = editor_with_options(&[]);
        load_settings_from(&dir, &mut restored);
        assert_eq!(
            restored.options.get(TEST_ACCOUNT).map(String::as_str),
            Some("sk-test")
        );
        assert_eq!(
            restored.options.get("agent.provider").map(String::as_str),
            Some("openai")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn removing_a_secret_option_drops_it_from_the_secrets_file() {
        const TEST_ACCOUNT: &str = "agent.oauth.zctestprovider";
        let dir =
            std::env::temp_dir().join(format!("magma-secrets-drop-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ed = editor_with_options(&[(TEST_ACCOUNT, "tok")]);
        save_settings_to(&dir, &ed);

        let ed = editor_with_options(&[]);
        save_settings_to(&dir, &ed);
        let secrets = super::super::secrets::load_all(&dir);
        assert!(!secrets.contains_key(TEST_ACCOUNT));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_round_trip_persists_data_sources() {
        let dir = std::env::temp_dir().join(format!("magma-db-settings-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut ed = editor_with_options(&[]);
        ed.db.add_source(db::DataSource {
            id: 0,
            name: "local-pg".into(),
            kind: db::DriverKind::Postgres,
            host: "localhost".into(),
            port: 0,
            database: "app".into(),
            user: "postgres".into(),
            ssl_mode: db::SslMode::Prefer,
            trust_cert: true,
            save_password: true,
            url: None,
        });
        save_settings_to(&dir, &ed);

        let mut restored = editor_with_options(&[]);
        load_settings_from(&dir, &mut restored);
        assert_eq!(restored.db.sources.len(), 1);
        assert_eq!(restored.db.sources[0].name, "local-pg");
        assert_eq!(restored.db.sources[0].port, 5432);
        assert!(restored.db.sources[0].trust_cert);
        assert_eq!(restored.db.active, Some(restored.db.sources[0].id));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
