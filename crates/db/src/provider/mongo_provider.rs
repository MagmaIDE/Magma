//! Native MongoDB provider implementing `CatalogCapability`, `RecordReader`,
//! `RecordMutator`, and `QueryExecutor` over BSON/`OP_MSG` (no SQL emulation).

use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::model::{
    CatalogNode, ContinuationToken, DataType, DataValue, FieldDescriptor, NodeCapabilities, NodeId,
    NodeKind, Obj, PageWindow, RecordIdentity, RecordRow, RecordSet, ResourceDescriptor,
    TypeCategory,
};

use super::bson_wire::MongoConn;
use super::capabilities::{CatalogCapability, QueryExecutor, RecordMutator, RecordReader};
use super::language::{CompletionKind, LanguageDescriptor, StatementSplitter};
use super::registry::{
    ConnectionConfig, Credentials, FormField, FormKind, ProviderCategory, ProviderDescriptor,
    ProviderFactory, ProviderId,
};
use super::request::{
    Filter, MutationBatch, MutationOp, MutationResult, OutputColumn, QueryRequest, ReadRequest,
    StatementResult,
};
use super::session::{CapabilitySet, SessionHandle};

pub const MONGO_LANGUAGE: LanguageDescriptor = LanguageDescriptor {
    id: "mongodb",
    label: "MongoDB Command JSON",
    splitter: StatementSplitter::WholeBuffer,
    completion: CompletionKind::None,
    line_comment: Some("//"),
    block_comment: Some(("/*", "*/")),
};

pub struct MongoProviderFactory {
    descriptor: ProviderDescriptor,
}

impl MongoProviderFactory {
    pub fn new() -> Self {
        MongoProviderFactory {
            descriptor: ProviderDescriptor {
                id: ProviderId::new("mongodb"),
                label: "MongoDB".to_string(),
                version: 1,
                category: ProviderCategory::Document,
                schema: vec![
                    FormField::new("host", "Host", FormKind::Text)
                        .required()
                        .with_default("127.0.0.1"),
                    FormField::new("port", "Port", FormKind::Port)
                        .required()
                        .with_default("27017"),
                    FormField::new("database", "Database", FormKind::Text).with_default("admin"),
                    FormField::new("user", "Username", FormKind::Text),
                    FormField::new("password", "Password", FormKind::Secret),
                    FormField::new("url", "URL", FormKind::Text)
                        .with_placeholder("mongodb://localhost:27017/mydb"),
                ],
                languages: vec![MONGO_LANGUAGE],
            },
        }
    }
}

impl Default for MongoProviderFactory {
    fn default() -> Self {
        Self::new()
    }
}

impl ProviderFactory for MongoProviderFactory {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }

    fn open(
        &self,
        config: &ConnectionConfig,
        _credentials: &Credentials,
    ) -> Result<SessionHandle, String> {
        let (host, port, default_db) = parse_mongo_endpoint(config);
        let mut conn = crate::block_on(MongoConn::connect(&host, port))?;
        let hello =
            crate::block_on(conn.command("admin", vec![("ping".into(), DataValue::Int(1))]))?;
        if hello.get("ok").is_none() {
            return Err("MongoDB ping did not acknowledge".to_string());
        }

        let engine = Arc::new(MongoSession {
            conn: Arc::new(Mutex::new(conn)),
            default_db: default_db.clone(),
        });
        let caps = CapabilitySet {
            catalog: Some(engine.clone()),
            reader: Some(engine.clone()),
            mutator: Some(engine.clone()),
            executor: Some(engine),
            completion: None,
            languages: vec![MONGO_LANGUAGE],
        };
        let label = format!("MongoDB ({host}:{port}/{default_db})");
        Ok(SessionHandle::new(label, Box::new(|| {}), caps))
    }
}

fn parse_mongo_endpoint(config: &ConnectionConfig) -> (String, u16, String) {
    if let Some(url) = config.params.get("url").filter(|s| !s.trim().is_empty()) {
        let rest = url.trim().strip_prefix("mongodb://").unwrap_or(url.trim());
        let host_part = rest.rsplit_once('@').map(|(_, h)| h).unwrap_or(rest);
        let (hp, db_and_q) = host_part.split_once('/').unwrap_or((host_part, "admin"));
        let db = db_and_q
            .split('?')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("admin");
        let (h, p) = hp.rsplit_once(':').unwrap_or((hp, "27017"));
        return (h.to_string(), p.parse().unwrap_or(27017), db.to_string());
    }
    let host = config
        .params
        .get("host")
        .filter(|s| !s.is_empty())
        .unwrap_or("127.0.0.1")
        .to_string();
    let port = config
        .params
        .get("port")
        .and_then(|s| s.parse().ok())
        .unwrap_or(27017);
    let db = config
        .params
        .get("database")
        .filter(|s| !s.is_empty())
        .unwrap_or("admin")
        .to_string();
    (host, port, db)
}

