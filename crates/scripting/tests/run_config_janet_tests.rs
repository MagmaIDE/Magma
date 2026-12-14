#[macro_use]
mod helpers;
// Janet-side tests for run configurations: detection seeding through the
// bridge, the run-config commands, and `project/current` shape.

/// Like the shared `janet_test!`, but the editor carries a background
/// runtime — run-config launches need one.
macro_rules! janet_bg_test {
    ($ed:ident, $rx:ident, $body:block) => {{
        let _lock = helpers::acquire_janet_lock();
        let mut $ed = helpers::make_editor();
        let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
        let (bg_sender, mut $rx) = tokio::sync::mpsc::unbounded_channel();
        $ed.background = Some(kernel::runtime::BackgroundHandle::new(runtime, bg_sender));
        scripting::init(&mut $ed);
        let _editor_scope = scripting::EditorScope::new(&mut $ed);
        $body
    }};
}

/// Detect-project now runs off-thread: pump the background channel until
/// the detection result lands on the foreground, the way the UI drains it.
fn detect_and_wait(
    ed: &mut kernel::state::Editor,
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<kernel::runtime::BackgroundEvent>,
    root: &str,
) {
    scripting::eval(&format!("(task/detect-project \"{root}\")"));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        match rx.try_recv() {
            Ok(ev) => kernel::runtime::process_background_event(ed, ev),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(5)),
        }
        if !ed.project_manager.project.language.is_empty() {
            return;
        }
    }
    panic!("task detection never applied for {root}");
}

#[test]
fn detection_from_a_superseded_project_never_applies() {
    janet_bg_test!(ed, bg_rx, {
        let p1 = std::env::temp_dir().join("run_config_janet_stale_p1");
        let p2 = std::env::temp_dir().join("run_config_janet_stale_p2");
        let _ = std::fs::remove_dir_all(&p1);
        let _ = std::fs::remove_dir_all(&p2);
        std::fs::create_dir_all(&p1).unwrap();
        std::fs::create_dir_all(&p2).unwrap();
        std::fs::write(p1.join("Cargo.toml"), "[package]").unwrap();

        // Queue project 1's detection, then switch before it can land: the
        // result carries generation 1 and the active project is now 2, so
        // it must be dropped instead of describing the wrong project.
        scripting::eval(&format!("(project/set-root \"{}\")", p1.to_string_lossy()));
        scripting::eval(&format!(
            "(task/detect-project \"{}\")",
            p1.to_string_lossy()
        ));
        scripting::eval(&format!("(project/set-root \"{}\")", p2.to_string_lossy()));

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            match bg_rx.try_recv() {
                Ok(ev) => kernel::runtime::process_background_event(&mut ed, ev),
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(5)),
            }
        }
        assert_eq!(
            ed.project_manager.project.language, "",
            "project 1's rust detection must not leak into project 2"
        );
        assert!(ed.project_manager.run_configs.configs.is_empty());

        std::fs::remove_dir_all(&p1).ok();
        std::fs::remove_dir_all(&p2).ok();
    });
}

#[test]
fn project_current_reports_run_configs_and_active() {
    janet_bg_test!(ed, bg_rx, {
        let tmp = std::env::temp_dir().join("run_config_janet_current");
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("Cargo.toml"), "[package]").unwrap();
        let _ = std::fs::remove_file(tmp.join(".magma/run-configs.json"));

        scripting::eval(&format!("(project/set-root \"{}\")", tmp.to_string_lossy()));
        detect_and_wait(&mut ed, &mut bg_rx, &tmp.to_string_lossy());

        let names = scripting::eval_result(
            r#"(string/join (map |(string $) (get (project/current) :run-configs)) ",")"#,
        )
        .unwrap();
        assert_eq!(
            names, "\"build,test,run\"",
            "eval_result renders string results in Janet quoting"
        );
        let active = scripting::eval_result(r#"(get (project/current) :active-config)"#).unwrap();
        assert_eq!(active, "\"build\"");

        std::fs::remove_dir_all(&tmp).ok();
    });
}

