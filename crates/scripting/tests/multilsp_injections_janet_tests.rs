#[cfg(feature = "janet")]
#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;

    #[test]
    fn multilsp_attach_detach_and_ts_injections_from_janet() {
        janet_test!(ed, {
            let buf_id = ed.create_buffer_from_str("doc.md", "Hello\n```python\nprint(1)\n```\n");
            scripting::eval(&format!(
                r#"(do
                     (lsp/attach-buffer {buf_id} "typescript")
                     (lsp/attach-buffer {buf_id} "tailwindcss")
                     (ts/register-injection "custom" "(string) @injection.content"))"#
            ));

            assert_eq!(
                ed.lsp.languages_for_buffer(buf_id),
                vec!["typescript", "tailwindcss"]
            );
            assert!(ed.integrations.ts_injections.query_for("custom").is_some());

            scripting::eval(&format!(
                r#"(do
                     (def found (ts/injections {buf_id} "markdown"))
                     (assert (= (length found) 1))
                     (assert (= (get (first found) :language) "python"))
                     (lsp/detach-buffer {buf_id} "tailwindcss"))"#
            ));
            assert_eq!(ed.lsp.languages_for_buffer(buf_id), vec!["typescript"]);
        });
    }

    #[test]
    fn language_define_wires_folds_and_injections_files() {
        janet_test!(ed, {
            let dir = std::env::temp_dir().join(format!(
                "magma-lang-inj-{}",
                std::process::id()
            ));
            let _ = std::fs::create_dir_all(&dir);
            let folds_path = dir.join("folds.scm");
            let inj_path = dir.join("injections.scm");
            std::fs::write(&folds_path, "(block) @fold\n").unwrap();
            std::fs::write(&inj_path, "(fenced_code_block) @injection.content\n").unwrap();
            let folds_str = folds_path.to_string_lossy().replace('\\', "/");
            let inj_str = inj_path.to_string_lossy().replace('\\', "/");

            let res = scripting::eval(&format!(
                r#"(do
                     (language/define
                       {{:id "demo-inj"
                         :extensions ["dinj"]
                         :folds "{folds_str}"
                         :injections "{inj_str}"}})
                     (assert (get *ts-mode-fold-queries* "demo-inj-mode"))
                     (def b (buffer/create "a.md" "```rust\nfn main() {{}}\n```\n"))
                     (assert (indexed? (ts/highlight-injections b *ts-mode-queries* "markdown"))))"#
            ));
            assert_eq!(res, "ok", "eval failed: {res:?}");
            assert_eq!(
                ed.integrations.ts_injections.query_for("demo-inj"),
                Some("(fenced_code_block) @injection.content\n")
            );
            let _ = std::fs::remove_dir_all(&dir);
        });
    }
}
