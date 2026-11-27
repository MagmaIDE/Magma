#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;

    #[test]
    fn run_gutter_register_handler_marks_and_dispatches_custom_matches() {
        janet_test!(ed, {
            let key = ed.create_buffer_from_str(
                "sample_test.go",
                "package main\n\nfunc TestAlpha(t *testing.T) {}\n",
            );
            ed.buffers.get(key).unwrap().lock().unwrap().major_mode =
                kernel::text_engine::MajorMode::Custom("go-mode".into());
            let setup = format!(
                r#"
                (var *clicked-match* nil)
                (run-gutter/register-handler "go"
                  (fn [trimmed _lines _idx]
                    (when (string/has-prefix? "func Test" trimmed) "TestAlpha"))
                  (fn [_buf _line m] (set *clicked-match* m)))
                (run-gutter/refresh {key})
                "#
            );
            scripting::eval(&setup);
            let mut payload = std::collections::HashMap::new();
            payload.insert("column".to_string(), ":run-gutter".to_string());
            payload.insert("buf".to_string(), key.to_string());
            payload.insert("line".to_string(), "2".to_string());
            ed.events.emit("gutter-clicked", payload);
            ed.events.drain_and_dispatch();

            let res = scripting::eval_result("*clicked-match*").unwrap();
            assert_eq!(res, "\"TestAlpha\"");
        });
    }
}
