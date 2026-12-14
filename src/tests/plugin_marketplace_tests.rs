use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::kernel::extension::PluginRecord;
use crate::kernel::state::plugin_marketplace::{self, PluginMarketplaceState};

fn tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "magma_mkt_rust_{tag}_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn init_git_plugin(dir: &Path, name: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(
        dir.join("manifest.janet"),
        format!(
            r#"(plugin/define {{:name "{name}" :version "0.1.0" :entry "main.janet" :description "Demo plugin"}})"#
        ),
    )
    .unwrap();
    fs::write(dir.join("main.janet"), "# demo\n").unwrap();
    for args in [
        &["init", "-b", "main"][..],
        &["add", "-A"][..],
        &["commit", "-m", "init"][..],
    ] {
        let st = Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_AUTHOR_NAME", "test")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "test")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .status()
            .unwrap();
        assert!(st.success(), "git {args:?} failed");
    }
}

#[test]
fn registry_refresh_populates_entries_from_file_url() {
    let dir = tmp_dir("refresh");
    let reg = dir.join("registry.json");
    fs::write(
        &reg,
        r#"{
          "version": 1,
          "plugins": [
            {"name": "rust", "version": "0.3.0", "category": "language", "repo": "https://github.com/MagmaIDE/plugin-rust.git"},
            {"name": "ayu", "version": "0.2.0", "category": "theme", "repo": "https://github.com/MagmaIDE/plugin-ayu.git", "core": true}
          ]
        }"#,
    )
    .unwrap();

    let mut ed = crate::tests::helpers::make_editor();
    ed.options.insert(
        "plugins-registry-url".into(),
        format!("file://{}", reg.display()),
    );

    plugin_marketplace::start_refresh(&mut ed);

    assert!(ed.plugin_marketplace.loaded);
    assert!(!ed.plugin_marketplace.loading);
    assert!(ed.plugin_marketplace.error.is_none());
    assert_eq!(ed.plugin_marketplace.entries.len(), 2);
    assert_eq!(ed.plugin_marketplace.entries[0].name, "ayu");
    assert_eq!(ed.plugin_marketplace.entries[1].name, "rust");
    assert!(ed.plugin_marketplace.epoch > 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn install_update_and_uninstall_lifecycle_updates_state() {
    let dir = tmp_dir("lifecycle");
    let upstream = dir.join("plugin-sample");
    init_git_plugin(&upstream, "sample");
    let plugins_root = dir.join("user-plugins");

    let mut ed = crate::tests::helpers::make_editor();
    ed.options.insert(
        "plugins-root".into(),
        plugins_root.to_string_lossy().into_owned(),
    );

    plugin_marketplace::start_install(
        &mut ed,
        upstream.to_string_lossy().into_owned(),
        Some("sample".into()),
    )
    .unwrap();

    let installed_dir = plugins_root.join("sample");
    assert!(installed_dir.join("manifest.janet").is_file());
    assert!(!ed.plugin_marketplace.status_is_error);
    assert!(PluginMarketplaceState::is_git_repo(
        &installed_dir.to_string_lossy()
    ));
    assert!(PluginMarketplaceState::is_removable_path(
        &installed_dir.to_string_lossy(),
        &ed.options
    ));

    // Register record so update/uninstall can locate it.
    ed.plugin_registry.register(PluginRecord {
        name: "sample".into(),
        version: "0.1.0".into(),
        root: installed_dir.to_string_lossy().into_owned(),
        entry_point: "main.janet".into(),
        dependencies: Vec::new(),
        languages: Vec::new(),
        loaded: false,
        description: None,
        author: None,
        homepage: None,
        tags: Vec::new(),
        core: false,
        runtime: Default::default(),
    });

    plugin_marketplace::start_update(&mut ed, "sample".into()).unwrap();
    assert!(!ed.plugin_marketplace.status_is_error);

    plugin_marketplace::start_uninstall(&mut ed, "sample".into()).unwrap();
    assert!(!installed_dir.exists());
    assert!(ed.plugin_registry.get("sample").is_none());
    let _ = fs::remove_dir_all(&dir);
}
