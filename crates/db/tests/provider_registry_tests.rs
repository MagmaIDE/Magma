//! Provider registry tests: stable ids, declarative connection schemas,
//! config persistence, registration validation, and opening a real
//! connection from a config.

use std::sync::atomic::{AtomicU32, Ordering};

use db::model::NodeKind;
use db::provider::{
    ConnectionConfig, ConnectionParams, Credentials, FormKind, ProviderCategory, ProviderRegistry,
    register_sql_providers,
};

fn registry() -> ProviderRegistry {
    let mut r = ProviderRegistry::new();
    register_sql_providers(&mut r);
    r
}

#[test]
fn registry_lists_the_builtin_sql_providers() {
    let r = registry();
    let ids: Vec<&str> = r.providers().iter().map(|d| d.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["sqlite", "postgres", "mysql", "mariadb", "sqlserver"]
    );
    let pg = r.get("postgres").expect("postgres registered");
    assert_eq!(pg.descriptor().label, "PostgreSQL");
    assert_eq!(pg.descriptor().category, ProviderCategory::Sql);
    assert_eq!(pg.descriptor().version, 1);
    assert!(r.get("oracle").is_none());
    assert_eq!(r.len(), 5);
}

#[test]
fn sqlite_is_declared_embedded_with_a_path_form() {
    let r = registry();
    let d = r.get("sqlite").expect("sqlite").descriptor();
    assert_eq!(d.category, ProviderCategory::Embedded);
    assert_eq!(d.schema.len(), 1);
    let path = &d.schema[0];
    assert_eq!(path.id, "path");
    assert_eq!(path.kind, FormKind::Path);
    assert!(path.required);
    // SQL providers declare networked forms instead.
    let pg = r.get("postgres").expect("postgres").descriptor();
    assert!(pg.schema.iter().any(|f| f.id == "host" && f.required));
    assert!(
        pg.schema
            .iter()
            .any(|f| f.id == "password" && f.kind == FormKind::Secret)
    );
    assert!(
        pg.schema
            .iter()
            .any(|f| f.id == "ssl-mode" && matches!(f.kind, FormKind::Choice(_)))
    );
    assert_eq!(
        pg.schema
            .iter()
            .find(|f| f.id == "port")
            .and_then(|f| f.default.as_deref()),
        Some("5432")
    );
}

#[test]
fn registration_validates_and_rejects_duplicates() {
    // A duplicate id is refused.
    let mut dup = ProviderRegistry::new();
    register_sql_providers(&mut dup);
    let again = db::provider::builtin_sql_factory("sqlite").expect("factory");
    let err = dup
        .register(Box::new(again))
        .expect_err("duplicate registration");
    assert!(err.contains("already registered"));

    // An unknown builtin id refuses cleanly.
    assert!(db::provider::builtin_sql_factory("oracle").is_err());
}

#[test]
fn connection_config_round_trips_through_json() {
    let config = ConnectionConfig {
        source_id: 7,
        provider: db::provider::ProviderId::new("postgres"),
        params: ConnectionParams::from_pairs([
            ("host", "db.example.com"),
            ("port", "5433"),
            ("ssl-mode", "require"),
        ]),
    };
    let json = serde_json::to_string(&config).expect("serialize");
    assert!(json.contains("\"provider\":\"postgres\""));
    let back: ConnectionConfig = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, config);
    // Param order survives the round trip.
    let keys: Vec<&str> = back.params.iter().map(|(k, _)| k).collect();
    assert_eq!(keys, vec!["host", "port", "ssl-mode"]);
}

#[test]
fn sqlite_opens_from_a_registry_config_end_to_end() {
    static FILE_SEQ: AtomicU32 = AtomicU32::new(0);
    let path = std::env::temp_dir().join(format!(
        "magma_registry_{}_{}.db",
        std::process::id(),
        FILE_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, []).expect("touch db file");

    let config = ConnectionConfig {
        source_id: 9,
        provider: db::provider::ProviderId::new("sqlite"),
        params: ConnectionParams::from_pairs([("path", path.to_string_lossy().as_ref())]),
    };
    let r = registry();
    let factory = r.get("sqlite").expect("sqlite");
    let session = factory
        .open(&config, &Credentials::new().with("password", ""))
        .expect("open sqlite");
    let roots = session
        .capabilities()
        .catalog
        .as_ref()
        .expect("catalog")
        .children(None)
        .expect("root children");
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].kind, NodeKind::Database);
    assert!(session.label().starts_with("SQLite"));

    let _ = std::fs::remove_file(&path);
}
