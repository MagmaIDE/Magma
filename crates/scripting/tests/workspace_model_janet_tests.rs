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
            std::fs::create_dir_all(dir.join("target")).unwrap();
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

            // Verify lsp_attach caches the module-scoped route on buffer-created
            // and skips :excluded paths.
            scripting::eval(
                r#"(language/define {:id "typescript" :extensions ["tsx" "ts"]})"#,
            );
            let web_file = format!("{root}/web/src/App.tsx");
            let buf = ed.create_buffer_from_str(&web_file, "export const App = () => null;\n");
            ed.buffers.get(buf).unwrap().lock().unwrap().path = Some(web_file.clone());
            scripting::eval(&format!(
                r#"(event/emit "buffer-created" {{"buffer-id" "{buf}" "path" "{web_file}"}})"#
            ));
            ed.dispatch_events_scoped();
            let cached_key = scripting::eval_result(&format!(
                r#"(get (lsp-attach/route-for-buffer {buf}) :server-key)"#
            ))
            .unwrap();
            assert_eq!(cached_key, format!("\"{root}/web::typescript\""));

            let excluded_file = format!("{root}/target/generated.tsx");
            let excl_buf = ed.create_buffer_from_str(&excluded_file, "export const x = 1;\n");
            ed.buffers.get(excl_buf).unwrap().lock().unwrap().path = Some(excluded_file.clone());
            scripting::eval(&format!(
                r#"(event/emit "buffer-created" {{"buffer-id" "{excl_buf}" "path" "{excluded_file}"}})"#
            ));
            ed.dispatch_events_scoped();
            let excl_route = scripting::eval_result(&format!(
                r#"(lsp-attach/route-for-buffer {excl_buf})"#
            ))
            .unwrap();
            assert_eq!(excl_route, "nil");

            let _ = std::fs::remove_dir_all(&dir);
        });
    }
}
