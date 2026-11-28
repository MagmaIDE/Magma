#[cfg(feature = "janet")]
#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;

    #[test]
    fn multilsp_attach_detach_and_ts_injections_from_janet() {
        janet_test!(ed, {
            let buf_id = ed.create_buffer_from_str(
                "doc.md",
                "Hello\n```python\nprint(1)\n```\n",
            );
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
            assert!(ed.ts_injections.query_for("custom").is_some());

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
}
