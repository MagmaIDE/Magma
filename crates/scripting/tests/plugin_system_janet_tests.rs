#[macro_use]
mod helpers;

use std::io::Write as _;

// Unique per-test plugin roots so tests never collide with each other or
// with the user's ~/.config/magma/plugins.
fn plugin_root(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "magma_plugin_{}_{}_{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_file(path: &std::path::Path, content: &str) {
    let mut f = std::fs::File::create(path).unwrap();
    f.write_all(content.as_bytes()).unwrap();
}

fn root_str(path: &std::path::Path) -> String {
    path.to_str().unwrap().replace('\\', "/")
}

// ── plugin/register ───────────────────────────────────────────────────────────

#[test]
fn plugin_register_returns_ok() {
    janet_test!(ed, {
        let result = scripting::eval_result(
            r#"(plugin/register "zz-test-a" "1.0" "/tmp/a" "main.janet" @[] @[] @[])"#,
        )
        .unwrap_or_default();
        assert_eq!(result, ":ok");
    });
}

#[test]
fn plugin_register_is_listed_with_fields() {
    janet_test!(ed, {
        scripting::eval(
            r#"(plugin/register "zz-test-listed" "2.1" "/tmp/l" "entry.janet" @["dep"] @["rust"] @[:editor-access])"#,
        );
        let result = scripting::eval_result(
            r#"(let [p (plugin/status "zz-test-listed")]
                 (string (get p :version) "|"
                         (get p :entry) "|"
                         (length (get p :deps)) "|"
                         (length (get p :languages)) "|"
                         (length (get p :capabilities))))"#,
        )
        .unwrap_or_default();
        assert_eq!(result, r#""2.1|entry.janet|1|1|1""#);
    });
}

