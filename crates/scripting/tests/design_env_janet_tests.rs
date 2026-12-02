#[cfg(feature = "janet")]
#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;

    #[test]
    fn design_and_env_apis_work_from_janet() {
        janet_test!(ed, {
            let buf_id = ed.create_buffer_from_str("style.css", "a { color: #ff5500; }");
            let env_path =
                std::env::temp_dir().join(format!("magma_env_test_{}.env", std::process::id()));
            std::fs::write(&env_path, "DB_PASS=supersecret\nPORT=3000\n").unwrap();

            scripting::eval(&format!(
                r###"(do
                     (def cols (design/scan-colors {buf_id}))
                     (assert (= (length cols) 1))
                     (assert (= (get (first cols) :r) 255))
                     (def toks (design/parse-tokens ":root {{ --accent: #00ff00; }}"))
                     (assert (= (length toks) 1))
                     (def masked (env/mask "TOKEN=abc123\n"))
                     (assert (not (string/find "abc123" masked)))
                     (run-config/register "api" "cargo" @["run"])
                     (def n (env/load-into-run-config "api" "{}"))
                     (assert (= n 2)))"###,
                env_path.to_string_lossy()
            ));

            let cfg = ed
                .project_manager
                .run_configs
                .named("api")
                .expect("api config");
            assert_eq!(
                cfg.env.get("DB_PASS").map(String::as_str),
                Some("supersecret")
            );
            assert_eq!(cfg.env.get("PORT").map(String::as_str), Some("3000"));
            let _ = std::fs::remove_file(&env_path);
        });
    }
}
