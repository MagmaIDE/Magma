//! Configured data sources: provider id, params, display name.

use db::provider::ConnectionConfig;

/// One configured data source: stable provider id, non-secret params,
/// display name, and the secret-persistence preference.  Config and
/// credentials stay apart — passwords resolve at connect time only.
#[derive(Debug, Clone)]
pub struct SourceEntry {
    pub config: ConnectionConfig,
    pub name: String,
    pub save_password: bool,
}

impl SourceEntry {
    pub fn id(&self) -> u64 {
        self.config.source_id
    }

    pub fn provider(&self) -> &str {
        self.config.provider.as_str()
    }

    /// The endpoint label the explorer shows for the connection node,
    /// read from the params the provider's schema defines.
    pub fn endpoint_label(&self) -> String {
        let p = &self.config.params;
        if let Some(path) = p.get("path") {
            return path.to_string();
        }
        let host = p.get("host").unwrap_or("localhost");
        match (p.get("user"), p.get("port")) {
            (Some(user), Some(port)) if !user.is_empty() => {
                format!("{user}@{host}:{port}")
            }
            _ => host.to_string(),
        }
    }
}
