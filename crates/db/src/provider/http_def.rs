//! Declarative HTTP/JSON provider definition format and validation.
//!
//! Janet extensions supply a JSON descriptor that is parsed and validated
//! here before entering the provider registry.  Rust owns all network I/O,
//! TLS, and credentials; definitions can only declare allow-listed relative
//! paths and capabilities backed by concrete endpoint mappings.

use serde::{Deserialize, Serialize};

use super::language::{CompletionKind, LanguageDescriptor, StatementSplitter};
use super::registry::{FormField, FormKind, ProviderCategory, ProviderDescriptor, ProviderId};

pub const HTTP_PROVIDER_FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HttpCapabilityName {
    Catalog,
    Read,
    Query,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    #[default]
    Get,
    Post,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum HttpAuthDef {
    #[default]
    None,
    Bearer {
        secret_field: String,
    },
    Basic {
        user_field: String,
        secret_field: String,
    },
    Header {
        name: String,
        secret_field: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpCatalogDef {
    pub list_path: String,
    #[serde(default)]
    pub items_pointer: String,
    pub id_field: String,
    pub label_field: String,
    #[serde(default = "default_node_kind")]
    pub node_kind: String,
}

fn default_node_kind() -> String {
    "collection".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpReadDef {
    #[serde(default)]
    pub method: HttpMethod,
    pub path_template: String,
    #[serde(default)]
    pub body_template: Option<String>,
    #[serde(default)]
    pub rows_pointer: String,
    #[serde(default)]
    pub source_pointer: Option<String>,
    #[serde(default)]
    pub id_pointer: Option<String>,
    #[serde(default)]
    pub next_cursor_pointer: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpQueryDef {
    pub language_id: String,
    pub language_label: String,
    #[serde(default = "default_post")]
    pub method: HttpMethod,
    pub path_template: String,
    #[serde(default)]
    pub rows_pointer: String,
    #[serde(default)]
    pub source_pointer: Option<String>,
}

fn default_post() -> HttpMethod {
    HttpMethod::Post
}

fn default_base_url_field() -> String {
    "url".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpProviderDef {
    pub format_version: u32,
    pub id: String,
    pub label: String,
    pub version: u32,
    pub category: ProviderCategory,
    #[serde(default = "default_base_url_field")]
    pub base_url_field: String,
    #[serde(default)]
    pub schema: Vec<FormField>,
    #[serde(default)]
    pub auth: HttpAuthDef,
    #[serde(default)]
    pub capabilities: Vec<HttpCapabilityName>,
    #[serde(default)]
    pub catalog: Option<HttpCatalogDef>,
    #[serde(default)]
    pub read: Option<HttpReadDef>,
    #[serde(default)]
    pub query: Option<HttpQueryDef>,
}

impl HttpProviderDef {
    pub fn from_json(json: &str) -> Result<Self, String> {
        let def: Self =
            serde_json::from_str(json).map_err(|e| format!("invalid provider definition: {e}"))?;
        def.validate()?;
        Ok(def)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.format_version != HTTP_PROVIDER_FORMAT_VERSION {
            return Err(format!(
                "unsupported provider format_version {} (expected {HTTP_PROVIDER_FORMAT_VERSION})",
                self.format_version
            ));
        }
        if self.id.trim().is_empty() {
            return Err("provider id must not be empty".to_string());
        }
        if self.label.trim().is_empty() {
            return Err(format!("provider {} needs a label", self.id));
        }
        if self.version == 0 {
            return Err(format!("provider {} needs a version > 0", self.id));
        }
        if !self.schema.iter().any(|f| f.id == self.base_url_field) {
            return Err(format!(
                "provider {} schema must declare base_url_field '{}'",
                self.id, self.base_url_field
            ));
        }
        // Auth secret fields must be declared as FormKind::Secret so credentials
        // stay in secret storage and never land in plaintext settings.
        if let Some(secret_field) = self.auth.secret_field() {
            let is_secret = self
                .schema
                .iter()
                .any(|f| f.id == secret_field && f.kind == FormKind::Secret);
            if !is_secret {
                return Err(format!(
                    "auth secret_field '{secret_field}' must be declared as FormKind::Secret"
                ));
            }
        }
        // Capability verification: every declared capability must have a valid
        // endpoint mapping backed by the HTTP runtime.
        for cap in &self.capabilities {
            match cap {
                HttpCapabilityName::Catalog => {
                    let Some(cat) = &self.catalog else {
                        return Err("declared capability 'catalog' has no catalog mapping".into());
                    };
                    validate_relative_path(&cat.list_path)?;
                }
                HttpCapabilityName::Read => {
                    let Some(read) = &self.read else {
                        return Err("declared capability 'read' has no read mapping".into());
                    };
                    validate_relative_path(&read.path_template)?;
                }
                HttpCapabilityName::Query => {
                    let Some(query) = &self.query else {
                        return Err("declared capability 'query' has no query mapping".into());
                    };
                    validate_relative_path(&query.path_template)?;
                }
            }
        }
        Ok(())
    }

    pub fn has_capability(&self, cap: HttpCapabilityName) -> bool {
        self.capabilities.contains(&cap)
    }

    pub fn to_descriptor(&self) -> ProviderDescriptor {
        let mut languages = Vec::new();
        if self.has_capability(HttpCapabilityName::Query)
            && let Some(q) = &self.query
        {
            languages.push(LanguageDescriptor {
                id: Box::leak(q.language_id.clone().into_boxed_str()),
                label: Box::leak(q.language_label.clone().into_boxed_str()),
                splitter: StatementSplitter::WholeBuffer,
                completion: CompletionKind::None,
                line_comment: None,
                block_comment: None,
            });
        }
        ProviderDescriptor {
            id: ProviderId::new(self.id.clone()),
            label: self.label.clone(),
            version: self.version,
            category: self.category,
            schema: self.schema.clone(),
            languages,
        }
    }
}

impl HttpAuthDef {
    pub fn secret_field(&self) -> Option<&str> {
        match self {
            HttpAuthDef::None => None,
            HttpAuthDef::Bearer { secret_field }
            | HttpAuthDef::Basic { secret_field, .. }
            | HttpAuthDef::Header { secret_field, .. } => Some(secret_field.as_str()),
        }
    }
}

/// Endpoint allow-list rule: every template must be a relative path starting
/// with `/` and free of schemes (`://`) or path traversal (`..`).
pub(crate) fn validate_relative_path(path: &str) -> Result<(), String> {
    if !path.starts_with('/') {
        return Err(format!("endpoint path must start with '/': {path}"));
    }
    if path.contains("://") || path.contains("..") {
        return Err(format!("unsafe endpoint path rejected: {path}"));
    }
    Ok(())
}
