#![cfg(feature = "janet")]

#[macro_use]
mod helpers;

use std::fs;

#[test]
fn editor_exe_path_returns_running_binary() {
    janet_test!(_ed, {
        let got = scripting::eval_result("(editor/exe-path)").unwrap();
        assert!(got.starts_with('"') && got.ends_with('"'));
        assert!(got.len() > 2, "exe path should be non-empty: {got}");
    });
}

#[test]
fn bundled_janet_script_resolves_to_magma_exe() {
    janet_test!(_ed, {
        let dir = std::env::temp_dir().join(format!("magma_jlsp_resolve_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("jlsp")).unwrap();
        fs::write(dir.join("jlsp/main.janet"), "# jlsp stub\n").unwrap();

        let plugin_root = dir.to_string_lossy().replace('\\', "/");
        let cmd = scripting::eval_result(&format!(
            r#"(do
                 (option/set "janet-lsp-command" "jlsp")
                 (install/resolve-lsp-command "janet" {{:plugin-root "{plugin_root}" :name "jlsp" :janet-script "jlsp/main.janet"}}))"#
        ))
        .unwrap();
        let exe = scripting::eval_result("(editor/exe-path)").unwrap();
        assert_eq!(cmd, exe);

        let _ = fs::remove_dir_all(&dir);
    });
}
