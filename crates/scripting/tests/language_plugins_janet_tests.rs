#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;
    use std::path::PathBuf;

    fn plugins_root() -> String {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../plugins")
            .canonicalize()
            .expect("plugins dir exists")
            .to_string_lossy()
            .replace('\\', "/")
    }

    fn load_plugin(name: &str) {
        let root = plugins_root();
        let code = format!(r#"(do (plugin/discover "{root}") (plugin/enable "{name}"))"#);
        scripting::eval(&code);
    }

    #[test]
    fn rust_plugin_registers_toolchain_commands_snippets_and_test_gutter() {
        janet_test!(ed, {
            load_plugin("rust");

            let tc = ed
                .toolchains
                .get("rust.cargo")
                .expect("rust.cargo registered");
            assert!(tc.actions.contains_key("test-doc"));
            assert!(tc.actions.contains_key("bench"));
            assert!(tc.actions.contains_key("doc"));
            assert!(tc.actions["test"].debuggable);

            for cmd in [
                "rust-expand-macro",
                "rust-open-docs",
                "rust-parent-module",
                "rust-reload-workspace",
                "rust-run-test-at-cursor",
                "rust-doctor",
                "rust-format-buffer",
            ] {
                assert!(
                    ed.commands.exists(cmd),
                    "expected rust command `{cmd}` to be registered"
                );
            }

            let key = ed.create_buffer_from_str(
                "lib.rs",
                "#[test]\nfn adds_numbers() {\n    assert_eq!(1 + 1, 2);\n}\n",
            );
            ed.buffers.get(key).unwrap().lock().unwrap().major_mode =
                kernel::text_engine::MajorMode::Custom("rust-mode".into());
            let matched = scripting::eval_result(&format!(
                r#"(do (run-gutter/refresh {key}) (get-in *run-gutter-lines* [{key} 1 :match]))"#
            ))
            .unwrap();
            assert_eq!(matched, "\"adds_numbers\"");
            assert!(
                ed.gutter.cached_cell(":run-gutter", key, 0).is_none(),
                "#[test] attribute line must not have a duplicate play button"
            );
            assert!(
                ed.gutter.cached_cell(":run-gutter", key, 1).is_some(),
                "test function line should have a play button"
            );
        });
    }

    #[test]
    fn go_plugin_registers_init_options_toolchain_commands_and_test_gutter() {
        janet_test!(ed, {
            load_plugin("go");

            let init_opts = ed
                .options
                .get("go-lsp-init-options")
                .expect("go-lsp-init-options set");
            assert!(init_opts.contains("\"semanticTokens\":true"));
            assert!(init_opts.contains("\"hints\""));

            let tc = ed
                .toolchains
                .get("go.toolchain")
                .expect("go.toolchain registered");
            assert!(tc.actions.contains_key("test-race"));
            assert!(tc.actions.contains_key("bench"));
            assert!(tc.actions.contains_key("tidy"));
            assert!(tc.actions["test"].debuggable);

            for cmd in [
                "go-toggle-test-file",
                "go-run-test-at-cursor",
                "go-mod-tidy",
                "go-doctor",
                "go-format-buffer",
            ] {
                assert!(
                    ed.commands.exists(cmd),
                    "expected go command `{cmd}` to be registered"
                );
            }

            let key = ed.create_buffer_from_str(
                "math_test.go",
                "package math\n\nfunc TestSum(t *testing.T) {}\n",
            );
            ed.buffers.get(key).unwrap().lock().unwrap().major_mode =
                kernel::text_engine::MajorMode::Custom("go-mode".into());
            let matched = scripting::eval_result(&format!(
                r#"(do (run-gutter/refresh {key}) (get-in *run-gutter-lines* [{key} 2 :match :name]))"#
            ))
            .unwrap();
            assert_eq!(matched, "\"TestSum\"");
        });
    }

    #[test]
    fn c_plugin_registers_toolchains_export_compile_commands_and_commands() {
        janet_test!(ed, {
            load_plugin("c");

            let cmake = ed.toolchains.get("c.cmake").expect("c.cmake registered");
            assert!(
                cmake.actions["configure"]
                    .args
                    .iter()
                    .any(|a| a == "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON")
            );
            assert!(cmake.actions.contains_key("lint"));
            assert!(cmake.actions.contains_key("format"));
            assert!(ed.toolchains.get("c.meson").is_some());
            assert!(ed.toolchains.get("c.makefile").is_some());

            let lsp_args = ed.options.get("c-lsp-args").expect("c-lsp-args set");
            assert!(lsp_args.contains("--background-index"));
            assert!(lsp_args.contains("--clang-tidy"));

            for cmd in [
                "c-switch-source-header",
                "c-compile-current-file",
                "c-cmake-configure",
                "c-doctor",
                "c-format-buffer",
            ] {
                assert!(
                    ed.commands.exists(cmd),
                    "expected c command `{cmd}` to be registered"
                );
            }
        });
    }

    #[test]
    fn cpp_plugin_registers_toolchains_commands_and_test_gutter() {
        janet_test!(ed, {
            load_plugin("cpp");

            let cmake = ed
                .toolchains
                .get("cpp.cmake")
                .expect("cpp.cmake registered");
            assert!(
                cmake.actions["configure"]
                    .args
                    .iter()
                    .any(|a| a == "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON")
            );
            assert!(ed.toolchains.get("cpp.meson").is_some());
            assert!(ed.toolchains.get("cpp.makefile").is_some());

            for cmd in [
                "cpp-switch-source-header",
                "cpp-compile-current-file",
                "cpp-cmake-configure",
                "cpp-run-test-at-cursor",
                "cpp-doctor",
                "cpp-format-buffer",
            ] {
                assert!(ed.commands.exists(cmd), "missing cpp command `{cmd}`");
            }

            let key = ed.create_buffer_from_str("math_test.cpp", "TEST(Math, Adds) {\n}\n");
            ed.buffers.get(key).unwrap().lock().unwrap().major_mode =
                kernel::text_engine::MajorMode::Custom("cpp-mode".into());
            let matched = scripting::eval_result(&format!(
                r#"(do (run-gutter/refresh {key}) (get-in *run-gutter-lines* [{key} 0 :match]))"#
            ))
            .unwrap();
            assert_eq!(matched, "\"Math.Adds\"");
        });
    }

    #[test]
    fn python_plugin_registers_toolchains_commands_and_test_gutter() {
        janet_test!(ed, {
            load_plugin("python");

            let uv = ed
                .toolchains
                .get("python.uv")
                .expect("python.uv registered");
            assert!(uv.actions.contains_key("lint"));
            assert!(uv.actions["test"].debuggable);
            assert!(ed.toolchains.get("python.toolchain").is_some());
            assert!(ed.options.contains_key("python-lsp-init-options"));

            for cmd in [
                "python-toggle-test-file",
                "python-run-test-at-cursor",
                "python-run-current-file",
                "python-doctor",
                "python-format-buffer",
            ] {
                assert!(ed.commands.exists(cmd), "missing python command `{cmd}`");
            }

            let key = ed.create_buffer_from_str(
                "test_math.py",
                "def test_adds():\n    assert 1 + 1 == 2\n",
            );
            ed.buffers.get(key).unwrap().lock().unwrap().major_mode =
                kernel::text_engine::MajorMode::Custom("python-mode".into());
            let matched = scripting::eval_result(&format!(
                r#"(do (run-gutter/refresh {key}) (get-in *run-gutter-lines* [{key} 0 :match]))"#
            ))
            .unwrap();
            assert_eq!(matched, "\"test_adds\"");
        });
    }

    #[test]
    fn typescript_and_javascript_plugins_register_toolchains_commands_and_test_gutter() {
        janet_test!(ed, {
            load_plugin("typescript");
            load_plugin("javascript");

            assert!(ed.toolchains.get("typescript.pnpm").is_some());
            assert!(ed.toolchains.get("typescript.node").is_some());
            assert!(ed.toolchains.get("javascript.pnpm").is_some());
            assert!(ed.toolchains.get("javascript.node").is_some());

            for cmd in [
                "typescript-toggle-test-file",
                "typescript-run-test-at-cursor",
                "typescript-typecheck",
                "typescript-doctor",
                "typescript-format-buffer",
                "javascript-toggle-test-file",
                "javascript-run-test-at-cursor",
                "javascript-run-current-file",
                "javascript-doctor",
                "javascript-format-buffer",
            ] {
                assert!(ed.commands.exists(cmd), "missing ts/js command `{cmd}`");
            }

            let key =
                ed.create_buffer_from_str("app.test.ts", "test(\"adds numbers\", () => {});\n");
            ed.buffers.get(key).unwrap().lock().unwrap().major_mode =
                kernel::text_engine::MajorMode::Custom("typescript-mode".into());
            let matched = scripting::eval_result(&format!(
                r#"(do (run-gutter/refresh {key}) (get-in *run-gutter-lines* [{key} 0 :match]))"#
            ))
            .unwrap();
            assert_eq!(matched, "\"adds numbers\"");
        });
    }

    #[test]
    fn java_and_kotlin_plugins_register_toolchains_commands_and_test_gutter() {
        janet_test!(ed, {
            load_plugin("java");
            load_plugin("kotlin");

            assert!(ed.toolchains.get("java.maven").unwrap().actions["test"].debuggable);
            assert!(ed.toolchains.get("java.gradle").is_some());
            assert!(
                ed.toolchains
                    .get("kotlin.gradle")
                    .unwrap()
                    .actions
                    .contains_key("lint")
            );
            assert!(ed.toolchains.get("kotlin.maven").is_some());

            for cmd in [
                "java-run-test-at-cursor",
                "java-run-current-file",
                "java-doctor",
                "java-format-buffer",
                "kotlin-run-test-at-cursor",
                "kotlin-doctor",
                "kotlin-format-buffer",
            ] {
                assert!(ed.commands.exists(cmd), "missing jvm command `{cmd}`");
            }

            let jkey = ed.create_buffer_from_str("MathTest.java", "@Test\nvoid addsNumbers() {}\n");
            ed.buffers.get(jkey).unwrap().lock().unwrap().major_mode =
                kernel::text_engine::MajorMode::Custom("java-mode".into());
            let jmatch = scripting::eval_result(&format!(
                r#"(do (run-gutter/refresh {jkey}) (get-in *run-gutter-lines* [{jkey} 1 :match]))"#
            ))
            .unwrap();
            assert_eq!(jmatch, "\"addsNumbers\"");

            let kkey = ed.create_buffer_from_str("MathTest.kt", "@Test\nfun addsNumbers() {}\n");
            ed.buffers.get(kkey).unwrap().lock().unwrap().major_mode =
                kernel::text_engine::MajorMode::Custom("kotlin-mode".into());
            let kmatch = scripting::eval_result(&format!(
                r#"(do (run-gutter/refresh {kkey}) (get-in *run-gutter-lines* [{kkey} 1 :match]))"#
            ))
            .unwrap();
            assert_eq!(kmatch, "\"addsNumbers\"");
        });
    }
}
