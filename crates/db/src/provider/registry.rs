//! Provider identity, descriptors, and the runtime registry.  Providers
//! are identified by stable string ids — never enum ordinals — and
//! declare their connection schemas declaratively so forms can be
//! generated instead of hardcoded per driver.

use serde::{Deserialize, Serialize};

use super::language::LanguageDescriptor;
use super::session::SessionHandle;

/// Stable provider identity.  Persisted as its string; parsing old enum
/// names happens once, at settings migration, never at use sites.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProviderId(String);

impl ProviderId {
    pub fn new(id: impl Into<String>) -> Self {
        ProviderId(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for ProviderId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Serialize for ProviderId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for ProviderId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(ProviderId)
    }
}

/// What family of data system the provider fronts — presentation hints,
/// not capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderCategory {
    /// A local file database (SQLite).
    Embedded,
    Sql,
    Document,
    KeyValue,
    Search,
    TimeSeries,
    Graph,
    Http,
    Generic,
}

/// The input shape of one connection form field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FormKind {
    Text,
    /// Local file path (embedded databases).
    Path,
    Port,
    /// A credential: resolved from secret storage at connect time, never
    /// persisted with the config.
    Secret,
    Bool,
    /// (value, label) pairs.
    Choice(Vec<(String, String)>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormField {
    pub id: String,
    pub label: String,
    pub kind: FormKind,
    pub required: bool,
    pub default: Option<String>,
    pub placeholder: Option<String>,
}

impl FormField {
    pub fn new(id: impl Into<String>, label: impl Into<String>, kind: FormKind) -> Self {
        FormField {
            id: id.into(),
            label: label.into(),
            kind,
            required: false,
            default: None,
            placeholder: None,
        }
    }

    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    pub fn with_default(mut self, default: impl Into<String>) -> Self {
        self.default = Some(default.into());
        self
    }

    pub fn with_placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }
}

/// Everything the UI and kernel need to know about a provider without
/// opening a connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderDescriptor {
    pub id: ProviderId,
    pub label: String,
    /// Descriptor format version, bumped when the schema contract changes.
    pub version: u32,
    pub category: ProviderCategory,
    pub schema: Vec<FormField>,
    pub languages: Vec<LanguageDescriptor>,
}

/// Ordered, non-secret connection parameters.  Field ids come from the
/// provider's schema.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionParams {
    entries: Vec<(String, String)>,
}

impl ConnectionParams {
    pub fn from_pairs<I: IntoIterator<Item = (impl Into<String>, impl Into<String>)>>(
        entries: I,
    ) -> Self {
        ConnectionParams {
            entries: entries
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// One persisted data source: identity + provider + non-secret params.
/// Credentials are resolved separately at connect time and never persist
/// here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionConfig {
    pub source_id: u64,
    pub provider: ProviderId,
    pub params: ConnectionParams,
}

/// Secrets resolved by the kernel (secret file or session memory), handed
/// to a factory at open time.  Providers never persist or log these.
#[derive(Debug, Clone, Default)]
pub struct Credentials {
    entries: Vec<(String, String)>,
}

impl Credentials {
    pub fn new() -> Self {
        Credentials {
            entries: Vec::new(),
        }
    }

    pub fn with(mut self, id: impl Into<String>, value: impl Into<String>) -> Self {
        self.entries.push((id.into(), value.into()));
        self
    }

    pub fn get(&self, id: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(k, _)| k == id)
            .map(|(_, v)| v.as_str())
            .filter(|v| !v.is_empty())
    }
}

/// A provider implementation the registry can open connections with.
pub trait ProviderFactory: Send + Sync {
    fn descriptor(&self) -> &ProviderDescriptor;
    fn open(
        &self,
        config: &ConnectionConfig,
        credentials: &Credentials,
    ) -> Result<SessionHandle, String>;
}

/// Runtime provider registry: builtin natives today, ODBC / HTTP /
/// Janet-defined providers as they land.  Registration validates that a
/// descriptor is well-formed; capability claims are verified against what
/// the factory's sessions actually expose.
#[derive(Default)]
pub struct ProviderRegistry {
    factories: Vec<Box<dyn ProviderFactory>>,
}

impl ProviderRegistry {
    pub fn new() -> Self {
        ProviderRegistry {
            factories: Vec::new(),
        }
    }

    /// Register a factory, rejecting malformed descriptors so a bad
    /// provider definition cannot enter the runtime.
    pub fn register(&mut self, factory: Box<dyn ProviderFactory>) -> Result<(), String> {
        let d = factory.descriptor();
        if d.id.as_str().is_empty() {
            return Err("provider id must not be empty".to_string());
        }
        if d.label.is_empty() {
            return Err(format!("provider {} needs a label", d.id));
        }
        if d.version == 0 {
            return Err(format!("provider {} needs a version", d.id));
        }
        if self.get(d.id.as_str()).is_some() {
            return Err(format!("provider {} is already registered", d.id));
        }
        self.factories.push(factory);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&dyn ProviderFactory> {
        self.factories
            .iter()
            .find(|f| f.descriptor().id.as_str() == id)
            .map(|f| f.as_ref())
    }

    pub fn providers(&self) -> Vec<&ProviderDescriptor> {
        self.factories.iter().map(|f| f.descriptor()).collect()
    }

    pub fn len(&self) -> usize {
        self.factories.len()
    }

    pub fn is_empty(&self) -> bool {
        self.factories.is_empty()
    }

    pub fn unregister(&mut self, id: &str) -> bool {
        let before = self.factories.len();
        self.factories.retain(|f| f.descriptor().id.as_str() != id);
        self.factories.len() != before
    }
}

static BUILTIN_IDS: &[&str] = &[
    "sqlite", "postgres", "mysql", "mariadb", "mssql", "mongodb", "redis",
];

static GLOBAL_REGISTRY: std::sync::LazyLock<std::sync::RwLock<ProviderRegistry>> =
    std::sync::LazyLock::new(|| {
        let mut reg = ProviderRegistry::new();
        super::sql_provider::register_sql_providers(&mut reg);
        let _ = reg.register(Box::new(super::mongo_provider::MongoProviderFactory::new()));
        let _ = reg.register(Box::new(super::redis_provider::RedisProviderFactory::new()));
        std::sync::RwLock::new(reg)
    });

pub fn global_registry() -> &'static std::sync::RwLock<ProviderRegistry> {
    &GLOBAL_REGISTRY
}

pub fn register_provider(factory: Box<dyn ProviderFactory>) -> Result<(), String> {
    let mut guard = GLOBAL_REGISTRY.write().unwrap_or_else(|e| e.into_inner());
    guard.register(factory)
}

pub fn unregister_provider(id: &str) -> Result<bool, String> {
    if BUILTIN_IDS.contains(&id) {
        return Err(format!("cannot unregister built-in provider '{id}'"));
    }
    let mut guard = GLOBAL_REGISTRY.write().unwrap_or_else(|e| e.into_inner());
    Ok(guard.unregister(id))
}

pub fn list_providers() -> Vec<ProviderDescriptor> {
    let guard = GLOBAL_REGISTRY.read().unwrap_or_else(|e| e.into_inner());
    guard.providers().into_iter().cloned().collect()
}
