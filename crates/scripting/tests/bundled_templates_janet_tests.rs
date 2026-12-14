//! Verifies plugin-contributed project templates register cleanly through
//! `plugin/discover`, substitute variables including case modifiers, and
//! generate files without errors.

#![cfg(feature = "janet")]

#[macro_use]
mod helpers;

use std::collections::HashMap;
use std::fs;
use std::sync::atomic::AtomicBool;

#[test]
fn plugin_templates_register_and_generate_with_case_transforms() {
    janet_test!(ed, {
        let base = std::env::temp_dir().join(format!("magma_tpl_fixture_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let plugins_dir = base.join("plugins");
        let tpl_dir = plugins_dir.join("zzgem/project-templates/gem/files/lib");
        fs::create_dir_all(&tpl_dir).unwrap();
        fs::write(
            plugins_dir.join("zzgem/manifest.janet"),
            r#"(plugin/define
                 {:name "zzgem"
                  :version "0.1.0"
                  :entry "main.janet"
                  :languages ["zzgem"]
                  :capabilities [:editor-access]})"#,
        )
        .unwrap();
        fs::write(plugins_dir.join("zzgem/main.janet"), "# entry\n").unwrap();
        fs::write(
            plugins_dir.join("zzgem/project-templates/gem/template.janet"),
            r#"(template/define
                 {:id "zzgem.gem"
                  :name "Gem"
                  :language "zzgem"
                  :source "files"
                  :description "Sample gem template"})"#,
        )
        .unwrap();
        fs::write(
            plugins_dir.join("zzgem/project-templates/gem/files/{{project_name}}.spec"),
            "name = \"{{project_name}}\"\n",
        )
        .unwrap();
        fs::write(
            tpl_dir.join("{{project_name}}.rb"),
            "module {{project_name:pascal}}\nend\n",
        )
        .unwrap();

        let dir_str = plugins_dir.to_string_lossy().replace('\\', "/");
        scripting::eval(&format!(r#"(plugin/discover "{dir_str}")"#));
        assert_eq!(
            scripting::eval_result(r#"(plugin/enable "zzgem")"#).unwrap(),
            ":ok"
        );

        let tpl = ed
            .templates
            .get("zzgem.gem")
            .expect("zzgem.gem registered")
            .clone();
        assert!(tpl.file_count >= 2);

        let cancel = AtomicBool::new(false);
        let dest = base.join("out");
        let summary = kernel::templates::generate::generate(
            &tpl,
            &dest,
            "demo-app",
            &HashMap::new(),
            &cancel,
        )
        .expect("generate zzgem.gem");
        assert!(summary.files.iter().any(|f| f == "demo-app.spec"));
        let module = fs::read_to_string(dest.join("lib/demo-app.rb")).unwrap();
        assert!(
            module.contains("module DemoApp"),
            "dashed name must render a PascalCase module: {module}"
        );
        assert!(!module.contains("{{"));

        let _ = fs::remove_dir_all(&base);
    });
}
