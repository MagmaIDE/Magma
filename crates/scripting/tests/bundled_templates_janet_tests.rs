//! Verifies every bundled language plugin's project templates register cleanly
//! and generate substituted files without errors.

#![cfg(feature = "janet")]

#[macro_use]
mod helpers;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

fn plugins_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("plugins")
}

#[test]
fn bundled_language_plugins_register_and_generate_templates() {
    janet_test!(ed, {
        let dir = plugins_dir();
        let dir_str = dir.to_str().unwrap().replace('\\', "/");
        scripting::eval(&format!(r#"(plugin/discover "{dir_str}")"#));

        let expected = [
            ("rust", "rust.binary", "Cargo.toml"),
            ("rust", "rust.library", "Cargo.toml"),
            ("python", "python.application", "pyproject.toml"),
            ("python", "python.package", "pyproject.toml"),
            ("python", "python.poetry", "pyproject.toml"),
            ("go", "go.binary", "go.mod"),
            ("go", "go.library", "go.mod"),
            ("typescript", "typescript.node", "tsconfig.json"),
            ("javascript", "javascript.node", "package.json"),
            ("javascript", "javascript.vite", "index.html"),
            ("c", "c.cmake", "CMakeLists.txt"),
            ("c", "c.makefile", "Makefile"),
            ("cpp", "cpp.cmake", "CMakeLists.txt"),
            ("cpp", "cpp.makefile", "Makefile"),
            ("zig", "zig.executable", "build.zig"),
            ("java", "java.maven-application", "pom.xml"),
            ("java", "java.gradle-application", "build.gradle"),
            ("kotlin", "kotlin.gradle-application", "build.gradle.kts"),
            ("kotlin", "kotlin.maven-application", "pom.xml"),
            ("ruby", "ruby.gem", "demo_app.gemspec"),
            ("ruby", "ruby.application", "Rakefile"),
            ("php", "php.package", "composer.json"),
            ("php", "php.cli-application", "composer.json"),
            ("swift", "swift.executable", "Package.swift"),
            ("swift", "swift.library", "Package.swift"),
            ("dart", "dart.console", "pubspec.yaml"),
            ("dart", "dart.package", "pubspec.yaml"),
            ("elixir", "elixir.application", "mix.exs"),
            ("elixir", "elixir.library", "mix.exs"),
            ("scala", "scala.sbt-application", "build.sbt"),
            ("scala", "scala.cli-project", "project.scala"),
            ("haskell", "haskell.cabal-executable", "demo-app.cabal"),
            ("haskell", "haskell.cabal-library", "demo-app.cabal"),
            ("haskell", "haskell.stack-executable", "stack.yaml"),
            ("ocaml", "ocaml.dune-executable", "dune-project"),
            ("ocaml", "ocaml.dune-library", "dune-project"),
            ("clojure", "clojure.deps-edn", "deps.edn"),
            ("clojure", "clojure.leiningen", "project.clj"),
            ("lua", "lua.application", "Makefile"),
            ("lua", "lua.luarocks", "demo_app-dev-1.rockspec"),
            ("nim", "nim.nimble", "demo_app.nimble"),
            ("erlang", "erlang.rebar3", "rebar.config"),
            ("groovy", "groovy.gradle", "build.gradle"),
            ("perl", "perl.module", "Makefile.PL"),
            ("r", "r.package", "DESCRIPTION"),
            ("janet", "janet.jpm", "project.janet"),
        ];

        for (plugin, _, _) in &expected {
            let res = scripting::eval_result(&format!(r#"(plugin/enable "{plugin}")"#))
                .unwrap_or_default();
            assert_eq!(res, ":ok", "plugin {plugin} should enable cleanly");
        }

        let cancel = AtomicBool::new(false);
        let base = std::env::temp_dir().join(format!("magma_bundled_tpl_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        for (_, template_id, check_file) in &expected {
            let tpl = ed
                .templates
                .get(template_id)
                .unwrap_or_else(|| panic!("expected template {template_id} to be registered"))
                .clone();
            assert!(
                tpl.file_count >= 2,
                "template {template_id} should contain files"
            );

            let dest = base.join(template_id.replace('.', "_"));
            let summary = kernel::templates::generate::generate(
                &tpl,
                &dest,
                "demo_app",
                &HashMap::new(),
                &cancel,
            )
            .unwrap_or_else(|e| panic!("generate {template_id} failed: {e}"));
            assert!(
                summary.files.iter().any(|f| f == check_file),
                "template {template_id} should emit {check_file}, got {:?}",
                summary.files
            );
            let content = std::fs::read_to_string(dest.join(check_file)).unwrap();
            assert!(
                !content.contains("{{"),
                "template {template_id} left unsubstituted placeholder in {check_file}: {content}"
            );
        }

        // Case transforms: a dashed project name must render valid
        // identifiers through the :pascal / :snake / :kebab modifiers.
        let tpl = ed
            .templates
            .get("ruby.gem")
            .expect("ruby.gem registered")
            .clone();
        let dashed = base.join("ruby_gem_dashed");
        kernel::templates::generate::generate(&tpl, &dashed, "demo-app", &HashMap::new(), &cancel)
            .unwrap_or_else(|e| panic!("generate dashed ruby.gem failed: {e}"));
        let module = std::fs::read_to_string(dashed.join("lib/demo-app.rb")).unwrap();
        assert!(
            module.contains("module DemoApp"),
            "dashed name must render a PascalCase module: {module}"
        );

        let _ = std::fs::remove_dir_all(&base);
    });
}
