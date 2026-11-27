#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;
    use std::path::PathBuf;

    fn plugin_dir(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../plugins")
            .join(name)
    }

    fn load_plugin(name: &str) {
        let dir = plugin_dir(name);
        let dir_str = dir.to_string_lossy().replace('\\', "/");
        let code = format!(
            r#"
            (with-dyns [:magma/plugin-dir "{dir_str}"]
              (editor/load-file "{dir_str}/manifest.janet"))
            (editor/load-file "{dir_str}/main.janet")
            "#
        );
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
}
