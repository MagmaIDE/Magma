//! SQLite contract tests: the capability surface over a real offline
//! engine.  These are the reusable provider-conformance checks the other
//! SQL providers join once environment-gated harnesses land.

use std::sync::atomic::{AtomicU32, Ordering};

use db::model::{CatalogNode, DataValue, NodeId, NodeKind, RecordIdentity, ResourceDescriptor, RecordSet, TypeCategory};
use db::provider::{
    CatalogCapability, ConnectionConfig, ConnectionParams, Credentials, Filter, MutationBatch,
    MutationOp, MutationResult, Predicate, PredicateOp, QueryExecutor, QueryRequest, ReadRequest,
    RecordMutator, RecordReader, SessionHandle, SortKey, StatementResult, sql_registry,
};

/// Capability-surface helpers: the contract tests go through the session
/// handle exactly like the kernel will, never through a concrete session.
fn children(session: &SessionHandle, node: Option<&NodeId>) -> Result<Vec<CatalogNode>, String> {
    session
        .capabilities()
        .catalog
        .as_ref()
        .expect("catalog capability")
        .children(node)
}

fn resource_detail(session: &SessionHandle, node: &NodeId) -> Result<ResourceDescriptor, String> {
    session
        .capabilities()
        .catalog
        .as_ref()
        .expect("catalog capability")
        .resource_detail(node)
}

fn read(session: &SessionHandle, request: &ReadRequest) -> Result<RecordSet, String> {
    session.capabilities().reader.as_ref().expect("reader").read(request)
}

fn apply(session: &SessionHandle, batch: &MutationBatch) -> Result<MutationResult, String> {
    session.capabilities().mutator.as_ref().expect("mutator").apply(batch)
}

fn execute(session: &SessionHandle, request: &QueryRequest) -> Result<Vec<StatementResult>, String> {
    session.capabilities().executor.as_ref().expect("executor").execute(request)
}

static FILE_SEQ: AtomicU32 = AtomicU32::new(0);

struct TempDb(std::path::PathBuf);

impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn fixture() -> (SessionHandle, NodeId, TempDb) {
    let file = TempDb(std::env::temp_dir().join(format!(
        "magma_contract_{}_{}.db",
        std::process::id(),
        FILE_SEQ.fetch_add(1, Ordering::Relaxed)
    )));
    let config = ConnectionConfig {
        source_id: 1,
        provider: db::provider::ProviderId::new("sqlite"),
        params: ConnectionParams::from_pairs([(
            "path",
            file.0.to_string_lossy().to_string(),
        )]),
    };
    let session = sql_registry()
        .get("sqlite")
        .expect("sqlite provider")
        .open(&config, &Credentials::new())
        .expect("open sqlite");
    execute(&session, 
            &QueryRequest::sql(
                "CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL, score NUMERIC); \
                 INSERT INTO users (name, score) VALUES ('ada', 1.5), ('grace', NULL), ('linus', 3); \
                 CREATE TABLE logs (message TEXT); \
                 CREATE VIEW adults AS SELECT * FROM users;",
                100,
            ),
        )
        .expect("seed schema");
    let users = find_table(&session, "Tables", "users");
    (session, users, file)
}

fn find_table(session: &SessionHandle, group: &str, name: &str) -> NodeId {
    let schema = schema_node(session);
    let groups = children(&session, Some(&schema.id)).expect("groups");
    let tables = groups
        .into_iter()
        .find(|g| g.label == group)
        .unwrap_or_else(|| panic!("no {group} group"));
    children(&session,
        Some(&tables.id))
        .expect("tables")
        .into_iter()
        .find(|t| t.label == name)
        .unwrap_or_else(|| panic!("no {name} table"))
        .id
}

fn schema_node(session: &SessionHandle) -> CatalogNode {
    let root = children(&session, None).expect("root children").remove(0);
    children(&session,
        Some(&root.id))
        .expect("schemas")
        .into_iter()
        .find(|s| s.label == "main")
        .expect("main schema")
}