struct MongoSession {
    conn: Arc<Mutex<MongoConn>>,
    default_db: String,
}

impl MongoSession {
    fn command(&self, db: &str, cmd: Vec<(String, DataValue)>) -> Result<Obj, String> {
        let mut guard = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        crate::block_on(guard.command(db, cmd))
    }
}

fn split_collection_node(node: &NodeId) -> Option<(&str, &str)> {
    node.as_str().split_once('/')
}

impl CatalogCapability for MongoSession {
    fn children(&self, parent: Option<&NodeId>) -> Result<Vec<CatalogNode>, String> {
        match parent {
            None => {
                let reply = self.command(
                    "admin",
                    vec![
                        ("listDatabases".into(), DataValue::Int(1)),
                        ("nameOnly".into(), DataValue::Bool(true)),
                    ],
                )?;
                let mut out = Vec::new();
                if let Some(DataValue::Array(dbs)) = reply.get("databases") {
                    for db in dbs.iter() {
                        if let DataValue::Object(o) = db
                            && let Some(DataValue::Text(name)) = o.get("name")
                        {
                            out.push(CatalogNode::new(
                                NodeId::new(name.as_ref()),
                                NodeKind::Database,
                                name.as_ref(),
                                NodeCapabilities::NONE.expandable(),
                            ));
                        }
                    }
                }
                Ok(out)
            }
            Some(db_node) if !db_node.as_str().contains('/') => {
                let db = db_node.as_str();
                let reply = self.command(
                    db,
                    vec![
                        ("listCollections".into(), DataValue::Int(1)),
                        ("nameOnly".into(), DataValue::Bool(true)),
                    ],
                )?;
                let mut out = Vec::new();
                if let Some(DataValue::Object(cursor)) = reply.get("cursor")
                    && let Some(DataValue::Array(batch)) = cursor.get("firstBatch")
                {
                    for item in batch.iter() {
                        if let DataValue::Object(o) = item
                            && let Some(DataValue::Text(name)) = o.get("name")
                        {
                            let id = format!("{db}/{name}");
                            out.push(CatalogNode::new(
                                NodeId::new(id),
                                NodeKind::Collection,
                                name.as_ref(),
                                NodeCapabilities::NONE.readable().editable(),
                            ));
                        }
                    }
                }
                Ok(out)
            }
            Some(_) => Ok(Vec::new()),
        }
    }

    fn resource_detail(&self, node: &NodeId) -> Result<ResourceDescriptor, String> {
        let mut desc = ResourceDescriptor::new(node.clone(), NodeKind::Collection);
        desc.fields = vec![
            FieldDescriptor::new("_id", DataType::new(TypeCategory::Custom, "ObjectId")).identity(),
            FieldDescriptor::new("document", DataType::new(TypeCategory::Struct, "bson")),
        ]
        .into();
        desc.identity = vec!["_id".to_string()];
        Ok(desc)
    }
}

impl RecordReader for MongoSession {
    fn read(&self, request: &ReadRequest) -> Result<RecordSet, String> {
        let (db, coll) = split_collection_node(&request.resource)
            .ok_or_else(|| format!("expected db/collection node id, got {}", request.resource))?;

        let reply = if let Some(cursor_tok) = &request.cursor {
            let cursor_id: i64 = cursor_tok
                .as_str()
                .parse()
                .map_err(|_| "invalid MongoDB cursor token".to_string())?;
            self.command(
                db,
                vec![
                    ("getMore".into(), DataValue::Int(cursor_id)),
                    ("collection".into(), DataValue::text(coll)),
                    ("batchSize".into(), DataValue::Int(request.limit as i64)),
                ],
            )?
        } else {
            let filter_obj = match &request.filter {
                Filter::Raw(raw) if !raw.trim().is_empty() => {
                    let parsed: serde_json::Value = serde_json::from_str(raw)
                        .map_err(|e| format!("invalid MongoDB filter JSON: {e}"))?;
                    DataValue::from_json(&parsed)
                }
                _ => DataValue::object(Obj::new()),
            };
            self.command(
                db,
                vec![
                    ("find".into(), DataValue::text(coll)),
                    ("filter".into(), filter_obj),
                    ("batchSize".into(), DataValue::Int(request.limit as i64)),
                    ("limit".into(), DataValue::Int(request.limit as i64)),
                ],
            )?
        };

        let Some(DataValue::Object(cursor)) = reply.get("cursor") else {
            return Ok(RecordSet::default());
        };
        let docs = match cursor.get("firstBatch").or_else(|| cursor.get("nextBatch")) {
            Some(DataValue::Array(items)) => items.as_ref(),
            _ => &[],
        };
        let cursor_id = match cursor.get("id") {
            Some(DataValue::Int(id)) => *id,
            _ => 0,
        };
        Ok(docs_to_record_set(docs, cursor_id))
    }
}

