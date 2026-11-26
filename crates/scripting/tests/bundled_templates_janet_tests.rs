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
            ("go", "go.binary", "go.mod"),
            ("go", "go.library", "go.mod"),
            ("typescript", "typescript.node", "tsconfig.json"),
            ("javascript", "javascript.node", "package.json"),
            ("c", "c.cmake", "CMakeLists.txt"),
            ("cpp", "cpp.cmake", "CMakeLists.txt"),
            ("zig", "zig.executable", "build.zig"),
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

        let _ = std::fs::remove_dir_all(&base);
    });
}
