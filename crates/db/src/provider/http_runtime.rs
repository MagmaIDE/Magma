//! Rust-owned HTTP/JSON provider runtime.
//!
//! Executes validated [`HttpProviderDef`] mappings over `ureq`.  Secrets are
//! attached only to outgoing HTTP headers inside Rust and never formatted into
//! errors, logs, or Janet values.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::model::{
    CatalogNode, DataType, DataValue, FieldDescriptor, NodeCapabilities, NodeId, NodeKind,
    PageWindow, RecordIdentity, RecordRow, RecordSet, ResourceDescriptor, TypeCategory,
};

use super::capabilities::{CatalogCapability, QueryExecutor, RecordReader};
use super::http_def::{
    HttpAuthDef, HttpCapabilityName, HttpCatalogDef, HttpMethod, HttpProviderDef, HttpQueryDef,
    HttpReadDef,
};
use super::registry::{ConnectionConfig, Credentials, ProviderDescriptor, ProviderFactory};
use super::request::{Filter, OutputColumn, QueryRequest, ReadRequest, StatementResult};
use super::session::{CapabilitySet, SessionHandle};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

pub struct HttpProviderFactory {
    def: Arc<HttpProviderDef>,
    descriptor: ProviderDescriptor,
    transport: Arc<dyn HttpTransport>,
}

impl HttpProviderFactory {
    pub fn new(def: HttpProviderDef) -> Result<Self, String> {
        Self::with_transport(def, Arc::new(UreqTransport))
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        Self::new(HttpProviderDef::from_json(json)?)
    }

    fn with_transport(
        def: HttpProviderDef,
        transport: Arc<dyn HttpTransport>,
    ) -> Result<Self, String> {
        def.validate()?;
        let descriptor = def.to_descriptor();
        Ok(HttpProviderFactory {
            def: Arc::new(def),
            descriptor,
            transport,
        })
    }
}

trait HttpTransport: Send + Sync {
    fn send(
        &self,
        method: HttpMethod,
        url: &str,
        auth_header: Option<(&str, &str)>,
        body: Option<&str>,
    ) -> Result<String, String>;
}

struct UreqTransport;

impl HttpTransport for UreqTransport {
    fn send(
        &self,
        method: HttpMethod,
        url: &str,
        auth_header: Option<(&str, &str)>,
        body: Option<&str>,
    ) -> Result<String, String> {
        let agent = ureq::AgentBuilder::new().timeout(REQUEST_TIMEOUT).build();
        let mut req = match method {
            HttpMethod::Get => agent.get(url),
            HttpMethod::Post => agent.post(url),
        };
        req = req.set("Accept", "application/json");
        if let Some((name, val)) = auth_header {
            req = req.set(name, val);
        }
        let resp = match body {
            Some(payload) => req
                .set("Content-Type", "application/json")
                .send_string(payload),
            None => req.call(),
        };
        let resp = resp.map_err(|e| format!("HTTP request failed: {e}"))?;
        resp.into_string()
            .map_err(|e| format!("failed to read HTTP response: {e}"))
    }
}

impl ProviderFactory for HttpProviderFactory {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }

    fn open(
        &self,
        config: &ConnectionConfig,
        credentials: &Credentials,
    ) -> Result<SessionHandle, String> {
        let base_url = config
            .params
            .get(&self.def.base_url_field)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("missing required '{}' parameter", self.def.base_url_field))?;
        if !base_url.starts_with("http://") && !base_url.starts_with("https://") {
            return Err("HTTP provider base URL must use http:// or https://".to_string());
        }
        let base_url = base_url.trim_end_matches('/').to_string();
        let auth_header = resolve_auth_header(&self.def.auth, config, credentials);

        let client = Arc::new(HttpClient {
            base_url: base_url.clone(),
            auth_header,
            transport: Arc::clone(&self.transport),
        });

        let mut caps = CapabilitySet {
            catalog: None,
            reader: None,
            mutator: None,
            executor: None,
            completion: None,
            languages: Vec::new(),
        };
        if self.def.has_capability(HttpCapabilityName::Catalog)
            && let Some(cat) = &self.def.catalog
        {
            caps.catalog = Some(Arc::new(HttpCatalog {
                client: Arc::clone(&client),
                def: cat.clone(),
            }));
        }
        if self.def.has_capability(HttpCapabilityName::Read)
            && let Some(read) = &self.def.read
        {
            caps.reader = Some(Arc::new(HttpReader {
                client: Arc::clone(&client),
                def: read.clone(),
            }));
        }
        if self.def.has_capability(HttpCapabilityName::Query)
            && let Some(query) = &self.def.query
        {
            caps.executor = Some(Arc::new(HttpExecutor {
                client: Arc::clone(&client),
                def: query.clone(),
            }));
            caps.languages = self.descriptor.languages.clone();
        }

        let label = format!("{} ({base_url})", self.def.label);
        Ok(SessionHandle::new(label, Box::new(|| {}), caps))
    }
}

