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
    fn systems_and_scripting_plugins_register_toolchains_commands_and_gutter() {
        janet_test!(ed, {
            for (plugin, tc_id, cmds) in [
                (
                    "zig",
                    "zig.toolchain",
                    &[
                        "zig-run-test-at-cursor",
                        "zig-run-current-file",
                        "zig-doctor",
                        "zig-format-buffer",
                    ][..],
                ),
                (
                    "swift",
                    "swift.package",
                    &[
                        "swift-run-test-at-cursor",
                        "swift-doctor",
                        "swift-format-buffer",
                    ][..],
                ),
                (
                    "ruby",
                    "ruby.bundler",
                    &[
                        "ruby-toggle-test-file",
                        "ruby-run-test-at-cursor",
                        "ruby-run-current-file",
                        "ruby-doctor",
                        "ruby-format-buffer",
                    ][..],
                ),
                (
                    "php",
                    "php.composer",
                    &[
                        "php-run-test-at-cursor",
                        "php-run-current-file",
                        "php-doctor",
                        "php-format-buffer",
                    ][..],
                ),
                (
                    "lua",
                    "lua.toolchain",
                    &[
                        "lua-run-test-at-cursor",
                        "lua-run-current-file",
                        "lua-doctor",
                        "lua-format-buffer",
                    ][..],
                ),
                (
                    "perl",
                    "perl.toolchain",
                    &[
                        "perl-run-current-file",
                        "perl-check-syntax",
                        "perl-doctor",
                        "perl-format-buffer",
                    ][..],
                ),
            ] {
                load_plugin(plugin);
                assert!(
                    ed.toolchains.get(tc_id).is_some(),
                    "expected toolchain `{tc_id}` for `{plugin}`"
                );
                for cmd in cmds {
                    assert!(ed.commands.exists(cmd), "missing `{cmd}` in `{plugin}`");
                }
            }

            let zkey = ed.create_buffer_from_str("math.zig", "test \"adds\" {\n}\n");
            ed.buffers.get(zkey).unwrap().lock().unwrap().major_mode =
                kernel::text_engine::MajorMode::Custom("zig-mode".into());
            let zmatch = scripting::eval_result(&format!(
                r#"(do (run-gutter/refresh {zkey}) (get-in *run-gutter-lines* [{zkey} 0 :match]))"#
            ))
            .unwrap();
            assert_eq!(zmatch, "\"adds\"");
        });
    }

    #[test]
    fn functional_and_beam_plugins_register_toolchains_commands_and_gutter() {
        janet_test!(ed, {
            for (plugin, tc_id, cmds) in [
                (
                    "elixir",
                    "elixir.mix",
                    &[
                        "elixir-toggle-test-file",
                        "elixir-run-test-at-cursor",
                        "elixir-mix-deps-get",
                        "elixir-doctor",
                        "elixir-format-buffer",
                    ][..],
                ),
                (
                    "erlang",
                    "erlang.rebar3",
                    &[
                        "erlang-run-test-at-cursor",
                        "erlang-dialyzer",
                        "erlang-doctor",
                        "erlang-format-buffer",
                    ][..],
                ),
                (
                    "haskell",
                    "haskell.cabal",
                    &[
                        "haskell-run-test-at-cursor",
                        "haskell-hlint",
                        "haskell-doctor",
                        "haskell-format-buffer",
                    ][..],
                ),
                (
                    "ocaml",
                    "ocaml.dune",
                    &[
                        "ocaml-switch-ml-mli",
                        "ocaml-dune-promote",
                        "ocaml-doctor",
                        "ocaml-format-buffer",
                    ][..],
                ),
                (
                    "clojure",
                    "clojure.deps",
                    &[
                        "clojure-run-test-at-cursor",
                        "clojure-lint",
                        "clojure-doctor",
                        "clojure-format-buffer",
                    ][..],
                ),
                (
                    "scala",
                    "scala.sbt",
                    &[
                        "scala-run-test-at-cursor",
                        "scala-doctor",
                        "scala-format-buffer",
                    ][..],
                ),
            ] {
                load_plugin(plugin);
                assert!(
                    ed.toolchains.get(tc_id).is_some(),
                    "expected toolchain `{tc_id}` for `{plugin}`"
                );
                for cmd in cmds {
                    assert!(ed.commands.exists(cmd), "missing `{cmd}` in `{plugin}`");
                }
            }

            let ekey =
                ed.create_buffer_from_str("math_test.exs", "test \"adds numbers\" do\nend\n");
            ed.buffers.get(ekey).unwrap().lock().unwrap().major_mode =
                kernel::text_engine::MajorMode::Custom("elixir-mode".into());
            let ematch = scripting::eval_result(&format!(
                r#"(do (run-gutter/refresh {ekey}) (get-in *run-gutter-lines* [{ekey} 0 :match]))"#
            ))
            .unwrap();
            assert_eq!(ematch, "\"adds numbers\"");
        });
    }

    #[test]
    fn remaining_toolchain_plugins_register_toolchains_commands_and_gutter() {
        janet_test!(ed, {
            for (plugin, tc_id, cmds) in [
                (
                    "dart",
                    "dart.pub",
                    &[
                        "dart-run-test-at-cursor",
                        "dart-pub-get",
                        "dart-doctor",
                        "dart-format-buffer",
                    ][..],
                ),
                (
                    "groovy",
                    "groovy.gradle",
                    &[
                        "groovy-run-current-file",
                        "groovy-doctor",
                        "groovy-format-buffer",
                    ][..],
                ),
                (
                    "nim",
                    "nim.nimble",
                    &[
                        "nim-run-test-at-cursor",
                        "nim-run-current-file",
                        "nim-doctor",
                        "nim-format-buffer",
                    ][..],
                ),
                (
                    "r",
                    "r.toolchain",
                    &["r-run-test-at-cursor", "r-run-current-file", "r-doctor"][..],
                ),
                (
                    "janet",
                    "janet.jpm",
                    &[
                        "janet-run-current-file",
                        "janet-doctor",
                        "janet-format-buffer",
                    ][..],
                ),
                (
                    "nix",
                    "nix.flake",
                    &[
                        "nix-flake-check",
                        "nix-flake-update",
                        "nix-doctor",
                        "nix-format-buffer",
                    ][..],
                ),
                (
                    "terraform",
                    "terraform.cli",
                    &[
                        "terraform-validate",
                        "terraform-plan",
                        "terraform-init",
                        "terraform-doctor",
                        "terraform-format-buffer",
                    ][..],
                ),
            ] {
                load_plugin(plugin);
                assert!(
                    ed.toolchains.get(tc_id).is_some(),
                    "expected toolchain `{tc_id}` for `{plugin}`"
                );
                for cmd in cmds {
                    assert!(ed.commands.exists(cmd), "missing `{cmd}` in `{plugin}`");
                }
            }

            let dkey = ed.create_buffer_from_str("math_test.dart", "test('adds', () {});\n");
            ed.buffers.get(dkey).unwrap().lock().unwrap().major_mode =
                kernel::text_engine::MajorMode::Custom("dart-mode".into());
            let dmatch = scripting::eval_result(&format!(
                r#"(do (run-gutter/refresh {dkey}) (get-in *run-gutter-lines* [{dkey} 0 :match]))"#
            ))
            .unwrap();
            assert_eq!(dmatch, "\"adds\"");
        });
    }
}
