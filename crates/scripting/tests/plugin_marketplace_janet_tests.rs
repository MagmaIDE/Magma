#![cfg(feature = "janet")]

#[macro_use]
mod helpers;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "magma_mkt_janet_{tag}_{}",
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
            r#"(plugin/define
                 {{:name "{name}"
                   :version "0.1.0"
                   :entry "main.janet"
                   :description "Sample marketplace plugin"
                   :capabilities [:editor-access]}})"#
        ),
    )
    .unwrap();
    fs::write(
        dir.join("main.janet"),
        format!(r#"(command/define "{name}-ping" (fn [_] nil))"#),
    )
    .unwrap();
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
fn janet_refresh_registry_and_catalog_roundtrip() {
    janet_test!(ed, {
        let dir = tmp_dir("catalog");
        let reg = dir.join("registry.json");
        fs::write(
            &reg,
            r#"{
              "version": 1,
              "plugins": [
                {
                  "name": "demo-lang",
                  "version": "0.2.0",
                  "description": "Demo language plugin",
                  "category": "language",
                  "author": "MagmaIDE",
                  "repo": "https://github.com/MagmaIDE/plugin-demo-lang.git",
                  "homepage": "https://github.com/MagmaIDE/plugin-demo-lang",
                  "tags": ["demo", "language"],
                  "languages": ["demo"],
                  "extensions": ["dm"],
                  "capabilities": ["editor-access"],
                  "core": false
                }
              ]
            }"#,
        )
        .unwrap();

        let url = format!("file://{}", reg.display().to_string().replace('\\', "/"));
        ed.options.insert("plugins-registry-url".into(), url);

        let r = scripting::eval_result("(plugin/refresh-registry)").unwrap();
        assert_eq!(r, ":ok");
        assert_eq!(ed.plugin_marketplace.entries.len(), 1);

        let name = scripting::eval_result(r#"(get (first (plugin/catalog)) :name)"#).unwrap();
        assert_eq!(name, r#""demo-lang""#);
        let cat = scripting::eval_result(r#"(get (first (plugin/catalog)) :category)"#).unwrap();
        assert_eq!(cat, r#""language""#);
        let _ = fs::remove_dir_all(&dir);
    });
}

#[test]
fn janet_install_activate_update_and_uninstall_roundtrip() {
    janet_test!(ed, {
        let dir = tmp_dir("install");
        let upstream = dir.join("plugin-zzmkt");
        init_git_plugin(&upstream, "zzmkt");
        let root = dir.join("plugins");
        let root_str = root.to_string_lossy().replace('\\', "/");
        let src_str = upstream.to_string_lossy().replace('\\', "/");
        ed.options.insert("plugins-root".into(), root_str.clone());
        ed.runtime = Some(Box::new(scripting::JanetRuntime::new()));

        let res = scripting::eval_result(&format!(
            r#"(plugin/install-async "{src_str}" "zzmkt")"#
        ))
        .unwrap();
        assert_eq!(res, ":ok");

        let rec = ed
            .plugin_registry
            .get("zzmkt")
            .expect("zzmkt plugin discovered and registered");
        assert!(rec.loaded, "installed plugin must be enabled immediately");
        assert!(
            ed.commands.exists("zzmkt-ping"),
            "plugin entry command must be registered"
        );

        let upd = scripting::eval_result(r#"(plugin/update "zzmkt")"#).unwrap();
        assert_eq!(upd, ":ok");

        let uninst = scripting::eval_result(r#"(plugin/uninstall "zzmkt")"#).unwrap();
        assert_eq!(uninst, ":ok");
        assert!(
            ed.plugin_registry.get("zzmkt").is_none(),
            "uninstalled plugin must be unregistered"
        );
        assert!(
            !ed.commands.exists("zzmkt-ping"),
            "uninstalled plugin command must be torn down"
        );
        assert!(
            !root.join("zzmkt").exists(),
            "uninstalled plugin directory must be removed"
        );

        let _ = fs::remove_dir_all(&dir);
    });
}

#[test]
fn plugin_unregister_removes_record_and_rejects_non_core() {
    janet_test!(ed, {
        let dir = tmp_dir("unreg");
        let root = dir.join("plugins");
        let pdir = root.join("zzunreg");
        fs::create_dir_all(&pdir).unwrap();
        fs::write(
            pdir.join("manifest.janet"),
            r#"(plugin/define {:name "zzunreg" :version "0.1.0" :entry "main.janet" :capabilities [:editor-access]})"#,
        )
        .unwrap();
        fs::write(
            pdir.join("main.janet"),
            r#"(def *denied* (try (do (plugin/unregister "zzunreg") false) ([_] true)))"#,
        )
        .unwrap();

        let root_str = root.to_string_lossy().replace('\\', "/");
        scripting::eval(&format!(r#"(plugin/discover "{root_str}")"#));
        assert!(ed.plugin_registry.get("zzunreg").is_some());

        // Inside plugin execution context, plugin/unregister must be rejected.
        let loaded = scripting::eval_result(r#"(plugin/enable "zzunreg")"#).unwrap();
        assert_eq!(loaded, ":ok");
        assert_eq!(scripting::eval_result("*denied*").unwrap(), "true");
        assert!(ed.plugin_registry.get("zzunreg").is_some());

        // Core context can unload and unregister cleanly.
        assert_eq!(
            scripting::eval_result(r#"(plugin/unload "zzunreg")"#).unwrap(),
            ":ok"
        );
        assert_eq!(
            scripting::eval_result(r#"(plugin/unregister "zzunreg")"#).unwrap(),
            ":ok"
        );
        assert!(ed.plugin_registry.get("zzunreg").is_none());
        let _ = fs::remove_dir_all(&dir);
    });
}
