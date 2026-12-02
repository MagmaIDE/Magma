//! The bundled theme plugins, end to end: every family enables cleanly
//! through the manifest pipeline, registers complete themes (the
//! `theme/define` validator rejects an incomplete one at load), legacy
//! aliases resolve, and unloading a plugin removes exactly its themes.

#![cfg(feature = "janet")]

#[macro_use]
mod helpers;

use std::path::PathBuf;

fn plugins_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("plugins")
}

const THEME_PLUGINS: [&str; 9] = [
    "magma",
    "catppuccin",
    "monokai",
    "ayu",
    "dracula",
    "tokyo-night",
    "noctis",
    "bluloco",
    "gruvbox",
];

fn enable_theme_plugins() {
    let dir = plugins_dir();
    let dir_str = dir.to_str().unwrap().replace('\\', "/");
    scripting::eval(&format!(r#"(plugin/discover "{dir_str}")"#));
    for plugin in THEME_PLUGINS {
        let res =
            scripting::eval_result(&format!(r#"(plugin/enable "{plugin}")"#)).unwrap_or_default();
        assert_eq!(res, ":ok", "theme plugin {plugin} should enable cleanly");
    }
}

#[test]
fn bundled_theme_plugins_enable_and_register_every_variant() {
    janet_test!(_ed, {
        enable_theme_plugins();

        let count: usize = scripting::eval_result(r#"(length (theme/list))"#)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert_eq!(
            count, 36,
            "magma:2 catppuccin:4 monokai:2 ayu:3 dracula:2 tokyo-night:4 noctis:11 bluloco:2 gruvbox:6"
        );

        let expected = [
            "magma-dark",
            "magma-light",
            "catppuccin-mocha",
            "catppuccin-macchiato",
            "catppuccin-frappe",
            "catppuccin-latte",
            "monokai",
            "monokai-light",
            "ayu-dark",
            "ayu-mirage",
            "ayu-light",
            "dracula",
            "alucard",
            "tokyo-night",
            "tokyo-night-storm",
            "tokyo-night-moon",
            "tokyo-night-light",
            "noctis",
            "noctis-azureus",
            "noctis-bordo",
            "noctis-hibernus",
            "noctis-lilac",
            "noctis-lux",
            "noctis-minimus",
            "noctis-obscuro",
            "noctis-sereno",
            "noctis-uva",
            "noctis-viola",
            "bluloco-dark",
            "bluloco-light",
            "gruvbox",
            "gruvbox-dark",
            "gruvbox-dark-hard",
            "gruvbox-dark-soft",
            "gruvbox-light",
            "gruvbox-light-hard",
            "gruvbox-light-soft",
        ];
        for name in expected {
            let res =
                scripting::eval_result(&format!(r#"(if (theme/resolve "{name}") "yes" "no")"#))
                    .unwrap_or_default();
            assert_eq!(res, r#""yes""#, "theme {name} should be registered");
        }
    });
}

#[test]
fn plugin_bootstrap_enables_the_core_theme_plugins_on_its_own() {
    janet_test!(_ed, {
        // The production startup path: discovery plus :core plugins
        // enabling right after.  If this registers every family, the
        // Settings picker sees them on the first frame.
        let repo = plugins_dir()
            .parent()
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        scripting::eval(&format!(r#"(plugin/bootstrap "{repo}" "")"#));

        let res = scripting::eval_result(r#"(length (theme/list))"#).unwrap_or_default();
        assert_eq!(res, "36", "bootstrap itself must register every theme");

        // Core plugins report as loaded, not merely discovered.
        let loaded = scripting::eval_result(
            r#"(string/join (map |(get $ :name) (filter |(get $ :core) (plugin/list))) "|")"#,
        )
        .unwrap_or_default();
        assert_eq!(
            loaded,
            r#""ayu|bluloco|catppuccin|dracula|gruvbox|magma|monokai|noctis|tokyo-night""#
        );
    });
}

#[test]
fn every_theme_has_a_clean_unique_label_and_a_valid_mode() {
    janet_test!(_ed, {
        enable_theme_plugins();

        let labels =
            scripting::eval_result(r#"(string/join (map |(get $ :label) (theme/list)) "|")"#)
                .unwrap_or_default();
        let labels: Vec<&str> = labels.trim_matches('"').split('|').collect();
        let mut seen = std::collections::HashSet::new();
        for label in &labels {
            assert!(!label.contains('_'), "label {label:?} must not contain '_'");
            assert!(seen.insert(*label), "duplicate label {label:?}");
        }

        let modes = scripting::eval_result(
            r#"(string/join (map |(string (get $ :mode)) (theme/list)) "|")"#,
        )
        .unwrap_or_default();
        for mode in modes.trim_matches('"').split('|') {
            assert!(
                mode == "dark" || mode == "light",
                "mode {mode} must be dark or light"
            );
        }
    });
}

#[test]
fn legacy_aliases_resolve_to_the_canonical_ids() {
    janet_test!(_ed, {
        enable_theme_plugins();
        let aliases = [
            ("mocha", "catppuccin-mocha"),
            ("latte", "catppuccin-latte"),
            ("frappe", "catppuccin-frappe"),
            ("macchiato", "catppuccin-macchiato"),
            ("monokai-dark", "monokai"),
            ("ayu", "ayu-dark"),
            ("dracula-classic", "dracula"),
            ("dracula-light", "alucard"),
            ("tokyonight", "tokyo-night"),
            ("tokyonight-storm", "tokyo-night-storm"),
            ("tokyonight-day", "tokyo-night-light"),
            ("azureus", "noctis-azureus"),
            ("uva", "noctis-uva"),
            ("gruvbox", "gruvbox-dark"),
            ("gruvbox-dark-medium", "gruvbox-dark"),
            ("gruvbox-light-medium", "gruvbox-light"),
        ];
        for (alias, canonical) in aliases {
            let res = scripting::eval_result(&format!(r#"(get (theme/resolve "{alias}") :name)"#))
                .unwrap_or_default();
            assert_eq!(res, format!(r#""{canonical}""#), "alias {alias}");
        }
    });
}

#[test]
fn the_enriched_ayu_family_carries_the_official_palette() {
    janet_test!(ed, {
        enable_theme_plugins();

        // Mirage — the variant this migration adds.
        let mirage = ed.themes.get("ayu-mirage").expect("ayu-mirage registered");
        assert_eq!(mirage.label, "Ayu Mirage");
        assert_eq!(mirage.mode, kernel::state::themes::ThemeMode::Dark);
        assert_eq!(mirage.palette.accent, (255, 204, 102));
        assert_eq!(mirage.palette.surface, (36, 41, 54));
        assert_eq!(mirage.palette.syntax.string, (213, 255, 128));

        // Dark: the corrected official comment/foreground ramp.
        let dark = ed.themes.get("ayu-dark").expect("ayu-dark registered");
        assert_eq!(dark.palette.syntax.comment, (90, 102, 115));
        assert_eq!(dark.palette.syntax.operator, (242, 150, 104));
        assert_eq!(dark.palette.surface, (16, 20, 28));

        // Light is tagged as light so the toggle crosses modes cleanly.
        let light = ed.themes.get("ayu-light").expect("ayu-light registered");
        assert_eq!(light.mode, kernel::state::themes::ThemeMode::Light);
    });
}

#[test]
fn bluloco_carries_the_official_palette() {
    janet_test!(ed, {
        enable_theme_plugins();

        let dark = ed
            .themes
            .get("bluloco-dark")
            .expect("bluloco-dark registered");
        assert_eq!(dark.label, "Bluloco Dark");
        assert_eq!(dark.palette.surface, (40, 44, 52));
        assert_eq!(dark.palette.syntax.keyword, (16, 177, 254));
        assert_eq!(dark.palette.terminal.cursor, (255, 204, 0));
        // Upstream styles operators with the punctuation purple.
        assert_eq!(
            dark.palette.syntax.operator,
            dark.palette.syntax.punctuation
        );

        let light = ed
            .themes
            .get("bluloco-light")
            .expect("bluloco-light registered");
        assert_eq!(light.mode, kernel::state::themes::ThemeMode::Light);
        assert_eq!(light.palette.accent, (0, 153, 225));
        assert_eq!(light.palette.terminal.cursor, (243, 20, 89));
    });
}

#[test]
fn gruvbox_carries_the_official_palette() {
    janet_test!(ed, {
        enable_theme_plugins();

        let dark = ed
            .themes
            .get("gruvbox-dark")
            .expect("gruvbox-dark registered");
        assert_eq!(dark.label, "Gruvbox Dark");
        assert_eq!(dark.mode, kernel::state::themes::ThemeMode::Dark);
        assert_eq!(dark.palette.surface, (40, 40, 40));
        assert_eq!(dark.palette.accent, (254, 128, 25));
        assert_eq!(dark.palette.syntax.string, (184, 187, 38));
        assert_eq!(dark.palette.syntax.comment, (146, 131, 116));
        assert_eq!(dark.palette.terminal.ansi[1], (204, 36, 29));
        assert_eq!(dark.palette.terminal.ansi[9], (251, 73, 52));

        // Hard and soft swap only the editor/terminal background.
        let hard = ed
            .themes
            .get("gruvbox-dark-hard")
            .expect("gruvbox-dark-hard registered");
        assert_eq!(hard.palette.surface, (29, 32, 33));
        assert_eq!(hard.palette.terminal.bg, (29, 32, 33));
        assert_eq!(hard.palette.syntax.string, dark.palette.syntax.string);
        let soft = ed
            .themes
            .get("gruvbox-dark-soft")
            .expect("gruvbox-dark-soft registered");
        assert_eq!(soft.palette.surface, (50, 48, 47));
        assert_eq!(soft.palette.terminal.bg, (50, 48, 47));

        // Light uses the faded ramp upstream styles with.
        let light = ed
            .themes
            .get("gruvbox-light")
            .expect("gruvbox-light registered");
        assert_eq!(light.mode, kernel::state::themes::ThemeMode::Light);
        assert_eq!(light.palette.surface, (251, 241, 199));
        assert_eq!(light.palette.syntax.string, (121, 116, 14));
        assert_eq!(light.palette.syntax.comment, (146, 131, 116));
        assert_eq!(light.palette.terminal.ansi[9], (157, 0, 6));
    });
}

#[test]
fn unloading_a_family_removes_its_themes_and_bumps_the_epoch() {
    janet_test!(ed, {
        enable_theme_plugins();
        let before = (ed.themes.count(), ed.themes.epoch);

        let res = scripting::eval_result(r#"(plugin/unload "ayu")"#).unwrap_or_default();
        assert_eq!(res, ":ok");

        assert_eq!(ed.themes.count(), before.0 - 3, "ayu's three themes go");
        assert!(ed.themes.get("ayu-dark").is_none());
        assert!(ed.themes.resolve("ayu").is_none(), "its aliases go too");
        assert!(
            ed.themes.get("tokyo-night").is_some(),
            "other families stay"
        );
        assert!(ed.themes.epoch > before.1, "the shell must re-apply");
    });
}

#[test]
fn an_incomplete_theme_is_rejected_at_load_with_the_key_named() {
    janet_test!(_ed, {
        let missing = scripting::eval_result(
            r#"(string (try
                 (theme/define
                   {:name "broken-theme" :label "Broken" :mode "dark"
                    :chrome {:chrome [1 2 3] :surface [4 5 6]}
                    :syntax {:keyword [1 2 3]}
                    :terminal {:fg [1 2 3] :bg [1 2 3] :cursor [1 2 3]
                               :ansi [[1 2 3]]}})
                 ([e] (string "ERR: " e))))"#,
        )
        .unwrap_or_default();
        assert!(missing.contains("ERR"), "must fail loudly: {missing}");
        assert!(
            missing.contains("chrome") || missing.contains("syntax"),
            "the offending key is named: {missing}"
        );

        let bad_mode = scripting::eval_result(
            r#"(string (try
                 (theme/define
                   {:name "broken-mode" :label "Broken" :mode "sepia"
                    :chrome {:chrome [1 2 3] :surface [4 5 6]}
                    :syntax {:keyword [1 2 3]}
                    :terminal {:fg [1 2 3] :bg [1 2 3] :cursor [1 2 3]
                               :ansi [[1 2 3]]}})
                 ([e] (string "ERR: " e))))"#,
        )
        .unwrap_or_default();
        assert!(bad_mode.contains("mode"), "{bad_mode}");

        let registered =
            scripting::eval_result(r#"(if (theme/resolve "broken-theme") "yes" "no")"#)
                .unwrap_or_default();
        assert_eq!(registered, r#""no""#, "a rejected theme must not register");
    });
}
