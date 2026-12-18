#![cfg(feature = "janet")]

#[macro_use]
mod helpers;

#[test]
fn json_encode_and_decode_roundtrip() {
    janet_test!(_ed, {
        let out = scripting::eval_result(
            r#"(let [encoded (json/encode {:name "magma" :version 2 :ok true :tags ["janet" "ide"] :none nil})
                     decoded (json/decode encoded)]
                 (string/format "%j"
                   [(get decoded "name")
                    (get decoded "version")
                    (get decoded "ok")
                    (length (get decoded "tags"))
                    (nil? (get decoded "none"))]))"#,
        )
        .unwrap();
        assert_eq!(out, r#""(\"magma\" 2 true 2 true)""#);
    });
}

#[test]
fn completion_publish_opens_and_populates_popup() {
    janet_test!(ed, {
        let count = scripting::eval_result(
            r#"(completion/publish
                 [{:label "println" :kind "function" :detail "fn(s)" :insert "println($1)" :snippet true}
                  {:label "print" :kind "function" :insert "print"}
                  {:label "other" :kind "variable" :insert "other"}]
                 "pri")"#,
        )
        .unwrap();
        assert_eq!(count, "2");
        assert!(ed.completion.visible);
        assert_eq!(ed.completion.prefix, "pri");
        assert_eq!(ed.completion.items.len(), 2);
        assert_eq!(ed.completion.items[0].label, "println");
        assert!(ed.completion.items[0].is_snippet);
        assert_eq!(ed.completion.items[1].label, "print");
    });
}

#[test]
fn pure_janet_formatter_transforms_text_without_external_binary() {
    janet_test!(_ed, {
        let formatted = scripting::eval_result(
            r#"(do
                 (builtin/ensure "formatter")
                 (formatter/register "demo" {:fn (fn [text &] (string/trim text))})
                 (formatter/format "demo" "  hello world  \n"))"#,
        )
        .unwrap();
        assert_eq!(formatted, r#""hello world""#);
    });
}

#[test]
fn quickfix_open_and_accept_runs_janet_fix_callback() {
    janet_test!(ed, {
        let buf_id = ed.create_buffer_from_str("demo.txt", "// TODO fix me\n");
        let opened = scripting::eval_result(&format!(
            r#"(do
                 (inspection/register "demo-todo"
                   {{:languages []
                     :severity "warning"
                     :check (fn [b _ _]
                              (if (string/find "TODO" (buffer/slice b 0 (buffer/len b)))
                                [[1 3 1 7 "Resolve TODO" "Remove TODO"]]
                                []))
                     :fix (fn [b _]
                            (buffer/delete b 0 (buffer/len b))
                            (buffer/insert b 0 "// DONE\n"))}})
                 (inspection/run-buffer {buf_id})
                 (quickfix/for-cursor {buf_id}))"#
        ))
        .unwrap();
        assert_eq!(opened, "1");
        assert!(ed.chrome.quickfix_menu.is_some());
        let menu = ed.chrome.quickfix_menu.as_ref().unwrap();
        assert_eq!(menu.items[0].title, "Remove TODO");

        kernel::state::overlay::quickfix_menu_accept(&mut ed);
        ed.events.drain_and_dispatch();

        let text = {
            let arc = ed.buffers.get(buf_id).unwrap();
            let b = arc.lock().unwrap_or_else(|e| e.into_inner());
            b.slice(0, b.len())
        };
        assert_eq!(text, "// DONE\n");
    });
}