fn cell(row: &[DataValue], i: usize) -> &DataValue {
    &row[i]
}

#[test]
fn tree_walks_root_to_tables_and_columns() {
    let (session, _users, _file) = fixture();

    let roots = children(&session, None).expect("root children");
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].kind, NodeKind::Database);
    assert_eq!(roots[0].label, "main");
    assert!(roots[0].capabilities.expandable);
    assert_eq!(roots[0].id.as_str(), "/main");

    let schemas = children(&session, Some(&roots[0].id)).expect("schemas");
    // SQLite always attaches `temp` alongside `main`; the main database
    // must still be reachable.
    assert!(
        schemas
            .iter()
            .any(|s| s.kind == NodeKind::Schema && s.label == "main")
    );

    let schema = schemas
        .iter()
        .find(|s| s.label == "main")
        .expect("main schema");
    let groups = children(&session, Some(&schema.id)).expect("groups");
    assert_eq!(groups.len(), 2);
    assert!(groups.iter().all(|g| g.kind == NodeKind::Group));
    let labels: Vec<&str> = groups.iter().map(|g| g.label.as_str()).collect();
    assert_eq!(labels, vec!["Tables", "Views"]);

    let tables = children(&session, Some(&groups[0].id)).expect("tables");
    assert_eq!(tables.len(), 2);
    assert!(tables.iter().all(|t| t.kind == NodeKind::Table));
    let users = tables
        .iter()
        .find(|t| t.label == "users")
        .expect("users table");
    assert_eq!(users.id.as_str(), "/main/main/tables/users");
    assert!(users.capabilities.readable);
    assert!(users.capabilities.editable);
    assert!(users.capabilities.inspectable);

    let columns = children(&session, Some(&users.id)).expect("columns");
    assert_eq!(columns.len(), 3);
    assert!(
        columns
            .iter()
            .all(|c| c.kind == NodeKind::Custom("column".into()))
    );
    let id_col = columns.iter().find(|c| c.label == "id").expect("id column");
    assert_eq!(id_col.metadata.get("primary-key"), Some("true"));
    assert!(!id_col.metadata.get("type").unwrap_or("").is_empty());
    // Minted leaf ids do not expand.
    assert!(children(&session, Some(&id_col.id)).expect("leaf").is_empty());
}

#[test]
fn view_nodes_are_readable_but_not_editable() {
    let (session, _users, _file) = fixture();
    let schema = schema_node(&session);
    let views = children(&session,
        Some(&schema.id))
        .expect("groups")
        .into_iter()
        .find(|g| g.label == "Views")
        .expect("views group");
    let view = children(&session,
        Some(&views.id))
        .expect("view list")
        .remove(0);
    assert_eq!(view.kind, NodeKind::View);
    assert!(view.capabilities.readable);
    assert!(!view.capabilities.editable);
    assert!(read(&session, &ReadRequest::new(view.id.clone(), 10)).is_ok());
}

#[test]
fn detail_reports_identity_and_field_types() {
    let (session, users, _file) = fixture();
    let d = resource_detail(&session, &users).expect("detail");
    assert_eq!(d.kind, NodeKind::Table);
    assert_eq!(d.identity, vec!["id".to_string()]);
    assert_eq!(d.fields.len(), 3);
    let id = d.field("id").expect("id field");
    assert!(id.identity);
    assert_eq!(id.data_type.category, TypeCategory::Integer);
    // SQLite quirk: `INTEGER PRIMARY KEY` is implicitly NOT NULL but
    // pragma reports notnull=0; the NOT NULL column is the honest check.
    let name = d.field("NAME").expect("case-insensitive lookup");
    assert_eq!(name.data_type.category, TypeCategory::Text);
    assert!(!name.data_type.nullable);
    let score = d.field("score").expect("score field");
    assert_eq!(score.data_type.category, TypeCategory::Decimal);
    assert!(score.data_type.nullable);
    assert!(!score.identity);

    // Detail on a non-record node is a clear refusal.
    assert!(resource_detail(&session, &NodeId::new("/main/main")).is_err());
    assert!(
        resource_detail(&session,
            &NodeId::new("/not/a/node"))
            .is_err()
    );
}