fn docs_to_record_set(docs: &[DataValue], cursor_id: i64) -> RecordSet {
    let mut keys: Vec<String> = vec!["_id".to_string()];
    for doc in docs {
        if let DataValue::Object(o) = doc {
            for (k, _) in o.iter() {
                if !keys.iter().any(|x| x == k) {
                    keys.push(k.to_string());
                }
            }
        }
    }
    let fields: Arc<[FieldDescriptor]> = keys
        .iter()
        .map(|k| {
            let fd = FieldDescriptor::new(k.clone(), DataType::new(TypeCategory::Struct, "bson"));
            if k == "_id" { fd.identity() } else { fd }
        })
        .collect::<Vec<_>>()
        .into();
    let rows = docs
        .iter()
        .map(|doc| {
            if let DataValue::Object(o) = doc {
                let identity = o
                    .get("_id")
                    .map(|id| RecordIdentity::single("_id", id.clone()));
                let values = keys
                    .iter()
                    .map(|k| o.get(k).cloned().unwrap_or(DataValue::Null))
                    .collect();
                RecordRow { identity, values }
            } else {
                RecordRow::new(vec![doc.clone()])
            }
        })
        .collect();
    let has_more = cursor_id != 0;
    RecordSet {
        fields,
        rows,
        window: PageWindow::default(),
        truncated: has_more,
        continuation: has_more.then(|| ContinuationToken::new(cursor_id.to_string())),
    }
}

impl RecordMutator for MongoSession {
    fn apply(&self, batch: &MutationBatch) -> Result<MutationResult, String> {
        let (db, coll) = split_collection_node(&batch.resource)
            .ok_or_else(|| format!("expected db/collection node id, got {}", batch.resource))?;
        let mut applied = 0;
        for op in &batch.ops {
            match op {
                MutationOp::Insert { values } => {
                    let doc = DataValue::object(Obj::from_pairs(values.clone()));
                    self.command(
                        db,
                        vec![
                            ("insert".into(), DataValue::text(coll)),
                            ("documents".into(), DataValue::array([doc])),
                        ],
                    )?;
                    applied += 1;
                }
                MutationOp::Update {
                    identity,
                    field,
                    value,
                    ..
                } => {
                    let id = identity
                        .get("_id")
                        .cloned()
                        .ok_or_else(|| "MongoDB update requires _id identity".to_string())?;
                    let spec = DataValue::object(Obj::from_pairs([
                        (
                            "q".into(),
                            DataValue::object(Obj::from_pairs([("_id".into(), id)])),
                        ),
                        (
                            "u".into(),
                            DataValue::object(Obj::from_pairs([(
                                "$set".into(),
                                DataValue::object(Obj::from_pairs([(
                                    field.clone(),
                                    value.clone(),
                                )])),
                            )])),
                        ),
                    ]));
                    self.command(
                        db,
                        vec![
                            ("update".into(), DataValue::text(coll)),
                            ("updates".into(), DataValue::array([spec])),
                        ],
                    )?;
                    applied += 1;
                }
                MutationOp::Delete { identity } => {
                    let id = identity
                        .get("_id")
                        .cloned()
                        .ok_or_else(|| "MongoDB delete requires _id identity".to_string())?;
                    let spec = DataValue::object(Obj::from_pairs([
                        (
                            "q".into(),
                            DataValue::object(Obj::from_pairs([("_id".into(), id)])),
                        ),
                        ("limit".into(), DataValue::Int(1)),
                    ]));
                    self.command(
                        db,
                        vec![
                            ("delete".into(), DataValue::text(coll)),
                            ("deletes".into(), DataValue::array([spec])),
                        ],
                    )?;
                    applied += 1;
                }
            }
        }
        Ok(MutationResult {
            applied,
            rows_affected: applied as i64,
        })
    }
}

impl QueryExecutor for MongoSession {
    fn execute(&self, request: &QueryRequest) -> Result<Vec<StatementResult>, String> {
        if request.language.as_ref() != "mongodb" {
            return Err(format!(
                "MongoDB provider expects 'mongodb' language, got '{}'",
                request.language
            ));
        }
        let started = Instant::now();
        let json: serde_json::Value = serde_json::from_str(&request.text)
            .map_err(|e| format!("MongoDB command must be a JSON object: {e}"))?;
        let Some(map) = json.as_object() else {
            return Err("MongoDB command must be a JSON object".to_string());
        };
        let pairs: Vec<(String, DataValue)> = map
            .iter()
            .map(|(k, v)| (k.clone(), DataValue::from_json(v)))
            .collect();
        let reply = self.command(&self.default_db, pairs)?;
        Ok(vec![StatementResult {
            statement: request.text.clone(),
            columns: vec![OutputColumn {
                name: "reply".to_string(),
                data_type: DataType::new(TypeCategory::Struct, "bson"),
            }],
            rows: vec![vec![DataValue::object(reply)]],
            truncated: false,
            rows_affected: 0,
            is_query: true,
            elapsed_ms: started.elapsed().as_millis() as u64,
        }])
    }
}