#[test]
fn lang_intel_define_publishes_symbols_diagnostics_and_completions() {
    janet_test!(ed, {
        let buf_id = ed.create_buffer_from_str("app.demo", "fn hello() {}");
        scripting::eval_result(&format!(
            r#"(do
                 (major-mode/define "demo-mode" {{:parent "prog"}})
                 (activate-mode "demo-mode" {buf_id})
                 (lang-intel/define "demo"
                   {{:keywords ["fn" "let" "return"]
                     :analyze (fn [_ path _]
                                {{:symbols [["hello" "function" 1 3 "Greets user"]]
                                  :diagnostics [[1 0 "warning" "demo warning"]]}})}})
                 (lang-intel/analyze-buffer {buf_id}))"#
        ))
        .unwrap();

        let defs = ed.semantic.definitions("hello");
        assert_eq!(defs.len(), 1);
        assert_eq!(defs[0].name, "hello");
        assert_eq!(defs[0].file, "app.demo");

        let mut ev = std::collections::HashMap::new();
        ev.insert("buffer-id".to_string(), buf_id.to_string());
        ev.insert("language".to_string(), "demo".to_string());
        ev.insert("prefix".to_string(), "re".to_string());
        ed.events.emit("completion-requested", ev);
        ed.events.drain_and_dispatch();

        assert!(ed.completion.visible);
        assert!(ed.completion.items.iter().any(|i| i.label == "return"));
    });
}

#[test]
fn ts_ast_apis_handle_unloaded_language_safely() {
    janet_test!(ed, {
        let buf_id = ed.create_buffer_from_str("plain.txt", "hello");
        let res = scripting::eval_result(&format!(
            r#"(string/format "%j"
                 [(length (ts/syntax-errors {buf_id}))
                  (length (ts/syntax-errors-text "nonexistent-lang" "abc"))
                  (nil? (ts/query-text "nonexistent-lang" "abc" "(id) @x"))
                  (nil? (ts/node-at {buf_id} 0))])"#
        ))
        .unwrap();
        assert_eq!(res, r#""(0 0 true true)""#);
    });
}

#[test]
fn grammar_lib_path_falls_back_to_bundled_plugins_root_and_highlights_rust() {
    janet_test!(ed, {
        let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let bundled = repo_root.join("plugins");
        let rust_dylib = bundled.join("rust/grammars/tree-sitter-rust.dylib");
        if !rust_dylib.exists() {
            return;
        }
        let bundled_str = bundled.to_string_lossy().replace('\\', "/");
        let resolved = scripting::eval_result(&format!(
            r#"(do
                 (ts/set-bundled-plugins-root "{bundled_str}")
                 (ts/grammar-lib-path "/nonexistent/user/plugin/rust" "rust"))"#
        ))
        .unwrap();
        assert!(
            resolved.contains("tree-sitter-rust.wasm") || resolved.contains("tree-sitter-rust.dylib"),
            "expected bundled fallback grammar, got {resolved}"
        );

        let buf_id = ed.create_buffer_from_str("main.rs", "fn main() { let x = 42; }\n");
        let count = scripting::eval_result(&format!(
            r#"(do
                 (ts/register-grammar "rust" (ts/grammar-lib-path "/nonexistent/user/plugin/rust" "rust"))
                 (ts/set-mode-query "rust-mode" "(function_item name: (identifier) @function) (integer_literal) @constant")
                 (major-mode/define "rust-mode" {{:parent "prog"}})
                 (activate-mode "rust-mode" {buf_id})
                 (ts/highlight-buffer {buf_id})
                 (length (buffer/highlights-layer {buf_id} "syntax")))"#
        ))
        .unwrap();
        let n: usize = count.parse().unwrap_or(0);
        assert!(n >= 2, "expected Rust tree-sitter highlight ranges, got {n}");
    });
}