#[test]
fn read_pages_sorts_filters_and_projects() {
    let (session, users, _file) = fixture();

    let page1 = read(&session,
        &ReadRequest::new(users.clone(), 2))
        .expect("page 1");
    assert_eq!(page1.row_count(), 2);
    assert_eq!(page1.column_count(), 3);
    assert!(page1.truncated);
    assert_eq!(page1.window.start, 0);
    assert_eq!(
        page1.continuation.as_ref().map(|t| t.as_str()),
        Some("offset:2")
    );

    let page2 = read(&session,
        &ReadRequest::new(users.clone(), 2).with_cursor(page1.continuation.clone().unwrap()))
        .expect("page 2");
    assert_eq!(page2.row_count(), 1);
    assert_eq!(page2.window.start, 2);
    assert!(page2.continuation.is_none());

    let desc = read(&session,
        &ReadRequest::new(users.clone(), 10).with_sort([SortKey {
            field: "name".into(),
            ascending: false,
        }]))
        .expect("sorted read");
    assert_eq!(desc.rows[0].values[1], DataValue::text("linus"));

    let raw = read(&session,
        &ReadRequest::new(users.clone(), 10).with_filter(Filter::Raw("id > 1".into())))
        .expect("raw filter");
    assert_eq!(raw.row_count(), 2);

    let pred = read(&session,
        
            &ReadRequest::new(users.clone(), 10).with_filter(Filter::Predicates(vec![
                Predicate::new("name", PredicateOp::Eq, DataValue::text("grace")),
            ])),
        )
        .expect("predicate filter");
    assert_eq!(pred.row_count(), 1);
    assert_eq!(cell(&pred.rows[0].values, 2), &DataValue::Null);

    let projected = read(&session,
        &ReadRequest::new(users.clone(), 10).with_projection(["name"]))
        .expect("projection");
    assert_eq!(projected.column_count(), 1);
    assert_eq!(projected.fields[0].name, "name");
    assert_eq!(projected.rows[0].values.len(), 1);
    assert!(
        read(&session,
            &ReadRequest::new(users.clone(), 10).with_projection(["nope"]))
            .is_err()
    );

    // Reads of non-record resources refuse.
    assert!(
        read(&session,
            &ReadRequest::new(NodeId::new("/main/main"), 10))
            .is_err()
    );
}

#[test]
fn mutations_apply_atomically() {
    let (session, users, _file) = fixture();

    let mut batch = MutationBatch::new(users.clone());
    batch.push(MutationOp::Insert {
        values: vec![
            ("name".into(), DataValue::text("ken")),
            ("score".into(), DataValue::Int(9)),
        ],
    });
    let result = apply(&session, &batch).expect("insert");
    assert_eq!(result.applied, 1);
    assert_eq!(result.rows_affected, 1);
    let page = read(&session,
        &ReadRequest::new(users.clone(), 10))
        .expect("read");
    assert_eq!(page.row_count(), 4);

    let mut update = MutationBatch::new(users.clone());
    update.push(MutationOp::Update {
        identity: RecordIdentity::single("id", DataValue::Int(4)),
        field: "score".into(),
        value: DataValue::Float(9.5),
        compare: Some(DataValue::Int(9)),
    });
    assert_eq!(apply(&session, &update).expect("update").rows_affected, 1);
    let page = read(&session,
        &ReadRequest::new(users.clone(), 10))
        .expect("read");
    let ken = page
        .rows
        .iter()
        .find(|r| r.values[0] == DataValue::Int(4))
        .expect("ken");
    assert_eq!(ken.values[2], DataValue::Float(9.5));

    // Optimistic concurrency: a stale compare must fail loudly.
    let mut stale = MutationBatch::new(users.clone());
    stale.push(MutationOp::Update {
        identity: RecordIdentity::single("id", DataValue::Int(1)),
        field: "name".into(),
        value: DataValue::text("renamed"),
        compare: Some(DataValue::text("not-the-value")),
    });
    assert!(apply(&session, &stale).is_err());
    let page = read(&session,
        &ReadRequest::new(users.clone(), 10))
        .expect("read");
    assert_eq!(page.rows[0].values[1], DataValue::text("ada"));

    let mut delete = MutationBatch::new(users.clone());
    delete.push(MutationOp::Delete {
        identity: RecordIdentity::single("id", DataValue::Int(4)),
    });
    assert_eq!(apply(&session, &delete).expect("delete").rows_affected, 1);
    assert_eq!(
        read(&session,
            &ReadRequest::new(users.clone(), 10))
            .expect("read")
            .row_count(),
        3
    );
}

