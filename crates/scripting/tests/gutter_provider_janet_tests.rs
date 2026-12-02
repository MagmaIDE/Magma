#[macro_use]
mod helpers;
// Janet API tests for the GutterProvider architecture (Phase 7).

// ── gutter/add-provider ───────────────────────────────────────────────────────

#[test]
fn add_provider_registers_provider() {
    janet_test!(ed, {
        // gutter.janet pre-registers ":line-numbers" etc. via gutter/add-provider.
        let names: Vec<&str> = ed.gutter.providers.iter().map(|p| p.name()).collect();
        assert!(
            names.contains(&":line-numbers"),
            "line-numbers should be registered"
        );
        assert!(
            names.contains(&":diagnostics"),
            "diagnostics should be registered"
        );
    });
}

#[test]
fn add_provider_preserves_insertion_order() {
    janet_test!(ed, {
        let names: Vec<&str> = ed.gutter.providers.iter().map(|p| p.name()).collect();
        let bp_pos = names
            .iter()
            .position(|&n| n == ":breakpoints")
            .unwrap_or(usize::MAX);
        let ln_pos = names
            .iter()
            .position(|&n| n == ":line-numbers")
            .unwrap_or(usize::MAX);
        let fold_pos = names
            .iter()
            .position(|&n| n == ":folding")
            .unwrap_or(usize::MAX);
        assert!(
            bp_pos < ln_pos,
            "breakpoints should come before line-numbers"
        );
        assert!(ln_pos < fold_pos, "line-numbers should come before folding");
    });
}

