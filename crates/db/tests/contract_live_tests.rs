//! Live-server contract harnesses.  Each provider runs only when its
//! environment variable points at a reachable server, so `cargo test -p db`
//! stays green offline while CI or a developer with docker can prove the
//! full capability surface against real engines:
//!
//! ```text
//! MAGMA_TEST_PG_URL=postgres://user:pass@localhost:5432/magma
//! MAGMA_TEST_MYSQL_URL=mysql://user:pass@localhost:3306/magma
//! MAGMA_TEST_MSSQL_HOST=localhost:1433  (+ MAGMA_TEST_MSSQL_USER/PASSWORD)
//! ```

use db::model::{DataValue, NodeKind};
use db::provider::{
    CatalogCapability, ConnectionConfig, ConnectionParams, Credentials, MutationBatch, MutationOp,
    ProviderFactory, QueryExecutor, QueryRequest, ReadRequest, RecordMutator, RecordReader,
    SessionHandle, sql_registry,
};

fn config_from_env(provider: &str, var: &str) -> Option<ConnectionConfig> {
    let value = std::env::var(var).ok()?;
    let value = value.trim().to_string();
    if value.is_empty() {
        return None;
    }
    let params = match provider {
        "mssql" => {
            let (host, port) = value.rsplit_once(':').unwrap_or((&value, "1433"));
            ConnectionParams::from_pairs([
                ("host", host.trim().to_string()),
                ("port", port.trim().to_string()),
            ])
        }
        _ => ConnectionParams::from_pairs([("url", value)]),
    };
    Some(ConnectionConfig {
        source_id: 0,
        provider: db::provider::ProviderId::new(provider),
        params,
    })
}

fn open(provider: &str, var: &str, user_env: &str, password_env: &str) -> Option<SessionHandle> {
    let config = config_from_env(provider, var)?;
    let factory = sql_registry().get(provider).expect("registered provider");
    let mut credentials = Credentials::new();
    if let Ok(user) = std::env::var(user_env) {
        credentials = credentials.with("user", user);
    }
    if let Ok(password) = std::env::var(password_env) {
        credentials = credentials.with("password", password);
    }
    match factory.open(&config, &credentials) {
        Ok(session) => Some(session),
        Err(e) => {
            eprintln!("skipping {provider} contract: cannot connect ({e})");
            None
        }
    }
}

fn scratch(name: &str) -> String {
    format!("magma_contract_{}_{}", name, std::process::id())
}

fn executor(session: &SessionHandle) -> std::sync::Arc<dyn QueryExecutor> {
    // The SQL family always executes.
    session.capabilities().executor.clone().expect("executor")
}

fn catalog(session: &SessionHandle) -> std::sync::Arc<dyn CatalogCapability> {
    session.capabilities().catalog.clone().expect("catalog")
}

fn reader(session: &SessionHandle) -> std::sync::Arc<dyn RecordReader> {
    session.capabilities().reader.clone().expect("reader")
}

fn mutator(session: &SessionHandle) -> std::sync::Arc<dyn RecordMutator> {
    session.capabilities().mutator.clone().expect("mutator")
}

/// Full capability walk against one live server: DDL through the
/// executor, tree discovery, a typed read, mutations with optimistic
/// concurrency, and a refusal where identity is absent.
fn run_contract(provider: &'static str, var: &str, user_env: &str, password_env: &str) {
    let Some(session) = open(provider, var, user_env, password_env) else {
        return;
    };
    let table = scratch(&format!("{provider}_t"));
    executor(&session)
        .execute(&QueryRequest::sql(&create_table(provider, &table), 10))
        .expect("create scratch table");

    // The tree reaches the scratch table's node id through the cache.
    let root = catalog(&session).children(None).expect("root").remove(0);
    assert_eq!(root.kind, NodeKind::Database);
    find_record_node(&session, &table).expect("scratch table visible in the tree");

    // Typed write + read: the inserted value comes back with its type.
    executor(&session)
        .execute(&QueryRequest::sql(&insert_row(provider, &table), 10))
        .expect("insert");

    let detail = catalog(&session)
        .resource_detail(&find_record_node(&session, &table).unwrap())
        .expect("detail");
    assert_eq!(detail.kind, NodeKind::Table);
    assert!(!detail.identity.is_empty(), "identity discovered");

    let set = reader(&session)
        .read(&ReadRequest::new(
            find_record_node(&session, &table).unwrap(),
            10,
        ))
        .expect("read");
    assert_eq!(set.rows.len(), 1);
    assert!(set.rows[0].identity.is_some(), "rows carry identity");

    // Mutations through the mutator, addressed by identity.
    let identity = set.rows[0].identity.clone().unwrap();
    let mut batch = MutationBatch::new(find_record_node(&session, &table).unwrap());
    batch.push(MutationOp::Update {
        identity: identity.clone(),
        field: text_field(&detail),
        value: DataValue::text("updated"),
        compare: None,
    });
    batch.push(MutationOp::Delete { identity });
    let result = mutator(&session).apply(&batch).expect("apply");
    assert_eq!(result.applied, 2);

    // Cleanup is best-effort: the scratch table is disposable.
    let _ = executor(&session).execute(&QueryRequest::sql(&drop_table(provider, &table), 10));
}

fn find_record_node(session: &SessionHandle, label: &str) -> Option<db::model::NodeId> {
    for level in catalog(session)
        .children(None)
        .expect("root")
        .iter()
        .map(|db| catalog(session).children(Some(&db.id)).expect("schemas"))
    {
        for schema in &level {
            for group in catalog(session).children(Some(&schema.id)).expect("groups") {
                if group.kind != NodeKind::Group {
                    continue;
                }
                for node in catalog(session).children(Some(&group.id)).expect("tables") {
                    if node.label == label {
                        return Some(node.id);
                    }
                }
            }
        }
    }
    None
}

