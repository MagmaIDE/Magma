use super::*;

fn cfg(name: &str) -> RunConfig {
    RunConfig {
        name: name.into(),
        command: "cargo".into(),
        args: vec!["run".into()],
        cwd: None,
        env: HashMap::new(),
        build_before_run: None,
        debuggable: false,
        toolchain: None,
        options: HashMap::new(),
    }
}

// ── Defaults ─────────────────────────────────────────────────────────────────

#[test]
fn unknown_languages_have_no_defaults() {
    assert!(defaults_for("cobol").is_empty());
    assert!(defaults_for("").is_empty());
}

#[test]
fn every_known_language_seeds_named_configs_with_commands() {
    for language in [
        "rust", "go", "node", "make", "python", "cmake", "maven", "gradle",
    ] {
        let configs = defaults_for(language);
        assert!(
            !configs.is_empty(),
            "{language} must seed at least one config"
        );
        for config in &configs {
            assert!(
                !config.name.trim().is_empty(),
                "{language} config needs a name"
            );
            assert!(
                !config.command.trim().is_empty(),
                "{language} config needs a command"
            );
        }
    }
}

#[test]
fn rust_defaults_are_build_test_and_run_with_a_debuggable_run() {
    let configs = defaults_for("rust");
    let names: Vec<&str> = configs.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, vec!["build", "test", "run"]);
    assert_eq!(configs[0].args, vec!["build"]);
    assert!(configs[2].debuggable, "only the run target is debuggable");
    assert!(!configs[0].debuggable && !configs[1].debuggable);
    assert!(configs.iter().all(|c| c.build_before_run.is_none()));
}

#[test]
fn python_has_only_test_and_run() {
    let configs = defaults_for("python");
    let names: Vec<&str> = configs.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, vec!["test", "run"]);
}

#[test]
fn self_building_commands_do_not_chain_a_build_step() {
    for language in ["rust", "node", "make"] {
        let run = defaults_for(language)
            .into_iter()
            .find(|c| c.name == "run")
            .expect("a run config");
        assert!(
            run.build_before_run.is_none(),
            "{language} run builds itself"
        );
    }
}

// ── Working directory ────────────────────────────────────────────────────────

#[test]
fn a_missing_cwd_resolves_to_the_project_root() {
    assert_eq!(
        resolve_cwd(&cfg("run"), Path::new("/project")),
        Path::new("/project")
    );
}

#[test]
fn a_blank_cwd_resolves_to_the_project_root() {
    let mut c = cfg("run");
    c.cwd = Some("   ".into());
    assert_eq!(
        resolve_cwd(&c, Path::new("/project")),
        Path::new("/project")
    );
}

#[test]
fn a_relative_cwd_resolves_against_the_root() {
    let mut c = cfg("run");
    c.cwd = Some("crates/app".into());
    assert_eq!(
        resolve_cwd(&c, Path::new("/project")),
        Path::new("/project/crates/app")
    );
}

#[test]
fn an_absolute_cwd_is_used_as_is() {
    let mut c = cfg("run");
    c.cwd = Some("/elsewhere".into());
    assert_eq!(
        resolve_cwd(&c, Path::new("/project")),
        Path::new("/elsewhere")
    );
}

// ── DAP launch arguments ─────────────────────────────────────────────────────

#[test]
fn launch_args_carry_request_program_arguments_cwd_and_name() {
    let mut c = cfg("serve");
    c.args = vec!["--port".into(), "8080".into()];
    c.cwd = Some("server".into());

    let args = c.to_launch_args(Path::new("/project"));
    assert_eq!(args["request"], "launch");
    assert_eq!(args["program"], "cargo");
    assert_eq!(args["args"], serde_json::json!(["--port", "8080"]));
    assert_eq!(args["cwd"], "/project/server");
    assert_eq!(args["name"], "serve");
}

#[test]
fn launch_args_without_a_cwd_use_the_root() {
    let args = cfg("run").to_launch_args(Path::new("/project"));
    assert_eq!(args["cwd"], "/project");
}

// ── Serialization ────────────────────────────────────────────────────────────

