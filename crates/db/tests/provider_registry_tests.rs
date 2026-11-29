//! Provider registry tests: stable ids, declarative connection schemas,
//! config persistence, registration validation, and opening a real
//! connection from a config.

use std::sync::atomic::{AtomicU32, Ordering};

use db::model::NodeKind;
use db::provider::{
    CatalogCapability, ConnectionConfig, ConnectionParams, Credentials, FormKind, ProviderCategory,
    ProviderRegistry, register_sql_providers, sql_data_source, sql_session,
};
use db::{DriverKind, SslMode};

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
fn sql_data_source_maps_params_by_schema_field_ids() {
    let config = ConnectionConfig {
        source_id: 42,
        provider: db::provider::ProviderId::new("postgres"),
        params: ConnectionParams::from_pairs([
            ("host", "db.internal"),
            ("port", "5433"),
            ("database", "analytics"),
            ("user", "alice"),
            ("ssl-mode", "require"),
            ("trust-cert", "true"),
            ("url", ""),
        ]),
    };
    let source = sql_data_source("postgres", &config).expect("source");
    assert_eq!(source.id, 42);
    assert_eq!(source.kind, DriverKind::Postgres);
    assert_eq!(source.host, "db.internal");
    assert_eq!(source.port, 5433);
    assert_eq!(source.database, "analytics");
    assert_eq!(source.user, "alice");
    assert_eq!(source.ssl_mode, SslMode::Require);
    assert!(source.trust_cert);
    assert_eq!(source.url, None);

    // Missing port falls back to the driver default; missing host refuses.
    let minimal = ConnectionConfig {
        source_id: 1,
        provider: db::provider::ProviderId::new("sqlserver"),
        params: ConnectionParams::from_pairs([("host", "mssql.corp")]),
    };
    let src = sql_data_source("sqlserver", &minimal).expect("source");
    assert_eq!(src.port, 1433);
    assert_eq!(src.user, "sa");

    let hostless = ConnectionConfig {
        source_id: 2,
        provider: db::provider::ProviderId::new("mysql"),
        params: ConnectionParams::default(),
    };
    assert!(sql_data_source("mysql", &hostless).is_err());

    // Non-builtin providers refuse.
    let unknown = ConnectionConfig {
        source_id: 3,
        provider: db::provider::ProviderId::new("oracle"),
        params: ConnectionParams::default(),
    };
    assert!(sql_data_source("oracle", &unknown).is_err());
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
    let conn = factory
        .open(&config, &Credentials::new().with("password", ""))
        .expect("open sqlite");
    let mut session = sql_session(conn);
    let roots = session.children(None).expect("root children");
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].kind, NodeKind::Database);
    assert!(session.server_label().starts_with("SQLite"));

    let _ = std::fs::remove_file(&path);
}
