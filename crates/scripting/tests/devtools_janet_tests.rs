#[cfg(feature = "janet")]
#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;

    #[test]
    fn http_test_explorer_and_lcov_apis_work_from_janet() {
        janet_test!(ed, {
            let buf_id = ed.create_buffer_from_str(
                "lib.rs",
                "#[test]\nfn my_unit_test() {}\n",
            );
            scripting::eval(&format!(
                r#"(do
                     (def reqs (http/parse-requests "GET https://example.com/health\n"))
                     (assert (= (length reqs) 1))
                     (assert (= (get (first reqs) :method) "GET"))
                     (def found (test/discover-buffer {buf_id} "rust"))
                     (assert (= (length found) 1))
                     (def tid (get (first found) :id))
                     (assert (test/set-status tid "passed"))
                     (def sum (test/summary))
                     (assert (= (get sum :passed) 1))
                     (def cov (coverage/parse-lcov "SF:a.rs\nDA:4,2\nend_of_record\n"))
                     (assert (= (length (get cov "a.rs")) 1)))"#
            ));

            assert_eq!(ed.tests.summary(), (1, 0, 1));
        });
    }
}
