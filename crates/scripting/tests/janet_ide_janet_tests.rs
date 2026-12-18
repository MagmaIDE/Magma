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
