#[macro_use]
mod helpers;

// ── keymap/list ───────────────────────────────────────────────────────────────

#[test]
fn keymap_list_layer_returns_array() {
    let _lock = helpers::acquire_janet_lock();
    let mut ed = helpers::make_editor_with_buffer("hello\n");
    scripting::init(&mut ed);
    let _editor_scope = scripting::EditorScope::new(&mut ed);
    let r = scripting::eval("(array? (keymap/list \"vim\"))");
    assert_eq!(r, "ok");
}

#[test]
fn keymap_list_layer_contains_set_binding() {
    let _lock = helpers::acquire_janet_lock();
    let mut ed = helpers::make_editor_with_buffer("hello\n");
    scripting::init(&mut ed);
    let _editor_scope = scripting::EditorScope::new(&mut ed);
    scripting::eval(r#"(keymap/set "ctrl-x" "save-buffer" "testlayer")"#);
    let r = scripting::eval(
        r#"(def bs (keymap/list "testlayer")) (def found (find (fn [p] (= (p 0) "ctrl-x")) bs)) (not (nil? found))"#,
    );
    assert_eq!(r, "ok");
    let bindings = ed.keymaps.list_layer("testlayer");
    assert!(
        bindings
            .iter()
            .any(|(k, v)| k == "ctrl-x" && v == "save-buffer")
    );
}

#[test]
fn keymap_list_layer_empty_for_unknown_layer() {
    let _lock = helpers::acquire_janet_lock();
    let mut ed = helpers::make_editor_with_buffer("hello\n");
    scripting::init(&mut ed);
    let _editor_scope = scripting::EditorScope::new(&mut ed);
    let r = scripting::eval("(= 0 (length (keymap/list \"nonexistent-layer\")))");
    assert_eq!(r, "ok");
}

// ── quickfix/set and quickfix/get ─────────────────────────────────────────────

#[test]
fn quickfix_set_replaces_list() {
    let _lock = helpers::acquire_janet_lock();
    let mut ed = helpers::make_editor_with_buffer("hello\n");
    scripting::init(&mut ed);
    let _editor_scope = scripting::EditorScope::new(&mut ed);
    let r = scripting::eval(r#"(quickfix/set [{:filename "a.rs" :line 1 :col 1 :message "err"}])"#);
    assert_eq!(r, "ok");
    assert_eq!(ed.search.results.len(), 1);
    assert_eq!(ed.search.results[0].filename, "a.rs");
    assert_eq!(ed.search.results[0].line, 1);
    assert_eq!(ed.search.results[0].message, "err");
}

#[test]
fn quickfix_set_clears_with_empty_array() {
    let _lock = helpers::acquire_janet_lock();
    let mut ed = helpers::make_editor_with_buffer("hello\n");
    scripting::init(&mut ed);
    let _editor_scope = scripting::EditorScope::new(&mut ed);
    scripting::eval(r#"(quickfix/set [{:filename "a.rs" :line 1 :col 1 :message "e"}])"#);
    assert_eq!(ed.search.results.len(), 1);
    scripting::eval("(quickfix/set [])");
    assert_eq!(ed.search.results.len(), 0);
}

#[test]
fn quickfix_get_returns_all_entries() {
    let _lock = helpers::acquire_janet_lock();
    let mut ed = helpers::make_editor_with_buffer("hello\n");
    scripting::init(&mut ed);
    let _editor_scope = scripting::EditorScope::new(&mut ed);
    scripting::eval(
        r#"(quickfix/set [
             {:filename "x.rs" :line 2 :col 3 :message "warning"}
             {:filename "y.rs" :line 5 :col 1 :message "error"}])"#,
    );
    let r = scripting::eval("(= 2 (length (quickfix/get)))");
    assert_eq!(r, "ok");
    assert_eq!(ed.search.results.len(), 2);
    assert_eq!(ed.search.results[0].filename, "x.rs");
    assert_eq!(ed.search.results[1].filename, "y.rs");
}
