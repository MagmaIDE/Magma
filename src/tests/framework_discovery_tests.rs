use kernel::project::framework::{FrameworkRegistry, FrameworkRule, detect_frameworks};
use kernel::project::targets::{discover_subprojects, discover_targets};

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("magma_fw_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn detects_nextjs_react_and_tailwind_from_package_json() {
    let dir = temp_dir("next");
    std::fs::write(
        dir.join("package.json"),
        r#"{"dependencies":{"next":"15.0.0","react":"19.0.0"},"devDependencies":{"tailwindcss":"4.0.0"}}"#,
    )
    .unwrap();

    let found = detect_frameworks(&dir, &[]);
    let ids: Vec<&str> = found.iter().map(|m| m.id.as_str()).collect();
    assert!(ids.contains(&"nextjs"), "expected nextjs in {ids:?}");
    assert!(ids.contains(&"react"), "expected react in {ids:?}");
    assert!(
        ids.contains(&"tailwindcss"),
        "expected tailwindcss in {ids:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn detects_python_and_rust_frameworks_from_manifests() {
    let dir = temp_dir("py_rs");
    std::fs::write(
        dir.join("pyproject.toml"),
        "[project]\ndependencies = [\"fastapi>=0.110\"]\n",
    )
    .unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[dependencies]\nslint = \"1.9\"\n").unwrap();

    let found = detect_frameworks(&dir, &[]);
    let ids: Vec<&str> = found.iter().map(|m| m.id.as_str()).collect();
    assert!(ids.contains(&"fastapi"), "expected fastapi in {ids:?}");
    assert!(ids.contains(&"slint"), "expected slint in {ids:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn custom_framework_registry_matches_and_validates() {
    let dir = temp_dir("custom");
    std::fs::write(dir.join("remix.config.mjs"), "export default {}").unwrap();

    let mut reg = FrameworkRegistry::default();
    assert!(
        reg.register(FrameworkRule {
            id: "".into(),
            name: "Bad".into(),
            kind: "web".into(),
            files: vec![],
            dep_file: None,
            dep_keys: vec![],
        })
        .is_err()
    );

    reg.register(FrameworkRule {
        id: "remix".into(),
        name: "Remix".into(),
        kind: "web".into(),
        files: vec!["remix.config.*".into()],
        dep_file: None,
        dep_keys: vec![],
    })
    .unwrap();

    let found = reg.detect(&dir);
    assert!(
        found
            .iter()
            .any(|m| m.id == "remix" && m.source == "remix.config.mjs")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn discovers_scripts_make_just_cargo_and_docker_targets() {
    let dir = temp_dir("targets");
    std::fs::write(dir.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
    std::fs::write(
        dir.join("package.json"),
        r#"{"scripts":{"dev":"next dev","lint":"eslint ."}}"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("Makefile"),
        ".PHONY: clean\nbuild:\n\tcargo build\nclean:\n\trm -rf target\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("justfile"),
        "set shell := [\"sh\", \"-cu\"]\ncheck:\n    cargo check\n_hidden:\n    echo hi\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"app\"\n[[bin]]\nname = \"worker\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("docker-compose.yml"),
        "services:\n  postgres:\n    image: postgres:16\n  redis:\n    image: redis:7\n",
    )
    .unwrap();

    let targets = discover_targets(&dir);
    let has = |name: &str, cmd: &str| targets.iter().any(|t| t.name == name && t.command == cmd);
    assert!(has("script:dev", "pnpm"), "targets={targets:?}");
    assert!(has("script:lint", "pnpm"), "targets={targets:?}");
    assert!(has("make:build", "make"), "targets={targets:?}");
    assert!(has("make:clean", "make"), "targets={targets:?}");
    assert!(has("just:check", "just"), "targets={targets:?}");
    assert!(!targets.iter().any(|t| t.name == "just:_hidden"));
    assert!(has("cargo-bin:worker", "cargo"), "targets={targets:?}");
    assert!(has("docker:postgres", "docker"), "targets={targets:?}");
    assert!(has("docker:redis", "docker"), "targets={targets:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn discovers_monorepo_subprojects_with_languages_and_frameworks() {
    let dir = temp_dir("mono");
    std::fs::write(dir.join("pnpm-workspace.yaml"), "packages:\n  - 'apps/*'\n").unwrap();
    std::fs::create_dir_all(dir.join("apps/web")).unwrap();
    std::fs::write(
        dir.join("apps/web/package.json"),
        r#"{"dependencies":{"vite":"6.0.0","react":"19.0.0"}}"#,
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("apps/api")).unwrap();
    std::fs::write(
        dir.join("apps/api/Cargo.toml"),
        "[package]\nname = \"api\"\n",
    )
    .unwrap();

    let subs = discover_subprojects(&dir, &[]);
    let web = subs
        .iter()
        .find(|s| s.path == "apps/web")
        .expect("apps/web");
    assert_eq!(web.language.as_deref(), Some("node"));
    assert!(web.frameworks.contains(&"vite".to_string()));
    let api = subs
        .iter()
        .find(|s| s.path == "apps/api")
        .expect("apps/api");
    assert_eq!(api.language.as_deref(), Some("rust"));
    let _ = std::fs::remove_dir_all(&dir);
}