#[test]
fn plugin_status_nil_for_unknown() {
    janet_test!(ed, {
        let result = scripting::eval_result(r#"(type (plugin/status "zz-test-never-registered"))"#)
            .unwrap_or_default();
        assert_eq!(result, ":nil");
    });
}

// ── plugin/load ───────────────────────────────────────────────────────────────

#[test]
fn plugin_load_evaluates_entry_and_marks_loaded() {
    janet_test!(ed, {
        let root = plugin_root("load");
        write_file(
            &root.join("main.janet"),
            "(plugin-state/set \"zz-load-hit\" \"yes\")",
        );
        scripting::eval(&format!(
            r#"(plugin/register "zz-test-load" "1.0" "{}" "main.janet" @[] @[] @[])"#,
            root_str(&root)
        ));
        let result = scripting::eval_result(r#"(plugin/load "zz-test-load")"#).unwrap_or_default();
        assert_eq!(result, ":ok");
        let status =
            scripting::eval_result(r#"(string (get (plugin/status "zz-test-load") :loaded))"#)
                .unwrap_or_default();
        assert_eq!(status, r#""true""#);
        let side_effect =
            scripting::eval_result(r#"(plugin-state/get "zz-load-hit")"#).unwrap_or_default();
        assert!(
            side_effect.contains("yes"),
            "entry did not run: {side_effect}"
        );
        std::fs::remove_dir_all(&root).ok();
    });
}

#[test]
fn plugin_load_error_for_missing_entry() {
    janet_test!(ed, {
        scripting::eval(
            r#"(plugin/register "zz-test-missing" "1.0" "/tmp/definitely-not-here" "main.janet" @[] @[] @[])"#,
        );
        let result =
            scripting::eval_result(r#"(plugin/load "zz-test-missing")"#).unwrap_or_default();
        assert_eq!(result, ":error");
    });
}

// ── dependency resolution ─────────────────────────────────────────────────────

#[test]
fn enable_loads_dependencies_first() {
    janet_test!(ed, {
        let root = plugin_root("deps");
        let dep = root.join("dep-plugin");
        let main = root.join("main-plugin");
        std::fs::create_dir_all(&dep).unwrap();
        std::fs::create_dir_all(&main).unwrap();
        write_file(
            &dep.join("main.janet"),
            "(plugin-state/set \"zz-dep-loaded\" \"1\")",
        );
        write_file(
            &main.join("main.janet"),
            "(plugin-state/set \"zz-main-loaded\" \"1\")",
        );
        scripting::eval(&format!(
            r#"(do (plugin/register "zz-test-dep" "1.0" "{}" "main.janet" @[] @[] @[])
                  (plugin/register "zz-test-main" "1.0" "{}" "main.janet" @["zz-test-dep"] @[] @[]))"#,
            root_str(&dep),
            root_str(&main)
        ));
        let result =
            scripting::eval_result(r#"(plugin/enable "zz-test-main")"#).unwrap_or_default();
        assert_eq!(result, ":ok");
        let both = scripting::eval_result(
            r#"(string (get (plugin/status "zz-test-dep") :loaded) "|"
                    (get (plugin/status "zz-test-main") :loaded))"#,
        )
        .unwrap_or_default();
        assert_eq!(both, r#""true|true""#);
        std::fs::remove_dir_all(&root).ok();
    });
}

#[test]
fn enable_reports_unknown_dependency() {
    janet_test!(ed, {
        scripting::eval(
            r#"(plugin/register "zz-test-orphan" "1.0" "/tmp/o" "main.janet" @["zz-test-ghost"] @[] @[])"#,
        );
        let result =
            scripting::eval_result(r#"(plugin/enable "zz-test-orphan")"#).unwrap_or_default();
        assert!(
            result.contains("not found"),
            "expected not-found error, got: {result}"
        );
    });
}

#[test]
fn enable_detects_dependency_cycles() {
    janet_test!(ed, {
        scripting::eval(
            r#"(do (plugin/register "zz-test-cyc-a" "1.0" "/tmp/ca" "main.janet" @["zz-test-cyc-b"] @[] @[])
                  (plugin/register "zz-test-cyc-b" "1.0" "/tmp/cb" "main.janet" @["zz-test-cyc-a"] @[] @[]))"#,
        );
        let result =
            scripting::eval_result(r#"(plugin/enable "zz-test-cyc-a")"#).unwrap_or_default();
        assert!(
            result.contains("cycle"),
            "expected cycle error, got: {result}"
        );
    });
}

// ── capability enforcement ────────────────────────────────────────────────────

#[test]
fn undeclared_capability_denied_during_load() {
    janet_test!(ed, {
        let root = plugin_root("caps");
        write_file(&root.join("main.janet"), "(fs/cwd)");
        scripting::eval(&format!(
            r#"(plugin/register "zz-test-nocap" "1.0" "{}" "main.janet" @[] @[] @[])"#,
            root_str(&root)
        ));
        let result = scripting::eval_result(r#"(plugin/load "zz-test-nocap")"#).unwrap_or_default();
        assert_eq!(result, ":error", "fs/cwd should fail without :filesystem");
        std::fs::remove_dir_all(&root).ok();
    });
}

#[test]
fn declared_capability_allowed_during_load() {
    janet_test!(ed, {
        let root = plugin_root("caps-ok");
        write_file(&root.join("main.janet"), "(fs/cwd)");
        scripting::eval(&format!(
            r#"(plugin/register "zz-test-cap" "1.0" "{}" "main.janet" @[] @[] @[:filesystem])"#,
            root_str(&root)
        ));
        let result = scripting::eval_result(r#"(plugin/load "zz-test-cap")"#).unwrap_or_default();
        assert_eq!(
            result, ":ok",
            "fs/cwd should pass with :filesystem declared"
        );
        std::fs::remove_dir_all(&root).ok();
    });
}

// ── discovery ─────────────────────────────────────────────────────────────────

#[test]
fn discover_registers_manifest_plugins_only() {
    janet_test!(ed, {
        let root = plugin_root("disc");
        let full = root.join("full-plugin");
        let stray = root.join("stray-dir");
        std::fs::create_dir_all(&full).unwrap();
        std::fs::create_dir_all(&stray).unwrap();
        write_file(
            &full.join("manifest.janet"),
            r#"(plugin/define {:name "zz-test-full" :version "0.2" :entry "main.janet"
                               :languages ["zz-full-lang"] :capabilities [:editor-access]})"#,
        );
        write_file(&full.join("main.janet"), "# no-op entry");
        write_file(&full.join("syntax.scm"), "; query");
        write_file(&stray.join("provider.janet"), "# not a plugin");

        scripting::eval(&format!(r#"(plugin/discover "{}")"#, root_str(&root)));

        let plugin_ok =
            scripting::eval_result(r#"(string (if (plugin/status "zz-test-full") "yes" "no"))"#)
                .unwrap_or_default();
        assert_eq!(
            plugin_ok, r#""yes""#,
            "manifest plugin should be registered"
        );

        let stray_ok = scripting::eval_result(
            r#"(let [l (find (fn [i] (= (get i :name) "stray-dir")) (language/list))]
                 (if l "registered" "missing"))"#,
        )
        .unwrap_or_default();
        assert_eq!(
            stray_ok, r#""missing""#,
            "a directory without a manifest is not a plugin"
        );
        std::fs::remove_dir_all(&root).ok();
    });
}

#[test]
fn discover_registers_plugin_languages_for_buffer_mapping() {
    janet_test!(ed, {
        let root = plugin_root("langreg");
        let full = root.join("rusty");
        std::fs::create_dir_all(&full).unwrap();
        write_file(
            &full.join("manifest.janet"),
            r#"(plugin/define {:name "zz-test-langreg" :languages ["zz-lang"]})"#,
        );
        write_file(&full.join("main.janet"), "# no-op entry");

        scripting::eval(&format!(r#"(plugin/discover "{}")"#, root_str(&root)));

        let registered = scripting::eval_result(
            r#"(let [l (find (fn [i] (= (get i :name) "zz-lang")) (language/list))]
                 (if l "registered" "missing"))"#,
        )
        .unwrap_or_default();
        assert_eq!(registered, r#""registered""#);
        std::fs::remove_dir_all(&root).ok();
    });
}

// ── run-config contribution ───────────────────────────────────────────────────

#[test]
fn run_config_register_upserts_into_project_manager() {
    janet_test!(ed, {
        let result = scripting::eval_result(
            r#"(run-config/register "zz-test-build" "cargo" @["build"] nil false)"#,
        )
        .unwrap_or_default();
        assert_eq!(result, ":ok");
        let cfg = ed
            .project_manager
            .run_configs
            .named("zz-test-build")
            .cloned();
        let cfg = cfg.expect("run config should be registered");
        assert_eq!(cfg.command, "cargo");
        assert_eq!(cfg.args, vec!["build".to_string()]);
        assert!(!cfg.debuggable);
    });
}

// ── full language plugin lifecycle & image build (end to end) ────────────────

#[test]
fn language_plugin_discovers_enables_contributes_and_builds_image() {
    janet_test!(ed, {
        let root = plugin_root("full-lang");
        let pdir = root.join("zzrust");
        std::fs::create_dir_all(&pdir).unwrap();
        std::fs::write(
            pdir.join("manifest.janet"),
            r#"(plugin/define
                 {:name "zzrust"
                  :version "0.1.0"
                  :entry "main.janet"
                  :languages ["zzrust"]
                  :extensions {"zzrust" ["zzrs"]}
                  :toolchain {:id "zzrust.cargo"
                              :language "zzrust"
                              :detect ["Cargo.toml"]
                              :debug {:adapter "codelldb"}
                              :actions {"build" {:program "cargo" :args ["build"]}
                                        "run"   {:program "cargo" :args ["run"] :debuggable true}}}
                  :capabilities [:process-execution :editor-access]})"#,
        )
        .unwrap();
        std::fs::write(
            pdir.join("main.janet"),
            r#"(major-mode/define "zzrust-mode" {:extensions ["zzrs"]})
               (command/define "zzrust-format-buffer" (fn [_] nil))"#,
        )
        .unwrap();

        scripting::eval(&format!(r#"(plugin/discover "{}")"#, root_str(&root)));
        let result = scripting::eval_result(r#"(plugin/enable "zzrust")"#).unwrap_or_default();
        let detail = ed
            .status_message
            .as_ref()
            .map(|m| m.text.clone())
            .unwrap_or_default();
        assert_eq!(
            result, ":ok",
            "fixture language plugin must enable cleanly: {detail}"
        );

        let status = scripting::eval_result(r#"(string (get (plugin/status "zzrust") :loaded))"#)
            .unwrap_or_default();
        assert_eq!(status, r#""true""#);

        let lang = scripting::eval_result(
            r#"(let [l (find (fn [i] (= (get i :name) "zzrust")) (language/list))]
                 (if l (string (get l :loaded)) "missing"))"#,
        )
        .unwrap_or_default();
        assert_eq!(lang, r#""true""#, "language registered and marked loaded");

        assert!(ed.commands.exists("zzrust-mode"));
        assert!(ed.commands.exists("zzrust-format-buffer"));
        let cargo = ed
            .toolchains
            .get("zzrust.cargo")
            .expect("toolchain contributed");
        assert_eq!(cargo.detect_markers, vec!["Cargo.toml".to_string()]);
        assert!(cargo.actions.contains_key("build"));
        assert!(cargo.actions.get("run").is_some_and(|a| a.debuggable));
        let major_modes =
            scripting::eval_result(r#"(string (if (get *major-modes* "zzrust-mode") "yes" "no"))"#)
                .unwrap_or_default();
        assert_eq!(major_modes, r#""yes""#);

        // Build→reload cycle: compile the entry to an image, flip :entry, reload.
        let copy = plugin_root("zzrust-image");
        copy_dir(&pdir, &copy.join("zzrust"));
        let copied = root_str(&copy.join("zzrust"));
        scripting::eval(&format!(
            r#"(plugin/register "zzrust" "0.1.0" "{copied}" "main.janet" @[] @[] @[:process-execution :editor-access])"#,
        ));
        let build = scripting::eval_result(
            r#"(try (plugin/build "zzrust") ([e] (string "build-error: " e)))"#,
        )
        .unwrap_or_default();
        assert!(
            build.contains("main.jimage"),
            "fixture plugin should build image: {build}"
        );
        let image_len = std::fs::metadata(copy.join("zzrust/main.jimage"))
            .expect("image should exist")
            .len();
        assert!(
            image_len < 1024 * 1024,
            "image bloat — env embedding grew: {image_len} bytes"
        );
        scripting::eval(&format!(
            r#"(plugin/register "zzrust" "0.1.0" "{copied}" "main.jimage" @[] @[] @[:process-execution :editor-access])"#,
        ));
        let reload = scripting::eval_result(r#"(plugin/enable "zzrust")"#).unwrap_or_default();
        assert_eq!(reload, ":ok", "image-loaded plugin must enable cleanly");
        let reloaded_status =
            scripting::eval_result(r#"(string (get (plugin/status "zzrust") :entry))"#)
                .unwrap_or_default();
        assert_eq!(reloaded_status, r#""main.jimage""#);
        assert!(ed.commands.exists("zzrust-mode"));
        std::fs::remove_dir_all(&copy).ok();
        std::fs::remove_dir_all(&root).ok();
    });
}

// ── bundled c plugin (end to end) ─────────────────────────────────────────────

// ── plugin images ─────────────────────────────────────────────────────────────

fn copy_dir(src: &std::path::Path, dst: &std::path::Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let to = dst.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), to).unwrap();
        }
    }
}

#[test]
fn plugin_build_creates_loadable_image() {
    janet_test!(ed, {
        let root = plugin_root("image");
        write_file(
            &root.join("main.janet"),
            "(plugin-state/set \"zz-image-hit\" \"via-image\")",
        );
        scripting::eval(&format!(
            r#"(plugin/register "zz-test-image" "1.0" "{}" "main.janet" @[] @[] @[])"#,
            root_str(&root)
        ));
        let build = scripting::eval_result(
            r#"(try (plugin/build "zz-test-image") ([e] (string "build-error: " e)))"#,
        )
        .unwrap_or_default();
        assert!(
            build.contains("main.jimage"),
            "plugin/build should return the image path: {build}"
        );
        let image = root.join("main.jimage");
        assert!(image.exists(), "plugin/build should write the image");

        // The image must stand alone: remove the source, flip :entry, load.
        std::fs::remove_file(root.join("main.janet")).unwrap();
        scripting::eval(&format!(
            r#"(plugin/register "zz-test-image" "1.0" "{}" "main.jimage" @[] @[] @[])"#,
            root_str(&root)
        ));
        let load = scripting::eval_result(r#"(plugin/load "zz-test-image")"#).unwrap_or_default();
        assert_eq!(load, ":ok");
        let status =
            scripting::eval_result(r#"(string (get (plugin/status "zz-test-image") :loaded))"#)
                .unwrap_or_default();
        assert_eq!(status, r#""true""#);
        let side_effect =
            scripting::eval_result(r#"(plugin-state/get "zz-image-hit")"#).unwrap_or_default();
        assert!(
            side_effect.contains("via-image"),
            "image did not run: {side_effect}"
        );
        std::fs::remove_dir_all(&root).ok();
    });
}

#[test]
fn image_rejects_wrong_vm_version() {
    janet_test!(ed, {
        let root = plugin_root("image-ver");
        write_file(
            &root.join("main.jimage"),
            "MGIMG1:0.0.0\nnot-really-bytecode",
        );
        scripting::eval(&format!(
            r#"(plugin/register "zz-test-image-ver" "1.0" "{}" "main.jimage" @[] @[] @[])"#,
            root_str(&root)
        ));
        let result =
            scripting::eval_result(r#"(plugin/load "zz-test-image-ver")"#).unwrap_or_default();
        assert_eq!(result, ":error");
        let detail = ed
            .status_message
            .as_ref()
            .map(|m| m.text.clone())
            .unwrap_or_default();
        assert!(
            detail.contains("rebuild"),
            "version mismatch should hint at rebuild: {detail}"
        );
        std::fs::remove_dir_all(&root).ok();
    });
}

#[test]
fn image_caps_still_enforced() {
    janet_test!(ed, {
        let root = plugin_root("image-caps");
        write_file(&root.join("main.janet"), "(fs/cwd)");
        scripting::eval(&format!(
            r#"(plugin/register "zz-test-image-cap" "1.0" "{}" "main.janet" @[] @[] @[])"#,
            root_str(&root)
        ));
        scripting::eval(r#"(plugin/build "zz-test-image-cap")"#);
        scripting::eval(&format!(
            r#"(plugin/register "zz-test-image-cap" "1.0" "{}" "main.jimage" @[] @[] @[])"#,
            root_str(&root)
        ));
        let result =
            scripting::eval_result(r#"(plugin/load "zz-test-image-cap")"#).unwrap_or_default();
        assert_eq!(
            result, ":error",
            "fs/cwd must fail through the image path without :filesystem"
        );
        std::fs::remove_dir_all(&root).ok();
    });
}

#[test]
fn plugin_build_rejects_non_janet_entry() {
    janet_test!(ed, {
        let root = plugin_root("image-built");
        write_file(&root.join("main.jimage"), "MGIMG1:x\n");
        scripting::eval(&format!(
            r#"(plugin/register "zz-test-image-built" "1.0" "{}" "main.jimage" @[] @[] @[])"#,
            root_str(&root)
        ));
        let result = scripting::eval_result(
            r#"(try (plugin/build "zz-test-image-built") ([e] (string "build-error: " e)))"#,
        )
        .unwrap_or_default();
        assert!(
            result.contains("not Janet source"),
            "plugin/build must refuse a non-source entry: {result}"
        );
        std::fs::remove_dir_all(&root).ok();
    });
}

// ── plugin loading settings ───────────────────────────────────────────────────

#[test]
fn plugins_root_setting_discovers_plugins_from_disk() {
    janet_test!(ed, {
        let root = plugin_root("setting");
        let full = root.join("my-plugin");
        std::fs::create_dir_all(&full).unwrap();
        write_file(
            &full.join("manifest.janet"),
            r#"(plugin/define {:name "zz-test-setting" :entry "main.janet"})"#,
        );
        write_file(&full.join("main.janet"), "# no-op entry");

        scripting::eval(&format!(
            r#"(do (option/set "plugins-root" "{}") (plugin/bootstrap "" ""))"#,
            root_str(&root)
        ));

        let status =
            scripting::eval_result(r#"(string (get (plugin/status "zz-test-setting") :loaded))"#)
                .unwrap_or_default();
        assert_eq!(
            status, r#""false""#,
            "plugins-root dir should be discovered but stay unloaded"
        );
        std::fs::remove_dir_all(&root).ok();
    });
}

#[test]
fn plugins_enabled_false_disables_disk_loading() {
    janet_test!(ed, {
        let root = plugin_root("disabled");
        let full = root.join("off-plugin");
        std::fs::create_dir_all(&full).unwrap();
        write_file(
            &full.join("manifest.janet"),
            r#"(plugin/define {:name "zz-test-off" :entry "main.janet"})"#,
        );
        write_file(&full.join("main.janet"), "# no-op entry");

        scripting::eval(&format!(
            r#"(do (option/set "plugins-enabled" "false")
                  (option/set "plugins-root" "{}")
                  (plugin/bootstrap "" ""))"#,
            root_str(&root)
        ));

        let status = scripting::eval_result(r#"(plugin/status "zz-test-off")"#).unwrap_or_default();
        assert_eq!(
            status, "nil",
            "no plugin should load when plugins-enabled=false"
        );
        std::fs::remove_dir_all(&root).ok();
    });
}

#[test]
fn plugins_disabled_option_is_never_offered_for_enablement() {
    janet_test!(ed, {
        let root = plugin_root("disabled-opt");
        let full = root.join("off-plugin");
        std::fs::create_dir_all(&full).unwrap();
        write_file(
            &full.join("manifest.janet"),
            r#"(plugin/define {:name "zz-test-dis" :entry "main.janet"
                 :languages ["zzdis"]})"#,
        );
        write_file(&full.join("main.janet"), "# no-op entry");

        scripting::eval(&format!(
            r#"(do (option/set "plugins-root" "{}")
                  (option/set "plugins-disabled" "zz-test-dis")
                  (plugin/bootstrap "" ""))"#,
            root_str(&root)
        ));

        let status =
            scripting::eval_result(r#"(string (get (plugin/status "zz-test-dis") :loaded))"#)
                .unwrap_or_default();
        assert_eq!(
            status, r#""false""#,
            "a plugins-disabled name must stay unloaded"
        );

        // The enablement offer skips names in plugins-disabled: opening a
        // project of its language must not ask.
        let ok = scripting::eval_result(
            r#"(do (event/emit "tasks-detected" {"language" "zzdis"}) true)"#,
        )
        .unwrap();
        assert_eq!(ok, "true");
        ed.dispatch_events_scoped();
        let pending = scripting::eval_result(r#"(string (offer/pending "plugin" "zz-test-dis"))"#)
            .unwrap_or_default();
        assert_eq!(
            pending, r#""false""#,
            "a plugins-disabled name must never be offered"
        );
        std::fs::remove_dir_all(&root).ok();
    });
}

// ── new bundled language plugins ──────────────────────────────────────────────

// ── unload tears down script-level registrations ─────────────────────────────

// A plugin's entry script registers commands, event handlers, and keymap
// bindings that no registry attributes to it.  The contribution journal
// records them at registration time (the entry evaluates under the
// plugin's Extension context) so unload removes exactly those — the old
// behavior left zombie handlers running until the session ended.
#[test]
fn unload_removes_script_level_registrations() {
    janet_test!(ed, {
        let root = plugin_root("teardown");
        let dir = root.join("zz-tdown");
        std::fs::create_dir_all(&dir).unwrap();
        write_file(
            &dir.join("main.janet"),
            r#"(language/define {:id "zztd" :extensions ["zztd"] :filenames ["Zztdfile"] :plugin "zz-tdown"})
(major-mode/define "zztd-mode" {:parent "prog"})
(formatter/register "zztd" {:command "cat" :args @[]})
(command/define "zztd-cmd" (fn [&] nil))
(event/on "zztd-tick" (fn [_] nil))
(keymap/set "ctrl-shift-zzz" "zztd-cmd")"#,
        );
        scripting::eval(&format!(
            r#"(plugin/register "zz-tdown" "1.0" "{}" "main.janet" @[] @[] @[:editor-access])"#,
            root_str(&dir)
        ));
        let result = scripting::eval_result(r#"(plugin/enable "zz-tdown")"#).unwrap_or_default();
        assert_eq!(result, ":ok");

        // Everything the entry registered is live.
        assert!(ed.commands.exists("zztd-cmd"), "command registered");
        assert_eq!(
            ed.events.subscriber_count("zztd-tick"),
            1,
            "event subscription registered"
        );
        assert_eq!(
            ed.keymaps.describe("ctrl-shift-zzz"),
            Some("zztd-cmd".to_string()),
            "keymap binding registered"
        );
        assert_eq!(
            scripting::eval_result(r#"(get *extension-mode-map* "zztd")"#).unwrap_or_default(),
            r#""zztd-mode""#
        );
        assert!(
            ed.language_registry.get("zztd").is_some(),
            "language registered"
        );

        let result = scripting::eval_result(r#"(plugin/unload "zz-tdown")"#).unwrap_or_default();
        assert_eq!(result, ":ok");
        ed.dispatch_events_scoped();

        // And nothing survives it.
        assert!(
            !ed.commands.exists("zztd-cmd"),
            "the plugin's command must be gone"
        );
        assert_eq!(
            ed.events.subscriber_count("zztd-tick"),
            0,
            "the plugin's subscription must be gone"
        );
        assert!(
            ed.keymaps.describe("ctrl-shift-zzz").is_none(),
            "the plugin's keybinding must be gone"
        );
        assert_eq!(
            scripting::eval_result(r#"(get *extension-mode-map* "zztd")"#).unwrap_or_default(),
            "nil",
            "the extension map entry must be gone"
        );
        assert_eq!(
            scripting::eval_result(r#"(get *formatters* "zztd")"#).unwrap_or_default(),
            "nil",
            "the formatter registration must be gone"
        );
        assert!(
            ed.language_registry.get("zztd").is_none(),
            "the language must be unregistered"
        );
        std::fs::remove_dir_all(&root).ok();
    });
}

// ── manifest metadata ────────────────────────────────────────────────────────

// plugin/define hands the whole manifest to plugin/register, so
// description/author/homepage/tags land in the record the Plugins page
// and :plugin-info read.
#[test]
fn plugin_register_spec_table_carries_metadata() {
    janet_test!(_ed, {
        scripting::eval(
            r#"(plugin/register {:name "zz-meta" :version "1.2" :root "/tmp/m" :entry "main.janet"
                   :description "A test plugin" :author "Ada" :homepage "https://example.com"
                   :tags @["tools" "test"] :languages @[] :capabilities @[:editor-access]})"#,
        );
        let fields = scripting::eval_result(
            r#"(let [p (plugin/status "zz-meta")]
                 (string (get p :description) "|" (get p :author) "|"
                         (get p :homepage) "|" (string/join (get p :tags) ",") "|"
                         (get p :version)))"#,
        )
        .unwrap_or_default();
        assert_eq!(
            fields,
            r#""A test plugin|Ada|https://example.com|tools,test|1.2""#
        );
    });
}

// ── plugin/install ───────────────────────────────────────────────────────────

// Install is a git clone into a plugin root, then discover + enable.
// The test clones a local repository — same code path as a URL, no
// network.
#[test]
fn plugin_install_clones_enables_and_registers() {
    janet_test!(ed, {
        // The clone directory comes from the source name, so name the fixture
        // repo what its manifest declares — the normal layout.
        let src = std::env::temp_dir().join(format!("zz-installed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&src);
        std::fs::create_dir_all(&src).unwrap();
        write_file(
            &src.join("manifest.janet"),
            r#"(plugin/define {:name "zz-installed" :version "0.3.0"
                 :languages ["zzinst"] :extensions {"zzinst" ["zzinst"]}
                 :capabilities [:editor-access]})"#,
        );
        write_file(
            &src.join("main.janet"),
            "(plugin-state/set \"installed\" \"yes\")",
        );
        let git = |args: &[&str]| {
            let mut cmd = std::process::Command::new("git");
            cmd.args(args)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@t")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@t");
            assert!(
                cmd.current_dir(&src).status().unwrap().success(),
                "git {args:?}"
            );
        };
        git(&["init", "-q"]);
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "init"]);

        let dst_root =
            std::env::temp_dir().join(format!("magma_install_root_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dst_root);
        std::fs::create_dir_all(&dst_root).unwrap();

        let result = scripting::eval_result(&format!(
            r#"(describe (plugin/install "{}" "{}"))"#,
            src.to_str().unwrap().replace('\\', "/"),
            dst_root.to_str().unwrap().replace('\\', "/")
        ))
        .unwrap_or_default();
        assert_eq!(result, r#"":ok""#, "install must clone, discover, enable");

        let loaded =
            scripting::eval_result(r#"(string (get (plugin/status "zz-installed") :loaded))"#)
                .unwrap_or_default();
        assert_eq!(loaded, r#""true""#, "the installed plugin must be loaded");
        assert!(
            ed.language_registry.get("zzinst").is_some(),
            "the installed plugin's language is registered"
        );
        assert!(
            dst_root
                .join(format!("zz-installed-{}", std::process::id()))
                .join("manifest.janet")
                .exists(),
            "the clone lands in the plugin root"
        );

        // Re-installing the same name is refused, not clobbered.
        let again = scripting::eval_result(&format!(
            r#"(describe (plugin/install "{}" "{}"))"#,
            src.to_str().unwrap().replace('\\', "/"),
            dst_root.to_str().unwrap().replace('\\', "/")
        ))
        .unwrap_or_default();
        assert!(
            again.contains("already installed"),
            "second install must be refused: {again}"
        );

        std::fs::remove_dir_all(&src).ok();
        std::fs::remove_dir_all(&dst_root).ok();
    });
}

// ── per-project plugin configuration ─────────────────────────────────────────

// <root>/.magma/plugins.janet can unload plugins the project does not
// want and load ones it needs — unload is a real teardown, so this is
// not a zombie-handlers game anymore.
#[test]
fn project_config_disables_and_enables_plugins() {
    janet_test!(ed, {
        let root = plugin_root("projcfg");
        let victim = root.join("zz-victim");
        let wanted = root.join("zz-wanted");
        std::fs::create_dir_all(&victim).unwrap();
        std::fs::create_dir_all(&wanted).unwrap();
        write_file(
            &victim.join("main.janet"),
            "(command/define \"zz-victim-cmd\" (fn [&] nil))",
        );
        write_file(
            &wanted.join("main.janet"),
            "(command/define \"zz-wanted-cmd\" (fn [&] nil))",
        );
        scripting::eval(&format!(
            r#"(do (plugin/register "zz-victim" "1.0" "{}" "main.janet" @[] @[] @[:editor-access])
                  (plugin/register "zz-wanted" "1.0" "{}" "main.janet" @[] @[] @[:editor-access]))"#,
            root_str(&victim),
            root_str(&wanted)
        ));
        scripting::eval(r#"(plugin/enable "zz-victim")"#);
        assert!(ed.commands.exists("zz-victim-cmd"));
        assert!(!ed.commands.exists("zz-wanted-cmd"));

        let proj = root.join("proj");
        std::fs::create_dir_all(proj.join(".magma")).unwrap();
        write_file(
            &proj.join(".magma/plugins.janet"),
            r#"{:disable ["zz-victim"] :enable ["zz-wanted"]}"#,
        );

        let ok = scripting::eval_result(&format!(
            r#"(do (event/emit "project-opened" {{"root" "{}"}}) true)"#,
            proj.to_str().unwrap().replace('\\', "/")
        ))
        .unwrap();
        assert_eq!(ok, "true");
        ed.dispatch_events_scoped();

        assert!(
            !ed.commands.exists("zz-victim-cmd"),
            "project-disable must tear the plugin down"
        );
        assert_eq!(
            scripting::eval_result(r#"(string (get (plugin/status "zz-victim") :loaded))"#)
                .unwrap_or_default(),
            r#""false""#
        );
        assert!(
            ed.commands.exists("zz-wanted-cmd"),
            "project-enable must load the plugin"
        );
        assert_eq!(
            scripting::eval_result(r#"(string (get (plugin/status "zz-wanted") :loaded))"#)
                .unwrap_or_default(),
            r#""true""#
        );
        std::fs::remove_dir_all(&root).ok();
    });
}

// ── plugin toolchains & actions ──────────────────────────────────────────────

#[test]
fn plugins_declare_toolchains_with_actions_and_seed_run_configs() {
    janet_test!(ed, {
        let proot = plugin_root("tc-actions");
        let pgo = proot.join("zzgo");
        std::fs::create_dir_all(&pgo).unwrap();
        std::fs::write(
            pgo.join("manifest.janet"),
            r#"(plugin/define
                 {:name "zzgo"
                  :version "0.1.0"
                  :entry "main.janet"
                  :languages ["zzgo"]
                  :toolchain {:id "zzgo.toolchain"
                              :language "zzgo"
                              :detect ["zzgo.toml"]
                              :debug {:adapter "dlv"}
                              :actions {"build" {:program "go" :args ["build" "./..."]}
                                        "test"  {:program "go" :args ["test" "./..."] :debuggable true}
                                        "run"   {:program "go" :args ["run" "."] :debuggable true}}}
                  :capabilities [:process-execution :editor-access]})"#,
        )
        .unwrap();
        std::fs::write(pgo.join("main.janet"), "# entry\n").unwrap();

        let pcmake = proot.join("zzcpp");
        std::fs::create_dir_all(&pcmake).unwrap();
        std::fs::write(
            pcmake.join("manifest.janet"),
            r#"(plugin/define
                 {:name "zzcpp"
                  :version "0.1.0"
                  :entry "main.janet"
                  :languages ["zzcpp"]
                  :toolchain {:id "zzcpp.cmake"
                              :language "zzcpp"
                              :detect ["CMakeLists.txt"]
                              :actions {"configure" {:program "cmake" :args ["-B" "build"]}
                                        "build"     {:program "cmake" :args ["--build" "build"] :build-before "configure"}
                                        "test"      {:program "ctest" :args ["--test-dir" "build"] :build-before "build"}}}
                  :capabilities [:process-execution :editor-access]})"#,
        )
        .unwrap();
        std::fs::write(pcmake.join("main.janet"), "# entry\n").unwrap();

        scripting::eval(&format!(r#"(plugin/discover "{}")"#, root_str(&proot)));
        scripting::eval(r#"(plugin/enable-many @["zzgo" "zzcpp"])"#);

        let root = std::env::temp_dir().join(format!("magma_go_seed_{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("zzgo.toml"), "module t\n").unwrap();
        let detected = kernel::toolchains::detect_and_seed(
            &root,
            ed.toolchains.list(),
            &mut ed.project_manager.run_configs,
        );
        assert_eq!(detected.as_deref(), Some("zzgo"));
        assert!(ed.project_manager.run_configs.named("test").is_some());
        assert!(
            ed.project_manager
                .run_configs
                .named("run")
                .unwrap()
                .debuggable
        );
        std::fs::remove_dir_all(&root).ok();

        let cpp_cmake = ed
            .toolchains
            .get("zzcpp.cmake")
            .expect("zzcpp.cmake registered");
        assert_eq!(
            cpp_cmake.actions["build"].build_before_run.as_deref(),
            Some("configure")
        );
        assert_eq!(
            cpp_cmake.actions["test"].build_before_run.as_deref(),
            Some("build")
        );
        std::fs::remove_dir_all(&proot).ok();
    });
}

#[test]
fn plugin_entry_sees_magma_plugin_dir_and_loads_sibling_files() {
    janet_test!(ed, {
        let root = plugin_root("sibling-load");
        let pdir = root.join("zzsib");
        std::fs::create_dir_all(&pdir).unwrap();
        std::fs::write(
            pdir.join("manifest.janet"),
            r#"(plugin/define
                 {:name "zzsib"
                  :version "0.1.0"
                  :entry "main.janet"
                  :capabilities [:editor-access]})"#,
        )
        .unwrap();
        std::fs::write(
            pdir.join("helper.janet"),
            r#"(command/define "zzsib-from-helper" (fn [_] nil))"#,
        )
        .unwrap();
        std::fs::write(
            pdir.join("main.janet"),
            r#"(dofile (string (dyn :magma/plugin-dir) "/helper.janet"))"#,
        )
        .unwrap();

        let dir_str = root_str(&root);
        scripting::eval_result(&format!(r#"(plugin/discover "{dir_str}")"#)).unwrap();

        let r = scripting::eval_result(r#"(plugin/enable "zzsib")"#).unwrap();
        assert_eq!(r, ":ok");
        assert!(ed.plugin_registry.get("zzsib").unwrap().loaded);
        assert!(ed.commands.exists("zzsib-from-helper"));
        std::fs::remove_dir_all(&root).ok();
    });
}
