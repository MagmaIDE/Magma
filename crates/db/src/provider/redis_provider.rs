//! Native Redis provider implementing `CatalogCapability`, `RecordReader`,
//! `RecordMutator`, and `QueryExecutor` directly over RESP2 (no SQL emulation).

use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::model::{
    CatalogNode, ContinuationToken, DataType, DataValue, FieldDescriptor, NodeCapabilities, NodeId,
    NodeKind, PageWindow, RecordIdentity, RecordRow, RecordSet, ResourceDescriptor, TypeCategory,
};

use super::capabilities::{CatalogCapability, QueryExecutor, RecordMutator, RecordReader};
use super::language::{CompletionKind, LanguageDescriptor, StatementSplitter};
use super::redis_wire::{RedisConn, RespValue, tokenize_command};
use super::registry::{
    ConnectionConfig, Credentials, FormField, FormKind, ProviderCategory, ProviderDescriptor,
    ProviderFactory, ProviderId,
};
use super::request::{
    Filter, MutationBatch, MutationOp, MutationResult, OutputColumn, QueryRequest, ReadRequest,
    StatementResult,
};
use super::session::{CapabilitySet, SessionHandle};

pub const REDIS_LANGUAGE: LanguageDescriptor = LanguageDescriptor {
    id: "redis",
    label: "Redis Commands",
    splitter: StatementSplitter::WholeBuffer,
    completion: CompletionKind::None,
    line_comment: Some("#"),
    block_comment: None,
};

pub struct RedisProviderFactory {
    descriptor: ProviderDescriptor,
}

impl RedisProviderFactory {
    pub fn new() -> Self {
        RedisProviderFactory {
            descriptor: ProviderDescriptor {
                id: ProviderId::new("redis"),
                label: "Redis".to_string(),
                version: 1,
                category: ProviderCategory::KeyValue,
                schema: vec![
                    FormField::new("host", "Host", FormKind::Text)
                        .required()
                        .with_default("127.0.0.1"),
                    FormField::new("port", "Port", FormKind::Port)
                        .required()
                        .with_default("6379"),
                    FormField::new("database", "DB Index", FormKind::Text).with_default("0"),
                    FormField::new("user", "Username", FormKind::Text),
                    FormField::new("password", "Password", FormKind::Secret),
                    FormField::new("url", "URL", FormKind::Text)
                        .with_placeholder("redis://localhost:6379/0"),
                ],
                languages: vec![REDIS_LANGUAGE],
            },
        }
    }
}

impl Default for RedisProviderFactory {
    fn default() -> Self {
        Self::new()
    }
}

impl ProviderFactory for RedisProviderFactory {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }

    fn open(
        &self,
        config: &ConnectionConfig,
        credentials: &Credentials,
    ) -> Result<SessionHandle, String> {
        let (host, port, db_idx, url_pw) = parse_redis_endpoint(config);
        let user = config.params.get("user");
        let password = credentials.get("password").or(url_pw.as_deref());

        let mut conn = crate::block_on(RedisConn::connect(
            &host,
            port,
            user,
            password,
            Some(db_idx),
        ))?;
        let ping = crate::block_on(conn.cmd(&["PING"]))?;
        if let RespValue::Error(e) = ping {
            return Err(format!("Redis PING failed: {e}"));
        }

        let shared = Arc::new(Mutex::new(conn));
        let engine = Arc::new(RedisSession {
            conn: shared,
            db_idx,
        });
        let caps = CapabilitySet {
            catalog: Some(engine.clone()),
            reader: Some(engine.clone()),
            mutator: Some(engine.clone()),
            executor: Some(engine),
            completion: None,
            languages: vec![REDIS_LANGUAGE],
        };
        let label = format!("Redis ({host}:{port}/{db_idx})");
        Ok(SessionHandle::new(label, Box::new(|| {}), caps))
    }
}