#[test]
fn add_custom_provider_appends_to_list() {
    janet_test!(ed, {
        scripting::eval(r#"(gutter/add-provider "my-test-provider")"#);
        let names: Vec<&str> = ed.gutter.providers.iter().map(|p| p.name()).collect();
        assert!(names.contains(&"my-test-provider"));
    });
}

#[test]
fn add_provider_replaces_existing_by_name() {
    janet_test!(ed, {
        scripting::eval(r#"(gutter/add-provider "dup-provider")"#);
        scripting::eval(r#"(gutter/add-provider "dup-provider")"#);
        let count = ed
            .gutter
            .providers
            .iter()
            .filter(|p| p.name() == "dup-provider")
            .count();
        assert_eq!(count, 1);
    });
}

// ── gutter/remove-provider ────────────────────────────────────────────────────

#[test]
fn remove_provider_removes_by_name() {
    janet_test!(ed, {
        scripting::eval(r#"(gutter/add-provider "to-remove")"#);
        let before = ed.gutter.providers.iter().any(|p| p.name() == "to-remove");
        assert!(before, "provider should exist before removal");
        scripting::eval(r#"(gutter/remove-provider "to-remove")"#);
        let after = ed.gutter.providers.iter().any(|p| p.name() == "to-remove");
        assert!(!after, "provider should be gone after removal");
    });
}

// ── gutter/provider-update ────────────────────────────────────────────────────

#[test]
fn provider_update_stores_cells_in_sign_cache() {
    janet_test!(ed, {
        let key = ed.create_buffer("test.rs");
        scripting::eval(r#"(gutter/add-provider "my-marks")"#);
        let cells = r#"@[{:line 3 :text "●" :face "default"}]"#.to_string();
        scripting::eval(&format!(
            r#"(gutter/provider-update "my-marks" {key} {cells})"#
        ));
        let cached = ed.gutter.cached_cell("my-marks", key, 3);
        assert!(
            cached.is_some(),
            "cell should be cached after provider-update"
        );
        assert_eq!(cached.unwrap().text, "●");
    });
}

#[test]
fn provider_update_replaces_previous_cells() {
    janet_test!(ed, {
        let key = ed.create_buffer("test.rs");
        scripting::eval(r#"(gutter/add-provider "my-marks")"#);
        let ca = r#"@[{:line 0 :text "A" :face "default"}]"#.to_string();
        let cb = r#"@[{:line 0 :text "B" :face "default"}]"#.to_string();
        scripting::eval(&format!(
            r#"(gutter/provider-update "my-marks" {key} {ca})"#
        ));
        scripting::eval(&format!(
            r#"(gutter/provider-update "my-marks" {key} {cb})"#
        ));
        let cached = ed.gutter.cached_cell("my-marks", key, 0).unwrap();
        assert_eq!(cached.text, "B");
    });
}

#[test]
fn provider_update_emits_gutter_provider_updated_event() {
    janet_test!(ed, {
        let key = ed.create_buffer("test.rs");
        let counter = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let counter2 = counter.clone();
        ed.commands
            .register_fn("count-gutter-updated", "", vec![], move |_ed, _args| {
                counter2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            });
        scripting::eval(r#"(gutter/add-provider "evt-provider")"#);
        scripting::eval(
            r#"(event/on "gutter-provider-updated"
                 (fn [_] (editor/run-command "count-gutter-updated")))"#,
        );
        scripting::eval(&format!(
            r#"(gutter/provider-update "evt-provider" {key} [])"#
        ));
        ed.events.drain_and_dispatch();
        assert!(counter.load(std::sync::atomic::Ordering::SeqCst) > 0);
    });
}

// ── gutter/provider-list ─────────────────────────────────────────────────────

#[test]
fn provider_list_returns_all_providers() {
    janet_test!(ed, {
        let result = scripting::eval("(length (gutter/provider-list))");
        assert_eq!(result, "ok");
        assert!(!ed.gutter.providers.is_empty());
    });
}

// ── gutter/set-fold-icons ────────────────────────────────────────────────────

#[test]
fn set_fold_icons_stores_icons() {
    janet_test!(ed, {
        scripting::eval(r#"(gutter/set-fold-icons "v" ">" "my-fold-face")"#);
        assert_eq!(ed.gutter.fold_icons.open, "v");
        assert_eq!(ed.gutter.fold_icons.closed, ">");
        assert_eq!(ed.gutter.fold_icons.face, "my-fold-face");
    });
}

#[test]
fn set_fold_icons_defaults_from_gutter_janet() {
    janet_test!(ed, {
        assert_eq!(ed.gutter.fold_icons.open, "▾");
        assert_eq!(ed.gutter.fold_icons.closed, "▸");
    });
}

// ── gutter/set-line-number-format ────────────────────────────────────────────

#[test]
fn set_line_number_format_stores_fn_name() {
    janet_test!(ed, {
        scripting::eval(r#"(gutter/set-line-number-format "gutter-lnum-relative")"#);
        assert_eq!(
            ed.gutter.line_number_fn.as_deref(),
            Some("gutter-lnum-relative")
        );
    });
}

#[test]
fn set_line_number_format_nil_clears_fn() {
    janet_test!(ed, {
        scripting::eval(r#"(gutter/set-line-number-format "gutter-lnum-absolute")"#);
        scripting::eval(r#"(gutter/set-line-number-format nil)"#);
        assert!(ed.gutter.line_number_fn.is_none());
    });
}

// ── :run-gutter (main entry-point play icon) ─────────────────────────────────

#[test]
fn run_gutter_marks_main_function_with_green_play_icon() {
    janet_test!(ed, {
        // Rust buffer with fn main() on line 2 (0-based).
        let buf = ed.create_buffer("main.rs");
        {
            let mut b = ed.buffers.get(buf).unwrap().lock().unwrap();
            b.insert(0, "use std::io;\n\nfn main() {\n    println!(\"hi\");\n}\n");
            b.major_mode = kernel::text_engine::MajorMode::Custom("rust-mode".to_string());
        }
        scripting::eval(&format!(r#"(run-gutter/refresh {buf})"#));

        let cell = ed
            .gutter
            .cached_cell(":run-gutter", buf, 2)
            .expect("fn main() line should carry a play marker");
        assert_eq!(cell.text, "▶");
        assert_eq!(cell.style.fg, ed.theme_color("diff-add"));
        assert!(cell.style.bold);
        assert!(
            ed.gutter.cached_cell(":run-gutter", buf, 0).is_none(),
            "non-main lines stay blank"
        );

        // Python buffer with if __name__ == "__main__": on line 1.
        let py_buf = ed.create_buffer("app.py");
        {
            let mut b = ed.buffers.get(py_buf).unwrap().lock().unwrap();
            b.insert(
                0,
                "def helper(): pass\nif __name__ == \"__main__\":\n    helper()\n",
            );
            b.major_mode = kernel::text_engine::MajorMode::Custom("python-mode".to_string());
        }
        scripting::eval(&format!(r#"(run-gutter/refresh {py_buf})"#));
        let py_cell = ed
            .gutter
            .cached_cell(":run-gutter", py_buf, 1)
            .expect("python __main__ guard should carry a play marker");
        assert_eq!(py_cell.text, "▶");
        assert_eq!(py_cell.style.fg, ed.theme_color("diff-add"));
    });
}

#[test]
fn clicking_run_gutter_play_icon_invokes_run_config() {
    janet_test!(ed, {
        let called = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = std::sync::Arc::clone(&called);
        ed.commands.register_fn(
            "run-config",
            "stub run-config",
            vec![kernel::command::args::ArgSpec::optional(
                "name",
                kernel::command::args::ArgType::String,
                kernel::command::args::ArgValue::String(String::new()),
            )],
            move |_ed, _args| {
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            },
        );

        let buf = ed.create_buffer("main.go");
        {
            let mut b = ed.buffers.get(buf).unwrap().lock().unwrap();
            b.insert(0, "package main\n\nfunc main() {}\n");
            b.major_mode = kernel::text_engine::MajorMode::Custom("go-mode".to_string());
        }
        scripting::eval(&format!(r#"(run-gutter/refresh {buf})"#));
        scripting::eval(&format!(
            r#"(event/emit "gutter-clicked" {{"column" ":run-gutter" "buf" "{buf}" "line" "2"}})"#
        ));
        ed.events.drain_and_dispatch();

        assert!(
            called.load(std::sync::atomic::Ordering::SeqCst),
            "clicking the ▶ marker on func main() must invoke run-config"
        );
    });
}

#[test]
fn builtin_layout_puts_markers_before_line_numbers() {
    janet_test!(ed, {
        let names: Vec<&str> = ed.gutter.providers.iter().map(|p| p.name()).collect();
        let pos = |n: &str| names.iter().position(|&x| x == n).unwrap_or(usize::MAX);
        assert!(pos(":breakpoints") < pos(":run-gutter"), "{names:?}");
        assert!(pos(":run-gutter") < pos(":line-numbers"), "{names:?}");
        assert!(pos(":line-numbers") < pos(":folding"), "{names:?}");
        assert!(pos(":folding") < pos(":git-signs"), "{names:?}");
        let run = ed
            .gutter
            .providers
            .iter()
            .find(|p| p.name() == ":run-gutter")
            .expect("run gutter registered");
        assert_eq!(run.width(), 2, "the run triangle gets a two-cell slot");
    });
}

#[test]
fn run_gutter_skips_excluded_roots_and_debounces_buffer_changed() {
    janet_test!(ed, {
        let dir = std::env::temp_dir().join(format!("magma_rg_excl_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("target")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        let root = dir.to_string_lossy().to_string();
        kernel::project::open_root(&mut ed, &root).unwrap();
        ed.project_manager.detect(&root);

        let excl_path = format!("{root}/target/gen.rs");
        let excl_buf = ed.create_buffer(&excl_path);
        {
            let mut b = ed.buffers.get(excl_buf).unwrap().lock().unwrap();
            b.path = Some(excl_path);
            b.insert(0, "fn main() {}\n");
            b.major_mode = kernel::text_engine::MajorMode::Custom("rust-mode".to_string());
        }
        scripting::eval(&format!(r#"(run-gutter/refresh {excl_buf})"#));
        assert!(
            ed.gutter.cached_cell(":run-gutter", excl_buf, 0).is_none(),
            "excluded roots must not be scanned by run-gutter"
        );

        let src_path = format!("{root}/src/main.rs");
        let src_buf = ed.create_buffer(&src_path);
        {
            let mut b = ed.buffers.get(src_buf).unwrap().lock().unwrap();
            b.path = Some(src_path);
            b.insert(0, "fn main() {}\n");
            b.major_mode = kernel::text_engine::MajorMode::Custom("rust-mode".to_string());
        }
        scripting::eval(&format!(r#"(run-gutter/refresh {src_buf})"#));
        assert!(
            ed.gutter.cached_cell(":run-gutter", src_buf, 0).is_some(),
            "source root should receive ▶ marker"
        );
        // Mutating buffer and emitting buffer-changed immediately should be debounced.
        {
            let mut b = ed.buffers.get(src_buf).unwrap().lock().unwrap();
            b.insert(0, "\n");
        }
        scripting::eval(&format!(
            r#"(event/emit "buffer-changed" {{"buffer-id" "{src_buf}"}})"#
        ));
        ed.dispatch_events_scoped();
        assert!(
            ed.gutter.cached_cell(":run-gutter", src_buf, 0).is_some(),
            "rapid buffer-changed must be debounced and retain previous cached marker"
        );

        let _ = std::fs::remove_dir_all(&dir);
    });
}
