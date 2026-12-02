use kernel::state::devtools::{
    TestExplorerState, TestStatus, discover_tests_in_text, parse_http_requests, parse_lcov,
    request_at_line,
};

#[test]
fn parses_http_file_with_variables_headers_and_body() {
    let http = r#"@host = http://localhost:8080

### List users
GET {{host}}/users
Accept: application/json

### Create user
POST {{host}}/users
Content-Type: application/json

{"name": "Ada"}
"#;
    let reqs = parse_http_requests(http);
    assert_eq!(reqs.len(), 2);
    assert_eq!(reqs[0].name.as_deref(), Some("List users"));
    assert_eq!(reqs[0].method, "GET");
    assert_eq!(reqs[0].url, "http://localhost:8080/users");
    assert_eq!(
        reqs[0].headers,
        vec![("Accept".into(), "application/json".into())]
    );

    assert_eq!(reqs[1].method, "POST");
    assert_eq!(reqs[1].body, r#"{"name": "Ada"}"#);

    let at = request_at_line(http, reqs[1].start_line).expect("request at line");
    assert_eq!(at.method, "POST");
}

#[test]
fn discovers_tests_across_rust_ts_python_and_go() {
    let rs = "#[test]\nfn adds_numbers() {}\n#[tokio::test]\nasync fn runs_async() {}\n";
    let ts = "test('renders button', () => {});\nit(\"submits form\", () => {});\n";
    let py = "def test_login():\n    pass\n";
    let go = "func TestHandler(t *testing.T) {}\n";

    let mut explorer = TestExplorerState::default();
    let rs_items = discover_tests_in_text("src/lib.rs", "rust", rs);
    assert_eq!(rs_items.len(), 2);
    assert_eq!(rs_items[0].name, "adds_numbers");
    assert_eq!(rs_items[1].name, "runs_async");

    explorer.upsert_for_file("src/lib.rs", rs_items);
    assert!(explorer.set_status("src/lib.rs::adds_numbers", TestStatus::Passed));
    assert!(explorer.set_status("src/lib.rs::runs_async", TestStatus::Failed));
    assert_eq!(explorer.summary(), (1, 1, 2));

    assert_eq!(
        discover_tests_in_text("a.test.ts", "typescript", ts).len(),
        2
    );
    assert_eq!(discover_tests_in_text("test_a.py", "python", py).len(), 1);
    assert_eq!(discover_tests_in_text("a_test.go", "go", go).len(), 1);
}

#[test]
fn parses_lcov_coverage_records() {
    let lcov = "SF:src/main.rs\nDA:10,3\nDA:11,0\nend_of_record\n";
    let cov = parse_lcov(lcov);
    assert_eq!(cov.get("src/main.rs"), Some(&vec![(10, 3), (11, 0)]));
}