fn parse_redis_endpoint(config: &ConnectionConfig) -> (String, u16, u32, Option<String>) {
    if let Some(url) = config.params.get("url").filter(|s| !s.trim().is_empty()) {
        let rest = url
            .trim()
            .strip_prefix("redis://")
            .or_else(|| url.trim().strip_prefix("rediss://"))
            .unwrap_or(url.trim());
        let (auth, host_part) = match rest.rsplit_once('@') {
            Some((a, h)) => (Some(a), h),
            None => (None, rest),
        };
        let pw = auth.and_then(|a| a.split_once(':').map(|(_, p)| p.to_string()));
        let (hp, db_str) = host_part.split_once('/').unwrap_or((host_part, "0"));
        let (h, p) = hp.rsplit_once(':').unwrap_or((hp, "6379"));
        return (
            h.to_string(),
            p.parse().unwrap_or(6379),
            db_str.parse().unwrap_or(0),
            pw,
        );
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
        .unwrap_or(6379);
    let db = config
        .params
        .get("database")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    (host, port, db, None)
}

struct RedisSession {
    conn: Arc<Mutex<RedisConn>>,
    db_idx: u32,
}

impl RedisSession {
    fn cmd(&self, args: &[&str]) -> Result<RespValue, String> {
        let mut guard = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        crate::block_on(guard.cmd(args))
    }

    fn read_key_value(&self, key: &str, key_type: &str) -> Result<DataValue, String> {
        let resp = match key_type {
            "string" => self.cmd(&["GET", key])?,
            "hash" => return Ok(self.cmd(&["HGETALL", key])?.into_hash_object()),
            "list" => self.cmd(&["LRANGE", key, "0", "99"])?,
            "set" => self.cmd(&["SMEMBERS", key])?,
            "zset" => self.cmd(&["ZRANGE", key, "0", "99", "WITHSCORES"])?,
            _ => RespValue::SimpleString(format!("<{key_type}>")),
        };
        Ok(resp.into_data_value())
    }
}

impl CatalogCapability for RedisSession {
    fn children(&self, parent: Option<&NodeId>) -> Result<Vec<CatalogNode>, String> {
        if parent.is_none() {
            let label = format!("db{}", self.db_idx);
            return Ok(vec![CatalogNode::new(
                NodeId::new(label.clone()),
                NodeKind::Keyspace,
                label,
                NodeCapabilities::NONE.readable().editable(),
            )]);
        }
        Ok(Vec::new())
    }

    fn resource_detail(&self, node: &NodeId) -> Result<ResourceDescriptor, String> {
        let mut desc = ResourceDescriptor::new(node.clone(), NodeKind::Keyspace);
        desc.fields = vec![
            FieldDescriptor::new("key", DataType::new(TypeCategory::Text, "key")).identity(),
            FieldDescriptor::new("value", DataType::new(TypeCategory::Custom, "redis-value")),
            FieldDescriptor::new("type", DataType::new(TypeCategory::Text, "type")),
            FieldDescriptor::new("ttl", DataType::new(TypeCategory::Integer, "seconds")),
        ]
        .into();
        desc.identity = vec!["key".to_string()];
        Ok(desc)
    }
}

impl RecordReader for RedisSession {
    fn read(&self, request: &ReadRequest) -> Result<RecordSet, String> {
        let cursor = request.cursor.as_ref().map(|c| c.as_str()).unwrap_or("0");
        let pattern = match &request.filter {
            Filter::Raw(p) if !p.trim().is_empty() => p.trim(),
            _ => "*",
        };
        let count_str = request.limit.max(1).to_string();
        let resp = self.cmd(&["SCAN", cursor, "MATCH", pattern, "COUNT", &count_str])?;
        let RespValue::Array(mut parts) = resp else {
            return Err("unexpected Redis SCAN reply".to_string());
        };
        if parts.len() < 2 {
            return Err("incomplete Redis SCAN reply".to_string());
        }
        let next_cursor = parts[0].as_str().unwrap_or("0").to_string();
        let RespValue::Array(raw_keys) = parts.remove(1) else {
            return Err("unexpected Redis SCAN key list".to_string());
        };

        let mut rows = Vec::with_capacity(raw_keys.len());
        for raw_key in raw_keys {
            let Some(key) = raw_key.as_str().map(String::from) else {
                continue;
            };
            let key_type = self
                .cmd(&["TYPE", &key])?
                .as_str()
                .unwrap_or("none")
                .to_string();
            let ttl = match self.cmd(&["TTL", &key])? {
                RespValue::Integer(n) => DataValue::Int(n),
                _ => DataValue::Null,
            };
            let val = self.read_key_value(&key, &key_type)?;
            rows.push(RecordRow::with_identity(
                RecordIdentity::single("key", DataValue::text(&key)),
                vec![
                    DataValue::from_string(key),
                    val,
                    DataValue::from_string(key_type),
                    ttl,
                ],
            ));
        }

        let has_more = next_cursor != "0";
        let fields: Arc<[FieldDescriptor]> = vec![
            FieldDescriptor::new("key", DataType::new(TypeCategory::Text, "key")).identity(),
            FieldDescriptor::new("value", DataType::new(TypeCategory::Custom, "redis-value")),
            FieldDescriptor::new("type", DataType::new(TypeCategory::Text, "type")),
            FieldDescriptor::new("ttl", DataType::new(TypeCategory::Integer, "seconds")),
        ]
        .into();
        Ok(RecordSet {
            fields,
            rows,
            window: PageWindow::default(),
            truncated: has_more,
            continuation: has_more.then(|| ContinuationToken::new(next_cursor)),
        })
    }
}

impl RecordMutator for RedisSession {
    fn apply(&self, batch: &MutationBatch) -> Result<MutationResult, String> {
        let mut applied = 0;
        for op in &batch.ops {
            match op {
                MutationOp::Insert { values } => {
                    let key = values
                        .iter()
                        .find(|(k, _)| k == "key")
                        .map(|(_, v)| v.full_text())
                        .ok_or_else(|| "Redis insert requires 'key'".to_string())?;
                    let val = values
                        .iter()
                        .find(|(k, _)| k == "value")
                        .map(|(_, v)| v.full_text())
                        .unwrap_or_default();
                    if let RespValue::Error(e) = self.cmd(&["SET", &key, &val])? {
                        return Err(e);
                    }
                    applied += 1;
                }
                MutationOp::Update {
                    identity, value, ..
                } => {
                    let key = identity
                        .get("key")
                        .map(DataValue::full_text)
                        .ok_or_else(|| "Redis update requires key identity".to_string())?;
                    let val = value.full_text();
                    if let RespValue::Error(e) = self.cmd(&["SET", &key, &val])? {
                        return Err(e);
                    }
                    applied += 1;
                }
                MutationOp::Delete { identity } => {
                    let key = identity
                        .get("key")
                        .map(DataValue::full_text)
                        .ok_or_else(|| "Redis delete requires key identity".to_string())?;
                    if let RespValue::Error(e) = self.cmd(&["DEL", &key])? {
                        return Err(e);
                    }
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

impl QueryExecutor for RedisSession {
    fn execute(&self, request: &QueryRequest) -> Result<Vec<StatementResult>, String> {
        if request.language.as_ref() != "redis" {
            return Err(format!(
                "Redis provider expects 'redis' language, got '{}'",
                request.language
            ));
        }
        let started = Instant::now();
        let tokens = tokenize_command(&request.text);
        if tokens.is_empty() {
            return Ok(Vec::new());
        }
        let refs: Vec<&str> = tokens.iter().map(String::as_str).collect();
        let reply = self.cmd(&refs)?;
        if let RespValue::Error(e) = reply {
            return Err(e);
        }
        Ok(vec![StatementResult {
            statement: request.text.clone(),
            columns: vec![OutputColumn {
                name: "reply".to_string(),
                data_type: DataType::new(TypeCategory::Custom, "resp"),
            }],
            rows: vec![vec![reply.into_data_value()]],
            truncated: false,
            rows_affected: 0,
            is_query: true,
            elapsed_ms: started.elapsed().as_millis() as u64,
        }])
    }
}