#[test]
fn optional_fields_default_when_absent() {
    let parsed: RunConfig = serde_json::from_str(r#"{"name":"run","command":"cargo"}"#).unwrap();
    assert!(parsed.args.is_empty());
    assert!(parsed.cwd.is_none());
    assert!(parsed.env.is_empty());
    assert!(parsed.build_before_run.is_none());
    assert!(!parsed.debuggable);
}

#[test]
fn a_config_round_trips_through_json() {
    let mut original = cfg("serve");
    original.env.insert("RUST_LOG".into(), "debug".into());
    original.build_before_run = Some("build".into());
    original.debuggable = true;

    let text = serde_json::to_string(&original).unwrap();
    assert_eq!(serde_json::from_str::<RunConfig>(&text).unwrap(), original);
}

// ── Run options ──────────────────────────────────────────────────────────────

#[test]
fn split_shell_args_handles_quotes_and_escapes() {
    assert_eq!(
        split_shell_args(r#"--features "foo bar" 'baz qux' a\ b"#),
        vec!["--features", "foo bar", "baz qux", "a b"]
    );
    assert!(split_shell_args("   ").is_empty());
}

#[test]
fn apply_options_handles_all_mappings_and_omit_default() {
    let specs = [
        RunOptionSpec {
            key: "release".into(),
            label: "Release".into(),
            description: String::new(),
            kind: RunOptionKind::Bool,
            default: "false".into(),
            choices: vec![],
            apply: OptionApply::Flag("--release".into()),
            actions: vec!["build".into(), "run".into()],
            omit_default: false,
        },
        RunOptionSpec {
            key: "profile".into(),
            label: "Profile".into(),
            description: String::new(),
            kind: RunOptionKind::Enum,
            default: "dev".into(),
            choices: vec!["dev".into(), "release".into()],
            apply: OptionApply::FlagValue("--profile".into()),
            actions: vec![],
            omit_default: true,
        },
        RunOptionSpec {
            key: "opt".into(),
            label: "Opt".into(),
            description: String::new(),
            kind: RunOptionKind::Str,
            default: String::new(),
            choices: vec![],
            apply: OptionApply::PrefixValue("-Doptimize=".into()),
            actions: vec![],
            omit_default: false,
        },
        RunOptionSpec {
            key: "filter".into(),
            label: "Filter".into(),
            description: String::new(),
            kind: RunOptionKind::Str,
            default: String::new(),
            choices: vec![],
            apply: OptionApply::Positional,
            actions: vec![],
            omit_default: false,
        },
        RunOptionSpec {
            key: "extra".into(),
            label: "Extra".into(),
            description: String::new(),
            kind: RunOptionKind::Str,
            default: String::new(),
            choices: vec![],
            apply: OptionApply::SplitArgs,
            actions: vec![],
            omit_default: false,
        },
        RunOptionSpec {
            key: "log".into(),
            label: "Log".into(),
            description: String::new(),
            kind: RunOptionKind::Str,
            default: String::new(),
            choices: vec![],
            apply: OptionApply::Env("RUST_LOG".into()),
            actions: vec![],
            omit_default: false,
        },
    ];
    let spec_refs: Vec<&RunOptionSpec> = specs.iter().collect();

    let mut c = cfg("run");
    c.toolchain = Some("rust.cargo".into());
    c.options.insert("release".into(), "true".into());
    c.options.insert("profile".into(), "dev".into()); // default -> omitted
    c.options.insert("opt".into(), "ReleaseSafe".into());
    c.options.insert("filter".into(), "my_test".into());
    c.options
        .insert("extra".into(), "--locked --verbose".into());
    c.options.insert("log".into(), "debug".into());

    let (args, env) = c.resolve_invocation(&spec_refs);
    assert_eq!(
        args,
        vec![
            "run",
            "--release",
            "-Doptimize=ReleaseSafe",
            "my_test",
            "--locked",
            "--verbose"
        ]
    );
    assert_eq!(env.get("RUST_LOG").map(String::as_str), Some("debug"));

    let preview = format_command_preview(&c.command, &args, &env);
    assert_eq!(
        preview,
        "RUST_LOG=debug cargo run --release -Doptimize=ReleaseSafe my_test --locked --verbose"
    );

    let launch = c.to_launch_args_with_options(Path::new("/project"), &spec_refs);
    assert_eq!(launch["env"]["RUST_LOG"], "debug");
    assert_eq!(launch["args"][1], "--release");
}

#[test]
fn option_spec_applies_to_respects_action_scope_and_custom_configs() {
    let spec = RunOptionSpec {
        key: "release".into(),
        label: "Release".into(),
        description: String::new(),
        kind: RunOptionKind::Bool,
        default: "false".into(),
        choices: vec![],
        apply: OptionApply::Flag("--release".into()),
        actions: vec!["build".into(), "run".into()],
        omit_default: false,
    };
    assert!(spec.applies_to("build", false));
    assert!(spec.applies_to("rust.cargo:run", false));
    assert!(!spec.applies_to("format", false));
    assert!(spec.applies_to("my-custom-config", true));
}
