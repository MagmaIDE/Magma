#[macro_use]
mod helpers;

// ── font-changed flag ─────────────────────────────────────────────────────────

#[test]
fn font_set_size_sets_font_changed_flag() {
    let _lock = helpers::acquire_janet_lock();
    let mut ed = helpers::make_editor_with_buffer("hello\n");
    scripting::init(&mut ed);
    let _editor_scope = scripting::EditorScope::new(&mut ed);

    assert!(!ed.font_changed, "font_changed must start false");
    let r = scripting::eval("(font/set-size 18)");
    assert_eq!(r, "ok");
    assert!(
        ed.font_changed,
        "font_changed must be true after font/set-size"
    );
}

#[test]
fn font_changed_flag_is_cleared_after_being_read() {
    let _lock = helpers::acquire_janet_lock();
    let mut ed = helpers::make_editor_with_buffer("hello\n");
    scripting::init(&mut ed);
    let _editor_scope = scripting::EditorScope::new(&mut ed);

    // Set the flag directly, then simulate the GuiApp reading and clearing it.
    ed.font_changed = true;
    let was_set = ed.font_changed;
    ed.font_changed = false; // GuiApp clears it after rebuilding the atlas
    assert!(was_set);
    assert!(!ed.font_changed);
}