struct HttpClient {
    base_url: String,
    /// `(header_name, header_value)` — kept private and never printed in Debug/errors.
    auth_header: Option<(String, String)>,
    transport: Arc<dyn HttpTransport>,
}

impl HttpClient {
    fn request_json(
        &self,
        method: HttpMethod,
        relative_path: &str,
        body: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        let url = format!("{}{}", self.base_url, relative_path);
        let auth = self
            .auth_header
            .as_ref()
            .map(|(k, v)| (k.as_str(), v.as_str()));
        let text = self.transport.send(method, &url, auth, body)?;
        serde_json::from_str(&text).map_err(|e| format!("invalid JSON response: {e}"))
    }
}

fn resolve_auth_header(
    auth: &HttpAuthDef,
    config: &ConnectionConfig,
    credentials: &Credentials,
) -> Option<(String, String)> {
    match auth {
        HttpAuthDef::None => None,
        HttpAuthDef::Bearer { secret_field } => credentials
            .get(secret_field)
            .map(|tok| ("Authorization".to_string(), format!("Bearer {tok}"))),
        HttpAuthDef::Header { name, secret_field } => credentials
            .get(secret_field)
            .map(|tok| (name.clone(), tok.to_string())),
        HttpAuthDef::Basic {
            user_field,
            secret_field,
        } => {
            let user = config.params.get(user_field).unwrap_or("");
            let pass = credentials.get(secret_field).unwrap_or("");
            if user.is_empty() && pass.is_empty() {
                return None;
            }
            let encoded = base64_encode(format!("{user}:{pass}").as_bytes());
            Some(("Authorization".to_string(), format!("Basic {encoded}")))
        }
    }
}

struct HttpCatalog {
    client: Arc<HttpClient>,
    def: HttpCatalogDef,
}

impl CatalogCapability for HttpCatalog {
    fn children(&self, parent: Option<&NodeId>) -> Result<Vec<CatalogNode>, String> {
        if parent.is_some() {
            return Ok(Vec::new());
        }
        let json = self
            .client
            .request_json(HttpMethod::Get, &self.def.list_path, None)?;
        let items = select_pointer(&json, &self.def.items_pointer)
            .and_then(|v| v.as_array())
            .ok_or_else(|| "catalog response did not yield a JSON array".to_string())?;
        let kind = parse_node_kind(&self.def.node_kind);
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            let Some(id) = item.get(&self.def.id_field).and_then(|v| v.as_str()) else {
                continue;
            };
            let label = item
                .get(&self.def.label_field)
                .and_then(|v| v.as_str())
                .unwrap_or(id);
            out.push(CatalogNode::new(
                NodeId::new(id),
                kind.clone(),
                label,
                NodeCapabilities::NONE.readable(),
            ));
        }
        Ok(out)
    }

    fn resource_detail(&self, node: &NodeId) -> Result<ResourceDescriptor, String> {
        Ok(ResourceDescriptor::new(
            node.clone(),
            parse_node_kind(&self.def.node_kind),
        ))
    }
}

struct HttpReader {
    client: Arc<HttpClient>,
    def: HttpReadDef,
}

impl RecordReader for HttpReader {
    fn read(&self, request: &ReadRequest) -> Result<RecordSet, String> {
        let path = render_template(
            &self.def.path_template,
            request.resource.as_str(),
            request.limit,
            request.cursor.as_ref().map(|c| c.as_str()).unwrap_or(""),
            "",
        );
        let filter_str = match &request.filter {
            Filter::Raw(s) => s.as_str(),
            _ => "",
        };
        let body = self.def.body_template.as_ref().map(|tpl| {
            render_template(
                tpl,
                request.resource.as_str(),
                request.limit,
                request.cursor.as_ref().map(|c| c.as_str()).unwrap_or(""),
                filter_str,
            )
        });
        let json = self
            .client
            .request_json(self.def.method, &path, body.as_deref())?;
        let mut rs = json_to_record_set(
            &json,
            &self.def.rows_pointer,
            self.def.source_pointer.as_deref(),
            self.def.id_pointer.as_deref(),
        )?;
        if let Some(ptr) = &self.def.next_cursor_pointer
            && let Some(tok) = select_pointer(&json, ptr).and_then(|v| v.as_str())
            && !tok.is_empty()
        {
            rs.continuation = Some(crate::model::ContinuationToken::new(tok));
            rs.truncated = true;
        }
        Ok(rs)
    }
}