#[test]
fn grammar_lib_path_prefers_portable_wasm_over_native_dylib() {
    janet_test!(_ed, {
        let dir = std::env::temp_dir().join(format!("magma_wasm_pref_{}", std::process::id()));
        let gdir = dir.join("grammars");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&gdir).unwrap();
        std::fs::write(gdir.join("tree-sitter-demo.wasm"), b"").unwrap();
        std::fs::write(gdir.join("tree-sitter-demo.dylib"), b"").unwrap();
        std::fs::write(gdir.join("tree-sitter-demo.so"), b"").unwrap();

        let root = dir.to_string_lossy().replace('\\', "/");
        let resolved = scripting::eval_result(&format!(
            r#"(ts/grammar-lib-path "{root}" "demo")"#
        ))
        .unwrap();
        assert!(
            resolved.contains("tree-sitter-demo.wasm"),
            "expected .wasm to take precedence over native lib, got {resolved}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    });
}

#[test]
fn lsp_commands_fall_back_to_pure_janet_intel_without_external_server() {
    janet_test!(ed, {
        let buf_id = ed.create_buffer_from_str("main.rs", "fn greet() {\nlet x = 1;\n}\n");
        if let Some(win) = ed.view_tree.focused_window_mut() {
            win.buffer_id = Some(buf_id);
        }
        scripting::eval_result(&format!(
            r#"(do
                 (buffer/set-path {buf_id} "main.rs")
                 (major-mode/define "rust-mode" {{:parent "prog"}})
                 (activate-mode "rust-mode" {buf_id})
                 (lang-intel/define "rust"
                   {{:keywords ["fn" "let"]
                     :formatter (fn [t &] (janet-format/brace t {{:indent 4}}))
                     :analyze (fn [b p t] (janet-intel/analyze-text "rust" b p t [["fn " "function"]] ["use "]))
                     :hover (janet-intel/hover-with-ast "rust")
                     :inspections [(janet-intel/todo-inspection "rust")]
                     :intentions [(janet-intel/doc-comment-intention "rust" "///")]}})
                 (lang-intel/analyze-buffer {buf_id}))"#
        ))
        .unwrap();

        // Symbol indexed and status pill reflects pure-Janet intelligence.
        assert_eq!(ed.semantic.definitions("greet").len(), 1);

        // lsp-format runs pure-Janet formatter when no external LSP is active.
        helpers::run(&mut ed, "lsp-format");
        let text = helpers::buf_text(&ed);
        assert!(text.contains("    let x = 1;"), "expected formatted rust buffer, got:\n{text}");

        // lsp-code-actions opens pure-Janet intention menu when no external LSP is active.
        scripting::eval_result(&format!("(buffer/set-cursor {buf_id} 0)")).unwrap();
        helpers::run(&mut ed, "lsp-code-actions");
        assert!(ed.chrome.quickfix_menu.is_some(), "expected quickfix menu from lsp-code-actions");
    });
}

#[test]
fn pure_janet_inlay_hints_and_hover_card_details_work() {
    janet_test!(ed, {
        let buf_id = ed.create_buffer_from_str(
            "main.rs",
            "fn greet() {}\nlet count = 42;\nlet name = \"magma\";\n",
        );
        if let Some(win) = ed.view_tree.focused_window_mut() {
            win.buffer_id = Some(buf_id);
        }
        scripting::eval_result(&format!(
            r#"(do
                 (buffer/set-path {buf_id} "main.rs")
                 (major-mode/define "rust-mode" {{:parent "prog"}})
                 (activate-mode "rust-mode" {buf_id})
                 (lang-intel/define "rust"
                   {{:keywords ["fn" "let"]
                     :analyze (fn [b p t] (janet-intel/analyze-text "rust" b p t [["fn " "function"]] ["use "]))
                     :hover (janet-intel/hover-with-ast "rust")}})
                 (lang-intel/analyze-buffer {buf_id}))"#
        ))
        .unwrap();

        // Verify inlay hints were installed on the "lsp-inlay" layer.
        let decors = scripting::eval_result(&format!(
            r#"(string/format "%j" (buffer/decor-get {buf_id} "lsp-inlay"))"#
        ))
        .unwrap();
        assert!(decors.contains(": i32"), "expected : i32 inlay hint, got {decors}");
        assert!(decors.contains(": &str"), "expected : &str inlay hint, got {decors}");

        // Verify hover-card attaches "code" and "text" lines to ed.hover.
        ed.hover = Some(kernel::state::HoverCard {
            word: "count".into(),
            buf_key: buf_id,
            offset: 18,
            px: 0.0,
            py: 0.0,
            since: std::time::Instant::now(),
            lines: Vec::new(),
        });
        let mut ev = std::collections::HashMap::new();
        ev.insert("word".into(), "count".into());
        ev.insert("line".into(), "1".into());
        ev.insert("line-text".into(), "let count = 42;".into());
        ev.insert("path".into(), "main.rs".into());
        ed.events.emit("hover-card", ev);
        ed.events.drain_and_dispatch();

        let lines = &ed.hover.as_ref().unwrap().lines;
        assert!(
            lines.iter().any(|l| l.kind == "code" && l.text.contains("let count: i32")),
            "expected inferred code hover line for local binding, got {lines:?}"
        );
    });
}

