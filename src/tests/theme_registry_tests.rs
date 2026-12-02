//! The theme registry: plugin-contributed theme definitions resolve by id
//! and alias, same-owner re-registration replaces, cross-owner collisions
//! and bad labels are rejected, and unloading an owner removes its themes.

use kernel::state::themes::{Palette, ThemeDef, ThemeMode, ThemeRegistry};

fn def(name: &str, owner: Option<&str>) -> ThemeDef {
    let p = |v: u8| Palette {
        chrome: (v, v, v),
        surface_panel: (v, v, v),
        surface: (v, v, v),
        fill_muted: (v, v, v),
        fill: (v, v, v),
        fill_strong: (v, v, v),
        text_faint: (v, v, v),
        text_muted: (v, v, v),
        text_secondary: (v, v, v),
        text_primary: (v, v, v),
        accent: (v, v, v),
        danger: (v, v, v),
        success: (v, v, v),
        accent_muted: (v, v, v),
        warning: (v, v, v),
        border: (v, v, v),
        tab_active: (v, v, v),
        tab_hover: (v, v, v),
        selection: (v, v, v),
        syntax: kernel::state::themes::Syntax {
            keyword: (v, v, v),
            string: (v, v, v),
            comment: (v, v, v),
            type_: (v, v, v),
            function: (v, v, v),
            variable: (v, v, v),
            constant: (v, v, v),
            operator: (v, v, v),
            punctuation: (v, v, v),
            error: (v, v, v),
            warning: (v, v, v),
        },
        terminal: kernel::state::themes::TerminalPalette {
            fg: (v, v, v),
            bg: (v, v, v),
            cursor: (v, v, v),
            ansi: [(v, v, v); 16],
        },
    };
    ThemeDef {
        name: name.to_string(),
        label: name.replace('-', " "),
        mode: ThemeMode::Dark,
        aliases: Vec::new(),
        palette: p(10),
        owner: owner.map(String::from),
    }
}

#[test]
fn register_and_get_round_trips() {
    let mut reg = ThemeRegistry::default();
    reg.register(def("ayu-dark", Some("ayu"))).unwrap();
    let t = reg.get("ayu-dark").unwrap();
    assert_eq!(t.label, "ayu dark");
    assert_eq!(t.mode, ThemeMode::Dark);
    assert_eq!(t.owner.as_deref(), Some("ayu"));
    assert_eq!(reg.count(), 1);
}

#[test]
fn list_preserves_registration_order() {
    let mut reg = ThemeRegistry::default();
    for name in ["tokyo-night", "ayu-dark", "magma-dark"] {
        reg.register(def(name, Some("x"))).unwrap();
    }
    let names: Vec<&str> = reg.list().iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["tokyo-night", "ayu-dark", "magma-dark"]);
}

#[test]
fn alias_resolves_to_the_canonical_theme() {
    let mut reg = ThemeRegistry::default();
    let mut mocha = def("catppuccin-mocha", Some("catppuccin"));
    mocha.aliases = vec!["mocha".into()];
    reg.register(mocha).unwrap();
    assert_eq!(reg.resolve("mocha").unwrap().name, "catppuccin-mocha");
    assert_eq!(
        reg.resolve("catppuccin-mocha").unwrap().name,
        "catppuccin-mocha"
    );
    assert!(reg.resolve("mocha-latte").is_none());
    // The alias is not itself a theme name.
    assert!(reg.get("mocha").is_none());
}

#[test]
fn re_register_same_owner_replaces_in_place() {
    let mut reg = ThemeRegistry::default();
    reg.register(def("ayu-dark", Some("ayu"))).unwrap();
    reg.register(def("magma-dark", Some("magma"))).unwrap();
    let mut updated = def("ayu-dark", Some("ayu"));
    updated.label = "Ayu Dark".into();
    reg.register(updated).unwrap();
    assert_eq!(reg.count(), 2, "replacement, not a second entry");
    assert_eq!(reg.get("ayu-dark").unwrap().label, "Ayu Dark");
    // Order keeps the original slot.
    let names: Vec<&str> = reg.list().iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["ayu-dark", "magma-dark"]);
}

#[test]
fn cross_owner_name_collision_is_rejected() {
    let mut reg = ThemeRegistry::default();
    reg.register(def("ayu-dark", Some("ayu"))).unwrap();
    let err = reg.register(def("ayu-dark", Some("other"))).unwrap_err();
    assert!(err.contains("already registered"), "{err}");
}

#[test]
fn alias_taken_by_another_theme_is_rejected() {
    let mut reg = ThemeRegistry::default();
    let mut mocha = def("catppuccin-mocha", Some("catppuccin"));
    mocha.aliases = vec!["mocha".into()];
    reg.register(mocha).unwrap();
    let mut thief = def("latte", Some("catppuccin"));
    thief.aliases = vec!["mocha".into()];
    let err = reg.register(thief).unwrap_err();
    assert!(err.contains("alias"), "{err}");
}

#[test]
fn invalid_names_and_labels_are_rejected() {
    let mut reg = ThemeRegistry::default();
    assert!(reg.register(def("Ayu Dark", None)).is_err(), "no uppercase");
    assert!(
        reg.register(def("ayu_dark", None)).is_err(),
        "no underscores"
    );
    assert!(reg.register(def("", None)).is_err(), "no empty ids");
    let mut unnamed = def("ok-name", None);
    unnamed.label = String::new();
    assert!(reg.register(unnamed).is_err(), "label required");
    let mut ugly = def("ok-name", None);
    ugly.label = "Ayu_Mirage".into();
    assert!(reg.register(ugly).is_err(), "labels must not contain '_'");
}

#[test]
fn remove_owner_drops_only_that_plugins_themes() {
    let mut reg = ThemeRegistry::default();
    reg.register(def("ayu-dark", Some("ayu"))).unwrap();
    reg.register(def("ayu-light", Some("ayu"))).unwrap();
    reg.register(def("magma-dark", Some("magma"))).unwrap();
    let mut core = def("fallback", None);
    core.aliases = vec!["fb".into()];
    reg.register(core).unwrap();

    let removed = reg.remove_owner("ayu");
    assert_eq!(removed, 2);
    assert!(reg.get("ayu-dark").is_none());
    assert!(reg.resolve("ayu-light").is_none());
    assert!(reg.get("magma-dark").is_some());
    assert!(reg.resolve("fb").is_some(), "unowned themes survive");

    assert_eq!(reg.remove_owner("ayu"), 0);
}

#[test]
fn epoch_bumps_on_every_mutation() {
    let mut reg = ThemeRegistry::default();
    let start = reg.epoch;
    reg.register(def("ayu-dark", Some("ayu"))).unwrap();
    assert_eq!(reg.epoch, start + 1);
    reg.register(def("ayu-dark", Some("ayu"))).unwrap();
    assert_eq!(reg.epoch, start + 2, "replacement is also a mutation");
    reg.remove_owner("ayu");
    assert_eq!(reg.epoch, start + 3);
    reg.remove_owner("ayu");
    assert_eq!(reg.epoch, start + 3, "removing nothing is not a mutation");
}

#[test]
fn editor_starts_with_an_empty_registry() {
    let ed = kernel::state::Editor::new(Box::new(kernel::storage::disk::DiskFileSystem::new()));
    assert_eq!(ed.themes.count(), 0);
    assert_eq!(ed.themes.epoch, 0);
}