#[test]
fn select_config_sets_active_and_persists() {
    janet_bg_test!(ed, bg_rx, {
        let tmp = std::env::temp_dir().join("run_config_janet_select");
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("Cargo.toml"), "[package]").unwrap();
        let _ = std::fs::remove_file(tmp.join(".magma/run-configs.json"));

        scripting::eval(&format!("(project/set-root \"{}\")", tmp.to_string_lossy()));
        detect_and_wait(&mut ed, &mut bg_rx, &tmp.to_string_lossy());

        let r = scripting::eval_result(r#"(editor/run-command "select-config" "test")"#);
        assert!(r.is_ok(), "select-config must succeed: {r:?}");
        assert_eq!(
            ed.project_manager.run_configs.active.as_deref(),
            Some("test")
        );

        let file = tmp.join(".magma/run-configs.json");
        assert!(file.exists(), "select-config must persist the store");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            text.contains("\"active\": \"test\""),
            "active selection saved: {text}"
        );

        std::fs::remove_dir_all(&tmp).ok();
    });
}

#[test]
fn run_config_with_unknown_name_is_catchable_error() {
    janet_bg_test!(ed, bg_rx, {
        let tmp = std::env::temp_dir().join("run_config_janet_unknown");
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("Cargo.toml"), "[package]").unwrap();

        scripting::eval(&format!("(project/set-root \"{}\")", tmp.to_string_lossy()));
        detect_and_wait(&mut ed, &mut bg_rx, &tmp.to_string_lossy());

        let r = scripting::eval(
            r#"(try (editor/run-command "run-config" "no-such-config") ([e] "caught"))"#,
        );
        assert_eq!(r, "ok", "the launch error must be catchable from Janet");

        std::fs::remove_dir_all(&tmp).ok();
    });
}

#[test]
fn run_config_launches_the_named_config_process() {
    janet_bg_test!(ed, bg_rx, {
        let tmp = std::env::temp_dir().join("run_config_janet_launch");
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("Cargo.toml"), "[package]").unwrap();
        let _ = std::fs::remove_file(tmp.join(".magma/run-configs.json"));

        scripting::eval(&format!("(project/set-root \"{}\")", tmp.to_string_lossy()));
        detect_and_wait(&mut ed, &mut bg_rx, &tmp.to_string_lossy());
        // Swap `cargo test` for an instant no-op so the suite never builds.
        scripting::eval(r#"(editor/run-command "select-config" "test")"#);
        ed.project_manager
            .run_configs
            .upsert(kernel::run_config::RunConfig {
                name: "test".to_string(),
                command: "/usr/bin/true".to_string(),
                args: vec![],
                cwd: None,
                env: Default::default(),
                build_before_run: None,
                debuggable: false,
                toolchain: None,
                options: Default::default(),
            });

        let r = scripting::eval_result(r#"(editor/run-command "run-config" "test")"#);
        assert!(r.is_ok(), "run-config must launch: {r:?}");
        assert!(
            ed.task_scheduler.task_by_name("test").is_some(),
            "the config launches as a named task"
        );

        std::fs::remove_dir_all(&tmp).ok();
    });
}

#[test]
fn dbg_start_launches_the_active_run_config() {
    if !helpers::python3_available() {
        return;
    }
    janet_bg_test!(ed, bg_rx, {
        let tmp = std::env::temp_dir().join("run_config_janet_dbg_start");
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("Cargo.toml"), "[package]").unwrap();
        let _ = std::fs::remove_file(tmp.join(".magma/run-configs.json"));
        let fake = helpers::spawn_fake_dap("janet_dbg_start");

        scripting::eval(&format!("(project/set-root \"{}\")", tmp.to_string_lossy()));
        detect_and_wait(&mut ed, &mut bg_rx, &tmp.to_string_lossy());
        ed.project_manager
            .run_configs
            .upsert(kernel::run_config::RunConfig {
                name: "run".to_string(),
                command: "/bin/echo".to_string(),
                args: vec!["hi".to_string()],
                cwd: None,
                env: Default::default(),
                build_before_run: None,
                debuggable: true,
                toolchain: None,
                options: Default::default(),
            });
        ed.project_manager.run_configs.active = Some("run".to_string());

        let r = scripting::eval_result(&format!(
            r#"(editor/run-command "dbg-start" "{}")"#,
            fake.script.to_string_lossy()
        ));
        assert!(r.is_ok(), "dbg-start must reach debug-config: {r:?}");

        // The active config's program must arrive at the adapter as the launch.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let lines = loop {
            let lines = helpers::dap_log_lines(&fake.log);
            if lines.iter().any(|l| l == "launch") || std::time::Instant::now() >= deadline {
                break lines;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        };
        let idx = lines
            .iter()
            .position(|l| l == "launch")
            .unwrap_or_else(|| panic!("dbg-start never sent launch: {lines:?}"));
        let args_line = lines.get(idx + 1).map(String::as_str).unwrap_or("");
        assert!(
            args_line.contains("/bin/echo"),
            "active config program must be the debuggee: {args_line:?}"
        );

        ed.debug.disconnect_all();
        std::fs::remove_dir_all(&tmp).ok();
    });
}

