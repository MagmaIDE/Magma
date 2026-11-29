//! SQLite contract tests: the capability surface over a real offline
//! engine.  These are the reusable provider-conformance checks the other
//! SQL providers join once environment-gated harnesses land.

use std::sync::atomic::{AtomicU32, Ordering};

use db::model::{DataValue, NodeId, NodeKind, RecordIdentity, TypeCategory};
use db::provider::{
    CatalogCapability, Filter, MutationBatch, MutationOp, Predicate, PredicateOp, QueryExecutor,
    QueryRequest, ReadRequest, RecordMutator, RecordReader, SortKey, SqlSession, sql_session,
};
use db::{DataSource, DriverKind, connect};

static FILE_SEQ: AtomicU32 = AtomicU32::new(0);

struct TempDb(std::path::PathBuf);

impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn fixture() -> (SqlSession, NodeId, TempDb) {
    let file = TempDb(std::env::temp_dir().join(format!(
        "magma_contract_{}_{}.db",
        std::process::id(),
        FILE_SEQ.fetch_add(1, Ordering::Relaxed)
    )));
    let source = DataSource {
        id: 1,
        name: "contract".into(),
        kind: DriverKind::Sqlite,
        host: file.0.to_string_lossy().to_string(),
        port: 0,
        database: String::new(),
        user: String::new(),
        ssl_mode: Default::default(),
        trust_cert: false,
        save_password: false,
        url: None,
    };
    let conn = connect(&source, None).expect("connect sqlite");
    let mut session = sql_session(conn);
    session
        .execute(
            &QueryRequest::sql(
                "CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL, score NUMERIC); \
                 INSERT INTO users (name, score) VALUES ('ada', 1.5), ('grace', NULL), ('linus', 3); \
                 CREATE TABLE logs (message TEXT); \
                 CREATE VIEW adults AS SELECT * FROM users;",
                100,
            ),
        )
        .expect("seed schema");
    let users = find_table(&mut session, "Tables", "users");
    (session, users, file)
}

fn find_table(session: &mut SqlSession, group: &str, name: &str) -> NodeId {
    let schema = schema_node(session);
    let groups = session.children(Some(&schema.id)).expect("groups");
    let tables = groups
        .into_iter()
        .find(|g| g.label == group)
        .unwrap_or_else(|| panic!("no {group} group"));
    session
        .children(Some(&tables.id))
        .expect("tables")
        .into_iter()
        .find(|t| t.label == name)
        .unwrap_or_else(|| panic!("no {name} table"))
        .id
}

fn schema_node(session: &mut SqlSession) -> db::model::CatalogNode {
    let root = session.children(None).expect("root children").remove(0);
    session
        .children(Some(&root.id))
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
    let (mut session, _users, _file) = fixture();

    let roots = session.children(None).expect("root children");
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].kind, NodeKind::Database);
    assert_eq!(roots[0].label, "main");
    assert!(roots[0].capabilities.expandable);
    assert_eq!(roots[0].id.as_str(), "/main");

    let schemas = session.children(Some(&roots[0].id)).expect("schemas");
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
    let groups = session.children(Some(&schema.id)).expect("groups");
    assert_eq!(groups.len(), 2);
    assert!(groups.iter().all(|g| g.kind == NodeKind::Group));
    let labels: Vec<&str> = groups.iter().map(|g| g.label.as_str()).collect();
    assert_eq!(labels, vec!["Tables", "Views"]);

    let tables = session.children(Some(&groups[0].id)).expect("tables");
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

    let columns = session.children(Some(&users.id)).expect("columns");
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
    assert!(session.children(Some(&id_col.id)).expect("leaf").is_empty());
}

#[test]
fn view_nodes_are_readable_but_not_editable() {
    let (mut session, _users, _file) = fixture();
    let schema = schema_node(&mut session);
    let views = session
        .children(Some(&schema.id))
        .expect("groups")
        .into_iter()
        .find(|g| g.label == "Views")
        .expect("views group");
    let view = session
        .children(Some(&views.id))
        .expect("view list")
        .remove(0);
    assert_eq!(view.kind, NodeKind::View);
    assert!(view.capabilities.readable);
    assert!(!view.capabilities.editable);
    assert!(session.read(&ReadRequest::new(view.id.clone(), 10)).is_ok());
}

#[test]
fn detail_reports_identity_and_field_types() {
    let (mut session, users, _file) = fixture();
    let d = session.resource_detail(&users).expect("detail");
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
    assert!(session.resource_detail(&NodeId::new("/main/main")).is_err());
    assert!(
        session
            .resource_detail(&NodeId::new("/not/a/node"))
            .is_err()
    );
}

