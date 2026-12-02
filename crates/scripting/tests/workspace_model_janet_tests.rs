#[cfg(feature = "janet")]
#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;
    use kernel::semantic::analysis_service::AnalysisService;

    #[test]
    fn janet_queries_workspace_modules_root_kinds_lsp_routing_and_dumb_mode() {
        janet_test!(ed, {
            let dir = std::env::temp_dir().join(format!("magma_wm_janet_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("src")).unwrap();
            std::fs::create_dir_all(dir.join("tests")).unwrap();
            std::fs::create_dir_all(dir.join("web/src")).unwrap();
            std::fs::write(
                dir.join("Cargo.toml"),
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\n[workspace]\nmembers = [\"web\"]\n",
            )
            .unwrap();
            std::fs::write(
                dir.join("web/package.json"),
                r#"{"name":"web","dependencies":{"react":"18.0.0"}}"#,
            )
            .unwrap();

            let root = dir.to_string_lossy().to_string();
            kernel::project::open_root(&mut ed, &root).unwrap();
            ed.project_manager.detect(&root);

            let mods_len = scripting::eval_result("(length (project/modules))").unwrap();
            assert_eq!(mods_len, "2");

            let web_lang = scripting::eval_result(&format!(
                r#"(get (project/module-for-path "{root}/web/src/App.tsx") :language)"#
            ))
            .unwrap();
            assert_eq!(web_lang, "\"node\"");

            let test_kind = scripting::eval_result(r#"(project/root-kind "tests/it.rs")"#).unwrap();
            assert_eq!(test_kind, ":test");

            let route_key = scripting::eval_result(&format!(
                r#"(get (semantic/route-lsp "{root}/web/src/App.tsx" "typescript") :server-key)"#
            ))
            .unwrap();
            assert_eq!(route_key, format!("\"{root}/web::typescript\""));

            assert!(!AnalysisService::is_dumb_mode(&mut ed));
            scripting::eval(r#"(semantic/set-dumb-mode true "indexing")"#);
            assert!(AnalysisService::is_dumb_mode(&mut ed));
            assert_eq!(scripting::eval_result("(semantic/dumb-mode?)").unwrap(), "true");

            scripting::eval("(semantic/set-dumb-mode false)");
            assert!(!AnalysisService::is_dumb_mode(&mut ed));

            let _ = std::fs::remove_dir_all(&dir);
        });
    }
}