#[test]
fn toolchain_register_parses_options_and_run_config_set_option_updates_state() {
    janet_bg_test!(ed, _bg_rx, {
        let r = scripting::eval_result(
            r#"(toolchain/register
                 {:id "zz.opt-test"
                  :language "zzlang"
                  :detect ["zz.toml"]
                  :actions {"build" {:program "zz" :args ["build"]}
                            "run"   {:program "zz" :args ["run"] :debuggable true}}
                  :options [{:key "release"
                             :label "Release"
                             :description "Optimized build"
                             :kind "bool"
                             :default "false"
                             :apply {:flag "--release"}
                             :actions ["build" "run"]}
                            {:key "mode"
                             :label "Mode"
                             :kind "enum"
                             :default "dev"
                             :choices ["dev" "prod"]
                             :omit-default true
                             :apply {:env "ZZ_MODE"}}]})"#,
        );
        assert!(
            r.is_ok(),
            "toolchain/register with :options must succeed: {r:?}"
        );
        let tc = ed
            .toolchains
            .get("zz.opt-test")
            .expect("toolchain registered");
        assert_eq!(tc.options.len(), 2);
        assert_eq!(tc.options[0].key, "release");
        assert_eq!(tc.options[1].choices, vec!["dev", "prod"]);
        assert!(tc.options[1].omit_default);

        let reg = scripting::eval_result(
            r#"(run-config/register "zz-build" "zz" @["build"] nil false nil "zz.opt-test" {"release" "true"})"#,
        );
        assert!(
            reg.is_ok(),
            "run-config/register with toolchain+options: {reg:?}"
        );
        let set_r = scripting::eval_result(r#"(run-config/set-option "zz-build" "mode" "prod")"#);
        assert!(
            set_r.is_ok(),
            "run-config/set-option must succeed: {set_r:?}"
        );

        let cfg = ed.project_manager.run_configs.named("zz-build").unwrap();
        assert_eq!(cfg.toolchain.as_deref(), Some("zz.opt-test"));
        assert_eq!(cfg.options.get("release").map(String::as_str), Some("true"));
        assert_eq!(cfg.options.get("mode").map(String::as_str), Some("prod"));

        let got =
            scripting::eval_result(r#"(get (get (run-config/get "zz-build") :options) "mode")"#)
                .unwrap();
        assert_eq!(got, "\"prod\"");

        // Clearing an option with nil removes it.
        scripting::eval_result(r#"(run-config/set-option "zz-build" "mode" nil)"#).unwrap();
        assert!(
            !ed.project_manager
                .run_configs
                .named("zz-build")
                .unwrap()
                .options
                .contains_key("mode")
        );
    });
}

#[test]
fn language_plugin_registers_run_config_options() {
    janet_bg_test!(ed, _bg_rx, {
        let dir = std::env::temp_dir().join(format!(
            "magma_rc_plugin_opts_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let pdir = dir.join("zzrc");
        std::fs::create_dir_all(&pdir).unwrap();
        std::fs::write(
            pdir.join("manifest.janet"),
            r#"(plugin/define
                 {:name "zzrc"
                  :version "0.1.0"
                  :entry "main.janet"
                  :languages ["zzrc"]
                  :toolchain {:id "zzrc.tool"
                              :language "zzrc"
                              :detect ["zzrc.toml"]
                              :actions {"build" {:program "zz" :args ["build"]}}
                              :options [{:key "profile"
                                         :label "Build profile"
                                         :description "Profile name"
                                         :kind "enum"
                                         :default "dev"
                                         :choices ["dev" "release"]
                                         :apply {:flag-value "--profile"}
                                         :actions ["build"]}]}
                  :capabilities [:process-execution :editor-access]})"#,
        )
        .unwrap();
        std::fs::write(pdir.join("main.janet"), "# entry\n").unwrap();

        let dir_str = dir.to_string_lossy().replace('\\', "/");
        let res = scripting::eval_result(&format!(r#"(plugin/discover "{dir_str}")"#));
        assert!(res.is_ok(), "plugin/discover must succeed: {res:?}");

        let tc = ed
            .toolchains
            .get("zzrc.tool")
            .expect("expected toolchain zzrc.tool to be registered");
        assert!(
            !tc.options.is_empty(),
            "toolchain zzrc.tool must declare at least one run-config option"
        );
        let _ = std::fs::remove_dir_all(&dir);
    });
}