struct HttpExecutor {
    client: Arc<HttpClient>,
    def: HttpQueryDef,
}

impl QueryExecutor for HttpExecutor {
    fn execute(&self, request: &QueryRequest) -> Result<Vec<StatementResult>, String> {
        if request.language.as_ref() != self.def.language_id {
            return Err(format!(
                "provider expects language '{}', got '{}'",
                self.def.language_id, request.language
            ));
        }
        let started = Instant::now();
        let json = self.client.request_json(
            self.def.method,
            &self.def.path_template,
            Some(&request.text),
        )?;
        let rs = json_to_record_set(
            &json,
            &self.def.rows_pointer,
            self.def.source_pointer.as_deref(),
            None,
        )?;
        Ok(vec![StatementResult {
            statement: request.text.clone(),
            columns: rs
                .fields
                .iter()
                .map(|f| OutputColumn {
                    name: f.name.clone(),
                    data_type: f.data_type.clone(),
                })
                .collect(),
            rows: rs.rows.into_iter().map(|r| r.values).collect(),
            truncated: rs.truncated,
            rows_affected: 0,
            is_query: true,
            elapsed_ms: started.elapsed().as_millis() as u64,
        }])
    }
}

fn select_pointer<'a>(json: &'a serde_json::Value, pointer: &str) -> Option<&'a serde_json::Value> {
    if pointer.is_empty() {
        Some(json)
    } else {
        json.pointer(pointer)
    }
}

fn json_to_record_set(
    json: &serde_json::Value,
    rows_pointer: &str,
    source_pointer: Option<&str>,
    id_pointer: Option<&str>,
) -> Result<RecordSet, String> {
    let items = select_pointer(json, rows_pointer)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("JSON pointer '{rows_pointer}' did not resolve to an array"))?;

    let mut keys: Vec<String> = Vec::new();
    let mut extracted: Vec<(Option<RecordIdentity>, &serde_json::Value)> =
        Vec::with_capacity(items.len());
    for item in items {
        let identity = id_pointer
            .and_then(|p| select_pointer(item, p))
            .map(|v| RecordIdentity::single("_id", DataValue::from_json(v)));
        let doc = source_pointer
            .and_then(|p| select_pointer(item, p))
            .unwrap_or(item);
        if let Some(obj) = doc.as_object() {
            for k in obj.keys() {
                if !keys.contains(k) {
                    keys.push(k.clone());
                }
            }
        }
        extracted.push((identity, doc));
    }
    if keys.is_empty() {
        keys.push("document".to_string());
    }
    let fields: Arc<[FieldDescriptor]> = keys
        .iter()
        .map(|k| FieldDescriptor::new(k.clone(), DataType::new(TypeCategory::Json, "json")))
        .collect::<Vec<_>>()
        .into();
    let rows = extracted
        .into_iter()
        .map(|(identity, doc)| {
            let values = if let Some(obj) = doc.as_object() {
                keys.iter()
                    .map(|k| {
                        obj.get(k)
                            .map(DataValue::from_json)
                            .unwrap_or(DataValue::Null)
                    })
                    .collect()
            } else {
                vec![DataValue::from_json(doc)]
            };
            RecordRow { identity, values }
        })
        .collect();
    Ok(RecordSet {
        fields,
        rows,
        window: PageWindow::default(),
        truncated: false,
        continuation: None,
    })
}

fn render_template(tpl: &str, resource: &str, limit: usize, cursor: &str, filter: &str) -> String {
    tpl.replace("{resource}", resource)
        .replace("{limit}", &limit.to_string())
        .replace("{cursor}", cursor)
        .replace("{filter}", filter)
}

