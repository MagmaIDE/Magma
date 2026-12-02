#![cfg(feature = "janet")]

mod helpers;

#[test]
fn janet_registers_lists_and_unregisters_declarative_http_provider() {
    janet_test!(_ed, {
        let def = r#"{
            "format_version": 1,
            "id": "es-janet-test",
            "label": "Elasticsearch Test",
            "version": 1,
            "category": "search",
            "base_url_field": "url",
            "schema": [
                {"id": "url", "label": "URL", "kind": "text", "required": true},
                {"id": "api-key", "label": "API Key", "kind": "secret", "required": false}
            ],
            "auth": {"type": "bearer", "secret_field": "api-key"},
            "capabilities": ["catalog", "read"],
            "catalog": {
                "list_path": "/_cat/indices?format=json",
                "items_pointer": "",
                "id_field": "index",
                "label_field": "index",
                "node_kind": "index"
            },
            "read": {
                "method": "GET",
                "path_template": "/{resource}/_search?size={limit}",
                "rows_pointer": "/hits/hits",
                "source_pointer": "/_source"
            }
        }"#;
        let expr = format!("(db/provider-register `{def}`)");
        assert_eq!(scripting::eval(&expr), "ok");

        // Observable Rust-side registry state
        let providers = db::provider::list_providers();
        assert!(providers.iter().any(|p| p.id.as_str() == "es-janet-test"));

        // Janet-side listing sees the newly registered provider
        let listed =
            scripting::eval_result(r#"(some |(= ($ :id) "es-janet-test") (db/provider-list))"#)
                .expect("list");
        assert_eq!(listed, "true");

        // Builtin native providers cannot be unregistered from Janet
        assert_ne!(
            scripting::eval(r#"(db/provider-unregister "sqlite")"#),
            "ok"
        );

        // Dynamic providers unregister cleanly
        let removed = scripting::eval_result(r#"(db/provider-unregister "es-janet-test")"#)
            .expect("unregister");
        assert_eq!(removed, "true");
        assert!(
            !db::provider::list_providers()
                .iter()
                .any(|p| p.id.as_str() == "es-janet-test")
        );
    });
}

#[test]
fn janet_rejects_unbacked_capabilities_and_ssrf_paths() {
    janet_test!(_ed, {
        // Claims catalog without providing catalog endpoint mapping
        let bad_cap = r#"(db/provider-register `{"format_version":1,"id":"bad-cap","label":"Bad","version":1,"category":"http","schema":[{"id":"url","label":"URL","kind":"text","required":true}],"capabilities":["catalog"]}`)"#;
        assert_ne!(scripting::eval(bad_cap), "ok");
        assert!(
            !db::provider::list_providers()
                .iter()
                .any(|p| p.id.as_str() == "bad-cap")
        );

        // Rejects absolute URL in list_path (arbitrary-fetch / SSRF guard)
        let bad_path = r#"(db/provider-register `{"format_version":1,"id":"bad-path","label":"Bad","version":1,"category":"http","schema":[{"id":"url","label":"URL","kind":"text","required":true}],"capabilities":["catalog"],"catalog":{"list_path":"https://evil.example/steal","id_field":"id","label_field":"id"}}`)"#;
        assert_ne!(scripting::eval(bad_path), "ok");
    });
}