#[test]
fn jetbrains_stub_index_powers_return_type_param_hints_and_doc_hover() {
    janet_test!(ed, {
        let src = "\
/// Compute the total score for a player.
pub fn compute_score(base: usize, bonus: usize) -> Option<u64> {
    Some((base + bonus) as u64)
}
fn main() {
    let total = compute_score(10, 5).unwrap();
}
";
        let buf_id = ed.create_buffer_from_str("game.rs", src);
        if let Some(win) = ed.view_tree.focused_window_mut() {
            win.buffer_id = Some(buf_id);
        }
        scripting::eval_result(&format!(
            r#"(do
                 (buffer/set-path {buf_id} "game.rs")
                 (major-mode/define "rust-mode" {{:parent "prog"}})
                 (activate-mode "rust-mode" {buf_id})
                 (lang-intel/define "rust"
                   {{:keywords ["fn" "let" "pub"]
                     :analyze (fn [b p t] (janet-intel/analyze-text "rust" b p t [["pub fn " "function"] ["fn " "function"]] ["use "]))
                     :hover (janet-intel/hover-with-ast "rust")}})
                 (lang-intel/analyze-buffer {buf_id}))"#
        ))
        .unwrap();

        let decors = scripting::eval_result(&format!(
            r#"(string/format "%j" (buffer/decor-get {buf_id} "lsp-inlay"))"#
        ))
        .unwrap();
        assert!(decors.contains(": u64"), "expected unwrapped return-type hint : u64, got {decors}");
        assert!(decors.contains("base: "), "expected param hint base:, got {decors}");
        assert!(decors.contains("bonus: "), "expected param hint bonus:, got {decors}");

        ed.hover = Some(kernel::state::HoverCard {
            word: "compute_score".into(),
            buf_key: buf_id,
            offset: 100,
            px: 0.0,
            py: 0.0,
            since: std::time::Instant::now(),
            lines: Vec::new(),
        });
        let mut ev = std::collections::HashMap::new();
        ev.insert("word".into(), "compute_score".into());
        ev.insert("line".into(), "5".into());
        ev.insert("line-text".into(), "    let total = compute_score(10, 5).unwrap();".into());
        ev.insert("path".into(), "game.rs".into());
        ed.events.emit("hover-card", ev);
        ed.events.drain_and_dispatch();

        let lines = &ed.hover.as_ref().unwrap().lines;
        assert!(
            lines.iter().any(|l| l.kind == "code" && l.text.contains("pub fn compute_score(base: usize, bonus: usize) -> Option<u64>")),
            "expected full signature in hover card, got {lines:?}"
        );
        assert!(
            lines.iter().any(|l| l.kind == "text" && l.text.contains("Compute the total score for a player.")),
            "expected doc comment in hover card, got {lines:?}"
        );
    });
}

