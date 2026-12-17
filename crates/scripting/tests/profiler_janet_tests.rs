#[cfg(feature = "janet")]
#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;

    #[test]
    fn coverage_and_profiler_apis_work_from_janet() {
        janet_test!(ed, {
            let res = scripting::eval(
                r#"(do
                     (def sum (coverage/load-lcov "SF:src/a.rs\nDA:1,2\nDA:2,0\nend_of_record\n"))
                     (assert (= (get sum :covered) 1))
                     (assert (= (get sum :total) 2))
                     (def fsum (coverage/file-summary "src/a.rs"))
                     (assert (= (get fsum :covered) 1))
                     (def hot (profile/load-folded "bench" "main;hot 80\nmain;cold 20\n"))
                     (assert (= (get (first hot) :name) "hot"))
                     (assert (= (get (first hot) :samples) 80)))"#,
            );
            assert_eq!(res, "ok", "eval failed: {res:?}");
            assert!(ed.profiler.show_coverage_gutter);
            assert_eq!(ed.profiler.coverage.line_hits("src/a.rs", 1), Some(2));
            assert!(ed.profiler.last_profile.is_some());

            let res2 = scripting::eval(r#"(coverage/clear)"#);
            assert_eq!(res2, "ok");
            assert!(!ed.profiler.show_coverage_gutter);
            assert!(ed.profiler.coverage.is_empty());
        });
    }
}
