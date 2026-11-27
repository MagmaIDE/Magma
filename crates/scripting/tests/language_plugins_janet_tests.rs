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

            let tc = ed.toolchains.get("rust.cargo").expect("rust.cargo registered");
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

            let tc = ed.toolchains.get("go.toolchain").expect("go.toolchain registered");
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
}