#[test]
fn real_rust_plugin_enables_and_populates_inlay_hints() {
    let rust_plugin_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("magma-plugins/plugin-rust");
    if !rust_plugin_root.is_dir() {
        return;
    }
    janet_test!(ed, {
        let dir = std::env::temp_dir().join(format!("magma_real_rust_{}", std::process::id()));
        let pdir = dir.join("rust");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&pdir).unwrap();
        for f in [
            "manifest.janet",
            "main.janet",
            "intel.janet",
            "rust_stdlib.janet",
            "rust_ast.janet",
            "rust_types.janet",
            "config.janet",
            "task_parser.janet",
            "snippets.janet",
        ] {
            let src = rust_plugin_root.join(f);
            if src.is_file() {
                std::fs::copy(&src, pdir.join(f)).unwrap();
            }
        }
        let wasm_src = rust_plugin_root.join("grammars/tree-sitter-rust.wasm");
        if wasm_src.is_file() {
            std::fs::create_dir_all(pdir.join("grammars")).unwrap();
            std::fs::copy(&wasm_src, pdir.join("grammars/tree-sitter-rust.wasm")).unwrap();
        }
        let dir_str = dir.to_string_lossy().replace('\\', "/");
        let enable_res = scripting::eval_result(&format!(
            r#"(do
                 (plugin/discover "{dir_str}")
                 (plugin/enable "rust"))"#
        ))
        .unwrap();
        assert_eq!(enable_res, ":ok", "plugin/enable rust failed: {enable_res}");

        let has_intel = scripting::eval_result(r#"(truthy? (lang-intel/get "rust"))"#).unwrap();
        assert_eq!(has_intel, "true", "rust intel should be registered after enable");

        let rust_src = "\
struct User {
    /// Primary contact email.
    pub email: String,
}
impl User {
    /// Returns the user's domain.
    pub fn domain(&self) -> &str {
        &self.email
    }
}
fn inspect(users: Vec<User>) {
    let first = users.first().unwrap();
    let mail = first.email;
    let dom = first.domain();
}
";
        let buf_id = ed.create_buffer_from_str("demo.rs", rust_src);
        if let Some(win) = ed.view_tree.focused_window_mut() {
            win.buffer_id = Some(buf_id);
        }
        scripting::eval_result(&format!(
            r#"(do
                 (buffer/set-path {buf_id} "demo.rs")
                 (activate-mode "rust-mode" {buf_id})
                 (ts/ensure-language {buf_id} "rust-mode")
                 (lang-intel/analyze-buffer {buf_id}))"#
        ))
        .unwrap();
        let decors = scripting::eval_result(&format!(
            r#"(string/format "%j" (buffer/decor-get {buf_id} "lsp-inlay"))"#
        ))
        .unwrap();
        assert!(decors.contains(": &User"), "expected chained generic hint : &User, got {decors}");
        assert!(decors.contains(": String"), "expected struct field hint : String, got {decors}");
        assert!(decors.contains(": &str"), "expected impl method hint : &str, got {decors}");

        // Hover over `first.domain` should show impl method signature + rustdoc.
        ed.hover = Some(kernel::state::HoverCard {
            word: "domain".into(),
            buf_key: buf_id,
            offset: 180,
            px: 0.0,
            py: 0.0,
            since: std::time::Instant::now(),
            lines: Vec::new(),
        });
        let mut ev = std::collections::HashMap::new();
        ev.insert("word".into(), "domain".into());
        ev.insert("line".into(), "13".into());
        ev.insert("line-text".into(), "    let dom = first.domain();".into());
        ev.insert("path".into(), "demo.rs".into());
        ed.events.emit("hover-card", ev);
        ed.events.drain_and_dispatch();

        let lines = &ed.hover.as_ref().unwrap().lines;
        assert!(
            lines.iter().any(|l| l.kind == "code" && l.text.contains("pub fn domain(&self) -> &str")),
            "expected impl method signature in hover, got {lines:?}"
        );
        assert!(
            lines.iter().any(|l| l.kind == "text" && l.text.contains("Returns the user's domain.")),
            "expected impl method doc in hover, got {lines:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    });
}
