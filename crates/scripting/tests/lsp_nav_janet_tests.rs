#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;

    #[test]
    fn lsp_nav_and_formatting_functions_are_registered_and_safe_without_server() {
        janet_test!(ed, {
            ed.create_buffer_from_str("main.rs", "fn main() {}\n");
            for expr in [
                r#"(lsp/type-definition "rust")"#,
                r#"(lsp/implementation "rust")"#,
                r#"(lsp/declaration "rust")"#,
                r#"(lsp/formatting "rust" 4 true)"#,
                r#"(lsp/code-actions "rust")"#,
            ] {
                let res = scripting::eval_result(expr).expect(expr);
                assert_eq!(res, "nil");
            }
        });
    }

    #[test]
    fn lsp_apply_text_edits_updates_buffer_in_reverse_order() {
        janet_test!(ed, {
            let key = ed.create_buffer_from_str("fmt.rs", "fn main(){\nlet x=1;\n}\n");
            let edits = r#"[
                {"range":{"start":{"line":0,"character":9},"end":{"line":0,"character":10}},"newText":" {"},
                {"range":{"start":{"line":1,"character":0},"end":{"line":1,"character":8}},"newText":"    let x = 1;"}
            ]"#;
            let code = format!(r#"(lsp/apply-text-edits {:?} {})"#, edits, key);
            scripting::eval(&code);

            let arc = ed.buffers.get(key).unwrap();
            let buf = arc.lock().unwrap();
            assert_eq!(buf.slice(0, buf.len()), "fn main() {\n    let x = 1;\n}\n");
        });
    }
}
