//! Theme plugin lifecycle, end to end: built-in Magma themes are always
//! available, a `:core` theme plugin bootstraps automatically, registers
//! variants and aliases, and `plugin/unload` removes exactly its themes.

#![cfg(feature = "janet")]

#[macro_use]
mod helpers;

use std::fs;
use std::path::PathBuf;

fn make_theme_plugin_fixture(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "magma_theme_plugin_{tag}_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    let pdir = root.join("plugins/zztheme");
    fs::create_dir_all(&pdir).unwrap();
    fs::write(
        pdir.join("manifest.janet"),
        r#"(plugin/define
             {:name "zztheme"
              :version "0.1.0"
              :entry "main.janet"
              :core true
              :description "Fixture theme family"
              :tags ["theme"]
              :capabilities [:editor-access]})"#,
    )
    .unwrap();
    fs::write(
        pdir.join("main.janet"),
        r#"
(def- base-chrome
  {:chrome [24 25 28] :surface-panel [37 39 43] :surface [30 31 34]
   :fill-muted [57 59 64] :fill [67 69 74] :fill-strong [78 81 87]
   :text-faint [111 115 122] :text-muted [157 160 168]
   :text-secondary [206 208 214] :text-primary [223 225 229]
   :accent [234 88 50] :accent-muted [200 120 90]
   :danger [247 84 100] :success [84 145 89] :warning [214 174 88]
   :border [57 59 64] :tab-active [44 44 47] :tab-hover [37 38 42]
   :selection [46 67 110]})
(def- base-syntax
  {:keyword [207 142 109] :string [106 171 115] :comment [122 126 133]
   :type [185 188 209] :function [86 168 245] :variable [188 190 196]
   :constant [42 172 184] :operator [169 183 198]
   :punctuation [169 183 198] :error [247 84 100] :warning [214 174 88]})
(def- base-term
  {:fg [223 225 229] :bg [30 31 34] :cursor [234 88 50]
   :ansi [[0 0 0] [250 83 85] [18 110 0] [194 195 0]
          [69 129 235] [250 84 255] [51 194 193] [173 173 173]
          [85 85 85] [251 113 114] [103 255 79] [255 255 0]
          [109 157 252] [251 130 255] [96 212 213] [238 238 238]]})

(theme/define {:name "zz-dark" :label "ZZ Dark" :mode "dark" :aliases ["zz"]
               :chrome base-chrome :syntax base-syntax :terminal base-term})
(theme/define {:name "zz-light" :label "ZZ Light" :mode "light"
               :chrome base-chrome :syntax base-syntax :terminal base-term})
"#,
    )
    .unwrap();
    root
}

#[test]
fn builtin_magma_themes_are_always_registered() {
    janet_test!(ed, {
        assert!(ed.themes.resolve("magma-dark").is_some());
        assert!(ed.themes.resolve("magma-light").is_some());
    });
}

#[test]
fn core_theme_plugin_bootstraps_resolves_aliases_and_unloads_cleanly() {
    janet_test!(ed, {
        let root = make_theme_plugin_fixture("core");
        let root_str = root.to_string_lossy().replace('\\', "/");
        scripting::eval(&format!(r#"(plugin/bootstrap "{root_str}" "")"#));

        let rec = ed.plugin_registry.get("zztheme").expect("zztheme discovered");
        assert!(rec.core, "zztheme marked :core");
        assert!(rec.loaded, "core theme plugin must load on bootstrap");
        assert!(ed.themes.resolve("zz-dark").is_some());
        assert!(ed.themes.resolve("zz-light").is_some());
        assert_eq!(
            ed.themes.resolve("zz").map(|t| t.name.as_str()),
            Some("zz-dark"),
            "alias must resolve to canonical variant"
        );

        let before_epoch = ed.themes.epoch;
        assert_eq!(
            scripting::eval_result(r#"(plugin/unload "zztheme")"#).unwrap(),
            ":ok"
        );
        assert!(ed.themes.resolve("zz-dark").is_none());
        assert!(ed.themes.resolve("zz-light").is_none());
        assert!(ed.themes.resolve("magma-dark").is_some());
        assert!(ed.themes.epoch > before_epoch);

        let _ = fs::remove_dir_all(&root);
    });
}