#[test]
fn read_pages_sorts_filters_and_projects() {
    let (mut session, users, _file) = fixture();

    let page1 = session
        .read(&ReadRequest::new(users.clone(), 2))
        .expect("page 1");
    assert_eq!(page1.row_count(), 2);
    assert_eq!(page1.column_count(), 3);
    assert!(page1.truncated);
    assert_eq!(page1.window.start, 0);
    assert_eq!(
        page1.continuation.as_ref().map(|t| t.as_str()),
        Some("offset:2")
    );

    let page2 = session
        .read(&ReadRequest::new(users.clone(), 2).with_cursor(page1.continuation.clone().unwrap()))
        .expect("page 2");
    assert_eq!(page2.row_count(), 1);
    assert_eq!(page2.window.start, 2);
    assert!(page2.continuation.is_none());

    let desc = session
        .read(&ReadRequest::new(users.clone(), 10).with_sort([SortKey {
            field: "name".into(),
            ascending: false,
        }]))
        .expect("sorted read");
    assert_eq!(desc.rows[0].values[1], DataValue::text("linus"));

    let raw = session
        .read(&ReadRequest::new(users.clone(), 10).with_filter(Filter::Raw("id > 1".into())))
        .expect("raw filter");
    assert_eq!(raw.row_count(), 2);

    let pred = session
        .read(
            &ReadRequest::new(users.clone(), 10).with_filter(Filter::Predicates(vec![
                Predicate::new("name", PredicateOp::Eq, DataValue::text("grace")),
            ])),
        )
        .expect("predicate filter");
    assert_eq!(pred.row_count(), 1);
    assert_eq!(cell(&pred.rows[0].values, 2), &DataValue::Null);

    let projected = session
        .read(&ReadRequest::new(users.clone(), 10).with_projection(["name"]))
        .expect("projection");
    assert_eq!(projected.column_count(), 1);
    assert_eq!(projected.fields[0].name, "name");
    assert_eq!(projected.rows[0].values.len(), 1);
    assert!(
        session
            .read(&ReadRequest::new(users.clone(), 10).with_projection(["nope"]))
            .is_err()
    );

    // Reads of non-record resources refuse.
    assert!(
        session
            .read(&ReadRequest::new(NodeId::new("/main/main"), 10))
            .is_err()
    );
}

#[test]
fn mutations_apply_atomically() {
    let (mut session, users, _file) = fixture();

    let mut batch = MutationBatch::new(users.clone());
    batch.push(MutationOp::Insert {
        values: vec![
            ("name".into(), DataValue::text("ken")),
            ("score".into(), DataValue::Int(9)),
        ],
    });
    let result = session.apply(&batch).expect("insert");
    assert_eq!(result.applied, 1);
    assert_eq!(result.rows_affected, 1);
    let page = session
        .read(&ReadRequest::new(users.clone(), 10))
        .expect("read");
    assert_eq!(page.row_count(), 4);

    let mut update = MutationBatch::new(users.clone());
    update.push(MutationOp::Update {
        identity: RecordIdentity::single("id", DataValue::Int(4)),
        field: "score".into(),
        value: DataValue::Float(9.5),
        compare: Some(DataValue::Int(9)),
    });
    assert_eq!(session.apply(&update).expect("update").rows_affected, 1);
    let page = session
        .read(&ReadRequest::new(users.clone(), 10))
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
    assert!(session.apply(&stale).is_err());
    let page = session
        .read(&ReadRequest::new(users.clone(), 10))
        .expect("read");
    assert_eq!(page.rows[0].values[1], DataValue::text("ada"));

    let mut delete = MutationBatch::new(users.clone());
    delete.push(MutationOp::Delete {
        identity: RecordIdentity::single("id", DataValue::Int(4)),
    });
    assert_eq!(session.apply(&delete).expect("delete").rows_affected, 1);
    assert_eq!(
        session
            .read(&ReadRequest::new(users.clone(), 10))
            .expect("read")
            .row_count(),
        3
    );
}

#[test]
fn keyless_rows_and_views_refuse_mutation() {
    let (mut session, _users, _file) = fixture();
    let logs = find_table(&mut session, "Tables", "logs");
    let adults = find_table(&mut session, "Views", "adults");

    let mut update = MutationBatch::new(logs.clone());
    update.push(MutationOp::Update {
        identity: RecordIdentity::default(),
        field: "message".into(),
        value: DataValue::text("x"),
        compare: None,
    });
    let err = session.apply(&update).expect_err("no identity");
    assert!(err.contains("identity"));

    let mut insert = MutationBatch::new(adults.clone());
    insert.push(MutationOp::Insert {
        values: vec![("name".into(), DataValue::text("nope"))],
    });
    let err = session.apply(&insert).expect_err("view");
    assert!(err.contains("read-only"));
}

#[test]
fn query_executor_reports_columns_and_kinds() {
    let (mut session, _users, _file) = fixture();

    let results = session
        .execute(&QueryRequest::sql(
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

    let writes = session
        .execute(&QueryRequest::sql("INSERT INTO logs VALUES ('boot')", 100))
        .expect("dml");
    assert!(!writes[0].is_query);
    assert_eq!(writes[0].rows_affected, 1);

    assert!(
        session
            .execute(&QueryRequest::in_language("mongo", "{}", 10))
            .is_err()
    );

    // Binary payloads survive the value model.
    session
        .execute(&QueryRequest::sql("INSERT INTO logs VALUES (X'00ff')", 10))
        .expect("blob insert");
    let logs = find_table(&mut session, "Tables", "logs");
    let page = session.read(&ReadRequest::new(logs, 10)).expect("read");
    assert_eq!(page.rows[1].values[0].kind(), "blob");
}

#[test]
fn session_reports_dialect_and_label() {
    let (session, _users, _file) = fixture();
    assert_eq!(session.dialect(), db::Dialect::Sqlite);
    assert!(session.server_label().starts_with("SQLite"));
}

#[test]
fn session_declares_its_language() {
    let (session, _users, _file) = fixture();
    let languages = session.languages();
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
