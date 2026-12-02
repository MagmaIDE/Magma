#![cfg(feature = "janet")]

#[macro_use]
mod helpers;

#[test]
fn index_resolver_and_cargo_build_model_janet_api() {
    janet_test!(ed, {
        let dir = std::env::temp_dir().join(format!("magma_idx_res_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("crates/core/src")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/core\"]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("crates/core/Cargo.toml"),
            "[package]\nname = \"my_core\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("crates/core/src/lib.rs"),
            "pub fn compute_answer() -> i32 { 42 }\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("crates/core/src/main.rs"),
            "use crate::lib::compute_answer;\nfn main() { let _ = compute_answer(); }\n",
        )
        .unwrap();

        let root = dir.to_string_lossy().replace('\\', "/");
        kernel::project::open_root(&mut ed, &root).unwrap();
        ed.project_manager.detect(&root);

        // Index files into WorkspaceIndex via Janet API
        scripting::eval(
            r#"(do
                 (index/index-file "crates/core/src/lib.rs" "pub fn compute_answer() -> i32 { 42 }\n")
                 (index/index-file "crates/core/src/main.rs" "use crate::lib::compute_answer;\nfn main() { let _ = compute_answer(); }\n"))"#,
        );

        let def_path = scripting::eval_result(
            r#"(get (in (index/resolve-definition "crates/core/src/main.rs" "compute_answer") 0) :path)"#,
        )
        .unwrap();
        assert_eq!(def_path, "\"crates/core/src/lib.rs\"");

        let refs_len = scripting::eval_result(
            r#"(length (index/find-references "compute_answer"))"#,
        )
        .unwrap();
        assert_eq!(refs_len, "3");

        // CargoBuildModel queries
        let pkg_name = scripting::eval_result(&format!(
            r#"(get (build/cargo-target-for-file "{root}" "{root}/crates/core/src/lib.rs") :package)"#
        ))
        .unwrap();
        assert_eq!(pkg_name, "\"my_core\"");

        let model_pkgs = scripting::eval_result(&format!(
            r#"(length (get (build/cargo-model "{root}") :packages))"#
        ))
        .unwrap();
        assert_eq!(model_pkgs, "1");

        // Structured cargo --message-format=json parsing
        let json_line = r#"{"reason":"compiler-message","message":{"level":"error","message":"mismatched types","code":{"code":"E0308"},"spans":[{"file_name":"src/lib.rs","line_start":12,"column_start":5,"is_primary":true}]}}"#;
        let escaped = json_line.replace('\\', "\\\\").replace('"', "\\\"");
        let parsed_code = scripting::eval_result(&format!(
            r#"(get (in (build/parse-cargo-json "{escaped}") 0) :code)"#
        ))
        .unwrap();
        assert_eq!(parsed_code, "\"E0308\"");

        let _ = std::fs::remove_dir_all(&dir);
    });
}