fn parse_node_kind(kind: &str) -> NodeKind {
    match kind.to_ascii_lowercase().as_str() {
        "index" => NodeKind::Index,
        "collection" => NodeKind::Collection,
        "table" => NodeKind::Table,
        "bucket" => NodeKind::Bucket,
        "key" => NodeKind::Key,
        other => NodeKind::Custom(Arc::from(other)),
    }
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::{ConnectionParams, ProviderId};

    struct MockEsTransport;

    impl HttpTransport for MockEsTransport {
        fn send(
            &self,
            _method: HttpMethod,
            url: &str,
            auth_header: Option<(&str, &str)>,
            _body: Option<&str>,
        ) -> Result<String, String> {
            assert_eq!(
                auth_header,
                Some(("Authorization", "Bearer top-secret-token"))
            );
            if url.ends_with("/_cat/indices?format=json") {
                Ok(r#"[{"index":"logs-2026"}]"#.to_string())
            } else {
                Ok(
                    r#"{"_scroll_id":"cur-2","hits":{"hits":[{"_id":"1","_source":{"msg":"ok","code":200}}]}}"#
                        .to_string(),
                )
            }
        }
    }

    fn sample_es_def() -> &'static str {
        r#"{
            "format_version": 1,
            "id": "elasticsearch",
            "label": "Elasticsearch",
            "version": 1,
            "category": "search",
            "base_url_field": "url",
            "schema": [
                {"id": "url", "label": "URL", "kind": "text", "required": true},
                {"id": "api-key", "label": "API Key", "kind": "secret", "required": false}
            ],
            "auth": {"type": "bearer", "secret_field": "api-key"},
            "capabilities": ["catalog", "read", "query"],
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
                "source_pointer": "/_source",
                "id_pointer": "/_id",
                "next_cursor_pointer": "/_scroll_id"
            },
            "query": {
                "language_id": "es-dsl",
                "language_label": "Elasticsearch DSL",
                "method": "POST",
                "path_template": "/_search",
                "rows_pointer": "/hits/hits",
                "source_pointer": "/_source"
            }
        }"#
    }

    #[test]
    fn rejects_unbacked_capabilities_and_unsafe_paths() {
        let bad_cap = r#"{
            "format_version": 1, "id": "bad", "label": "Bad", "version": 1,
            "category": "http",
            "schema": [{"id": "url", "label": "URL", "kind": "text", "required": true}],
            "capabilities": ["catalog"]
        }"#;
        assert!(HttpProviderDef::from_json(bad_cap).is_err());

        let ssrf = r#"{
            "format_version": 1, "id": "bad2", "label": "Bad2", "version": 1,
            "category": "http",
            "schema": [{"id": "url", "label": "URL", "kind": "text", "required": true}],
            "capabilities": ["catalog"],
            "catalog": {"list_path": "http://169.254.169.254/latest", "id_field": "id", "label_field": "id"}
        }"#;
        assert!(HttpProviderDef::from_json(ssrf).is_err());

        let non_secret_auth = r#"{
            "format_version": 1, "id": "bad3", "label": "Bad3", "version": 1,
            "category": "http",
            "schema": [
                {"id": "url", "label": "URL", "kind": "text", "required": true},
                {"id": "token", "label": "Token", "kind": "text", "required": false}
            ],
            "auth": {"type": "bearer", "secret_field": "token"},
            "capabilities": []
        }"#;
        assert!(HttpProviderDef::from_json(non_secret_auth).is_err());
    }

    #[test]
    fn executes_catalog_read_and_query_with_bearer_auth() {
        let def = HttpProviderDef::from_json(sample_es_def()).unwrap();
        let factory = HttpProviderFactory::with_transport(def, Arc::new(MockEsTransport)).unwrap();
        let config = ConnectionConfig {
            source_id: 1,
            provider: ProviderId::new("elasticsearch"),
            params: ConnectionParams::from_pairs([("url", "http://es.local:9200")]),
        };
        let creds = Credentials::new().with("api-key", "top-secret-token");
        let session = factory.open(&config, &creds).unwrap();
        assert!(!session.label().contains("top-secret-token"));

        let nodes = session
            .capabilities()
            .catalog
            .as_ref()
            .unwrap()
            .children(None)
            .unwrap();
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].id.as_str(), "logs-2026");

        let page = session
            .capabilities()
            .reader
            .as_ref()
            .unwrap()
            .read(&ReadRequest::new(NodeId::new("logs-2026"), 10))
            .unwrap();
        assert_eq!(page.rows.len(), 1);
        assert_eq!(page.continuation.as_ref().unwrap().as_str(), "cur-2");
        assert!(page.rows[0].identity.is_some());

        let res = session
            .capabilities()
            .executor
            .as_ref()
            .unwrap()
            .execute(&QueryRequest::in_language("es-dsl", "{}", 10))
            .unwrap();
        assert_eq!(res[0].rows.len(), 1);
    }
}
