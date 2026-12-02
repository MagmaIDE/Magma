#[macro_use]
mod helpers;

// ── The bundled default pack ─────────────────────────────────────────────────

#[test]
fn default_pack_resolves_files_to_asset_names() {
    janet_test!(_ed, {
        let rs = scripting::eval_result(r#"(icons/lookup "main.rs")"#).unwrap();
        assert_eq!(rs, "\"tech/rust\"");
        let toml = scripting::eval_result(r#"(icons/lookup "Cargo.toml")"#).unwrap();
        assert_eq!(toml, "\"tech/cargo\"");
        let py = scripting::eval_result(r#"(icons/lookup "app.py")"#).unwrap();
        assert_eq!(py, "\"tech/python\"");
        let unknown = scripting::eval_result(r#"(icons/lookup "x.zzzz")"#).unwrap();
        assert_eq!(
            unknown, "\"file/doc\"",
            "unknown extensions use the pack default"
        );
    });
}

#[test]
fn default_pack_asset_names_all_exist_in_the_registry() {
    janet_test!(_ed, {
        // Spot-check the registry contract the pack relies on; the
        // slint-shell suite scans every reference in icons.janet.
        for name in [
            "tech/rust",
            "tech/python",
            "tech/cargo",
            "tech/janet",
            "file/doc",
            "file/folder-solid",
            "file/flask",
            "ui/database",
        ] {
            let q = format!(r#"(icons/asset-exists "{name}")"#);
            assert_eq!(scripting::eval_result(&q).unwrap(), "true", "{name}");
        }
        assert_eq!(
            scripting::eval_result(r#"(icons/asset-exists "tech/nope")"#).unwrap(),
            "false"
        );
    });
}

// ── Pack installation forms ──────────────────────────────────────────────────

#[test]
fn set_pack_accepts_asset_color_key_and_glyph_forms() {
    janet_test!(_ed, {
        let spec = r#"
            (icons/set-pack "test-pack"
              @{:files @{"rs" ["tech/rust" "icon-rust"]
                         "md" "file/doc"
                         "bin" 0xE001
                         "col" [0xE002 [1 2 3]]}
                 :default-file ["file/doc" "icon-muted"]})"#;
        assert_eq!(scripting::eval_result(spec).unwrap(), "nil");
        assert_eq!(
            scripting::eval_result(r#"(icons/lookup "x.rs")"#).unwrap(),
            "\"tech/rust\""
        );
        assert_eq!(
            scripting::eval_result(r#"(icons/lookup "x.md")"#).unwrap(),
            "\"file/doc\""
        );
        assert_eq!(
            scripting::eval_result(r#"(icons/current)"#).unwrap(),
            "\"test-pack\""
        );
    });
}

#[test]
fn set_pack_rejects_unknown_asset_names() {
    janet_test!(_ed, {
        let r = scripting::eval_result(
            r#"(icons/set-pack "bad" @{:files @{"rs" "tech/not-a-real-icon"}})"#,
        );
        assert!(r.is_err(), "unknown assets must fail at pack install");
        // The active pack is untouched by the failed install.
        assert_eq!(
            scripting::eval_result(r#"(icons/current)"#).unwrap(),
            "\"default\""
        );
    });
}

// ── Overrides ────────────────────────────────────────────────────────────────

#[test]
fn override_accepts_asset_and_tuple_forms_and_restores() {
    janet_test!(_ed, {
        assert_eq!(
            scripting::eval_result(r#"(icons/override "rs" "tech/python")"#).unwrap(),
            "nil"
        );
        assert_eq!(
            scripting::eval_result(r#"(icons/lookup "main.rs")"#).unwrap(),
            "\"tech/python\""
        );
        // Bracket-tuple form: asset + color key.
        assert_eq!(
            scripting::eval_result(r#"(icons/override "rs" ["tech/go" "icon-go"])"#).unwrap(),
            "nil"
        );
        assert_eq!(
            scripting::eval_result(r#"(icons/lookup "main.rs")"#).unwrap(),
            "\"tech/go\""
        );
        // nil clears the override; the pack value survives.
        assert_eq!(
            scripting::eval_result(r#"(icons/override "rs" nil)"#).unwrap(),
            "nil"
        );
        assert_eq!(
            scripting::eval_result(r#"(icons/lookup "main.rs")"#).unwrap(),
            "\"tech/rust\""
        );
    });
}

#[test]
fn use_default_restores_the_bundled_pack_after_a_custom_install() {
    janet_test!(_ed, {
        scripting::eval_result(r#"(icons/set-pack "temp" @{:default-file "file/doc"})"#).unwrap();
        assert_eq!(
            scripting::eval_result(r#"(icons/current)"#).unwrap(),
            "\"temp\""
        );
        scripting::eval_result(r#"(icons/use-default)"#).unwrap();
        assert_eq!(
            scripting::eval_result(r#"(icons/current)"#).unwrap(),
            "\"default\""
        );
        assert_eq!(
            scripting::eval_result(r#"(icons/lookup "main.rs")"#).unwrap(),
            "\"tech/rust\""
        );
    });
}