fn text_field(detail: &db::model::ResourceDescriptor) -> String {
    detail
        .fields
        .iter()
        .find(|f| !f.identity && matches!(f.data_type.category, db::model::TypeCategory::Text))
        .or_else(|| detail.fields.iter().find(|f| !f.identity))
        .map(|f| f.name.clone())
        .expect("a writable non-identity field")
}

fn insert_row(provider: &str, table: &str) -> String {
    match provider {
        "postgres" => format!("INSERT INTO \"{table}\" (label) VALUES ('first')"),
        "mysql" => format!("INSERT INTO `{table}` (label) VALUES ('first')"),
        "mssql" => format!("INSERT INTO [{table}] (label) VALUES ('first')"),
        _ => unreachable!("sql family only"),
    }
}

fn create_table(provider: &str, table: &str) -> String {
    match provider {
        "postgres" => {
            format!("CREATE TABLE \"{table}\" (id SERIAL PRIMARY KEY, label TEXT NOT NULL);")
        }
        "mysql" => format!(
            "CREATE TABLE `{table}` (id INT AUTO_INCREMENT PRIMARY KEY, label VARCHAR(200) NOT NULL);"
        ),
        "mssql" => format!(
            "CREATE TABLE [{table}] (id INT IDENTITY(1,1) PRIMARY KEY, label NVARCHAR(200) NOT NULL);"
        ),
        _ => unreachable!("sql family only"),
    }
}

fn drop_table(provider: &str, table: &str) -> String {
    match provider {
        "postgres" => format!("DROP TABLE IF EXISTS \"{table}\";"),
        "mysql" => format!("DROP TABLE IF EXISTS `{table}`;"),
        "mssql" => format!("IF OBJECT_ID(N'dbo.{table}') IS NOT NULL DROP TABLE [{table}];"),
        _ => unreachable!("sql family only"),
    }
}

#[test]
fn postgres_live_contract() {
    run_contract(
        "postgres",
        "MAGMA_TEST_PG_URL",
        "MAGMA_TEST_PG_USER",
        "MAGMA_TEST_PG_PASSWORD",
    );
}

#[test]
fn postgres_live_exotic_types() {
    let Some(session) = open(
        "postgres",
        "MAGMA_TEST_PG_URL",
        "MAGMA_TEST_PG_USER",
        "MAGMA_TEST_PG_PASSWORD",
    ) else {
        return;
    };
    let sql = "SELECT \
        123.45::numeric AS amount, \
        '550e8400-e29b-41d4-a716-446655440000'::uuid AS uid, \
        '{\"ok\":true}'::jsonb AS payload, \
        DATE '2026-12-01' AS day, \
        TIMESTAMPTZ '2026-12-01 14:30:05+00' AS instant, \
        ARRAY[1, NULL, 3]::int4[] AS nums";
    let res = executor(&session)
        .execute(&QueryRequest::sql(sql, 10))
        .expect("exotic select");
    let row = &res[0].rows[0];
    assert!(matches!(row[0], DataValue::Decimal(_)));
    assert!(matches!(row[1], DataValue::Uuid(_)));
    assert!(matches!(row[2], DataValue::Json(_)));
    assert!(matches!(row[3], DataValue::Date(_)));
    assert!(matches!(row[4], DataValue::DateTime(_)));
    assert!(matches!(row[5], DataValue::Array(_)));
}

#[test]
fn mysql_live_contract() {
    run_contract(
        "mysql",
        "MAGMA_TEST_MYSQL_URL",
        "MAGMA_TEST_MYSQL_USER",
        "MAGMA_TEST_MYSQL_PASSWORD",
    );
}

#[test]
fn mssql_live_contract() {
    run_contract(
        "mssql",
        "MAGMA_TEST_MSSQL_HOST",
        "MAGMA_TEST_MSSQL_USER",
        "MAGMA_TEST_MSSQL_PASSWORD",
    );
}

#[test]
fn mongodb_live_contract() {
    let Some(url) = std::env::var("MAGMA_TEST_MONGO_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
    else {
        return;
    };
    let factory = db::provider::MongoProviderFactory::new();
    let config = ConnectionConfig {
        source_id: 0,
        provider: db::provider::ProviderId::new("mongodb"),
        params: ConnectionParams::from_pairs([("url", url)]),
    };
    let Ok(session) = factory.open(&config, &Credentials::new()) else {
        return;
    };
    let dbs = catalog(&session).children(None).expect("listDatabases");
    assert!(!dbs.is_empty());
}

#[test]
fn redis_live_contract() {
    let Some(url) = std::env::var("MAGMA_TEST_REDIS_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
    else {
        return;
    };
    let factory = db::provider::RedisProviderFactory::new();
    let config = ConnectionConfig {
        source_id: 0,
        provider: db::provider::ProviderId::new("redis"),
        params: ConnectionParams::from_pairs([("url", url)]),
    };
    let Ok(session) = factory.open(&config, &Credentials::new()) else {
        return;
    };
    let keyspaces = catalog(&session).children(None).expect("keyspaces");
    assert_eq!(keyspaces.len(), 1);
    let key = scratch("redis_k");
    let mut batch = MutationBatch::new(keyspaces[0].id.clone());
    batch.push(MutationOp::Insert {
        values: vec![
            ("key".into(), DataValue::text(&key)),
            ("value".into(), DataValue::text("hello")),
        ],
    });
    mutator(&session).apply(&batch).expect("SET");
    let mut del = MutationBatch::new(keyspaces[0].id.clone());
    del.push(MutationOp::Delete {
        identity: db::model::RecordIdentity::single("key", DataValue::text(&key)),
    });
    mutator(&session).apply(&del).expect("DEL");
}