#[test]
fn keyless_rows_and_views_refuse_mutation() {
    let (session, _users, _file) = fixture();
    let logs = find_table(&session, "Tables", "logs");
    let adults = find_table(&session, "Views", "adults");

    let mut update = MutationBatch::new(logs.clone());
    update.push(MutationOp::Update {
        identity: RecordIdentity::default(),
        field: "message".into(),
        value: DataValue::text("x"),
        compare: None,
    });
    let err = apply(&session, &update).expect_err("no identity");
    assert!(err.contains("identity"));

    let mut insert = MutationBatch::new(adults.clone());
    insert.push(MutationOp::Insert {
        values: vec![("name".into(), DataValue::text("nope"))],
    });
    let err = apply(&session, &insert).expect_err("view");
    assert!(err.contains("read-only"));
}

#[test]
fn query_executor_reports_columns_and_kinds() {
    let (session, _users, _file) = fixture();

    let results = execute(&session,
        &QueryRequest::sql(
            "SELECT id, name FROM users ORDER BY id LIMIT 1",
            100,
        ))
        .expect("select");
    assert_eq!(results.len(), 1);
    let r = &results[0];
    assert!(r.is_query);
    assert_eq!(r.columns.len(), 2);
    assert_eq!(r.columns[0].name, "id");
    // SQLite does not report output column types (a driver fidelity gap
    // M7 closes); the model keeps whatever the engine provides.
    assert_eq!(r.rows[0][0], DataValue::Int(1));
    assert_eq!(r.rows[0][1], DataValue::text("ada"));

    let writes = execute(&session,
        &QueryRequest::sql("INSERT INTO logs VALUES ('boot')", 100))
        .expect("dml");
    assert!(!writes[0].is_query);
    assert_eq!(writes[0].rows_affected, 1);

    assert!(
        execute(&session,
            &QueryRequest::in_language("mongo", "{}", 10))
            .is_err()
    );

    // Binary payloads survive the value model.
    execute(&session,
        &QueryRequest::sql("INSERT INTO logs VALUES (X'00ff')", 10))
        .expect("blob insert");
    let logs = find_table(&session, "Tables", "logs");
    let page = read(&session, &ReadRequest::new(logs, 10)).expect("read");
    assert_eq!(page.rows[1].values[0].kind(), "blob");
}

#[test]
fn session_reports_label_and_languages() {
    let (session, _users, _file) = fixture();
    assert!(session.label().starts_with("SQLite"));
}

#[test]
fn session_declares_its_language() {
    let (session, _users, _file) = fixture();
    let languages = &session.capabilities().languages;
    assert_eq!(languages.len(), 1);
    let sql = &languages[0];
    assert_eq!(sql.id, "sql");
    assert_eq!(sql.label, "SQL");
    assert_eq!(sql.splitter, db::provider::StatementSplitter::SqlLexical);
    assert_eq!(sql.completion, db::provider::CompletionKind::SqlCatalog);
    assert_eq!(sql.line_comment, Some("--"));
    // The declared language id and the executor's accepted id agree.
    assert_eq!(sql.id, db::provider::SQL);
}
