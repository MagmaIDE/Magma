//! ODBC compatibility provider descriptor, connection-string builder, and
//! runtime driver-manager probe (M11).
//!
//! Keeps default builds free of a hard compile-time `-lodbc` link dependency
//! (see `docs/architecture/odbc-packaging.md`).

use std::path::Path;

use super::language::SQL_LANGUAGE;
use super::registry::{
    ConnectionConfig, Credentials, FormField, FormKind, ProviderCategory, ProviderDescriptor,
    ProviderFactory, ProviderId,
};
use super::session::SessionHandle;

/// Result of probing the host for an ODBC driver manager library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OdbcAvailability {
    /// A platform ODBC driver manager library was located at `path`.
    Available { library: String },
    /// No ODBC driver manager was found in standard system locations.
    Missing { hint: String },
}

/// Probe standard platform paths for an installed ODBC driver manager without
/// linking against `libodbc` at compile time.
pub fn probe_driver_manager() -> OdbcAvailability {
    #[cfg(target_os = "macos")]
    let candidates = [
        "/opt/homebrew/lib/libodbc.2.dylib",
        "/usr/local/lib/libodbc.2.dylib",
        "/opt/homebrew/lib/libodbc.dylib",
        "/usr/local/lib/libodbc.dylib",
        "/usr/lib/libiodbc.dylib",
    ];
    #[cfg(target_os = "linux")]
    let candidates = [
        "/usr/lib/x86_64-linux-gnu/libodbc.so.2",
        "/usr/lib/aarch64-linux-gnu/libodbc.so.2",
        "/usr/lib64/libodbc.so.2",
        "/usr/lib/libodbc.so.2",
    ];
    #[cfg(target_os = "windows")]
    let candidates = ["C:\\Windows\\System32\\odbc32.dll"];

    for path in candidates {
        if Path::new(path).exists() {
            return OdbcAvailability::Available {
                library: path.to_string(),
            };
        }
    }
    OdbcAvailability::Missing {
        hint: "Install unixODBC (e.g. `brew install unixodbc` on macOS or `apt install unixodbc` on Linux) to use ODBC data sources.".to_string(),
    }
}

/// Escape an ODBC connection-string value using brace quoting when it contains
/// `;`, `=`, `{`, `}`, or leading/trailing whitespace.
pub fn escape_odbc_value(val: &str) -> String {
    let needs_braces = val.is_empty()
        || val.starts_with(' ')
        || val.ends_with(' ')
        || val.contains([';', '=', '{', '}']);
    if needs_braces {
        format!("{{{}}}", val.replace('}', "}}"))
    } else {
        val.to_string()
    }
}

/// Assemble an ODBC connection string from non-secret config params plus
/// resolved credentials.  The returned string may contain secrets and must
/// never be logged or persisted.
pub fn build_connection_string(
    config: &ConnectionConfig,
    credentials: &Credentials,
) -> Result<String, String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(raw) = config
        .params
        .get("connection-string")
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        parts.push(raw.trim_end_matches(';').to_string());
    } else if let Some(dsn) = config
        .params
        .get("dsn")
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        parts.push(format!("DSN={}", escape_odbc_value(dsn)));
    } else {
        return Err("ODBC requires either a DSN or a connection-string".to_string());
    }
    if let Some(user) = config
        .params
        .get("user")
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        parts.push(format!("UID={}", escape_odbc_value(user)));
    }
    if let Some(pw) = credentials.get("password") {
        parts.push(format!("PWD={}", escape_odbc_value(pw)));
    }
    Ok(parts.join(";"))
}

pub struct OdbcProviderFactory {
    descriptor: ProviderDescriptor,
}

impl OdbcProviderFactory {
    pub fn new() -> Self {
        OdbcProviderFactory {
            descriptor: ProviderDescriptor {
                id: ProviderId::new("odbc"),
                label: "ODBC (Generic)".to_string(),
                version: 1,
                category: ProviderCategory::Generic,
                schema: vec![
                    FormField::new("dsn", "DSN", FormKind::Text)
                        .with_placeholder("MyDataSource"),
                    FormField::new("connection-string", "Connection String", FormKind::Text)
                        .with_placeholder("Driver={PostgreSQL};Server=localhost;Database=app"),
                    FormField::new("user", "Username", FormKind::Text),
                    FormField::new("password", "Password", FormKind::Secret),
                ],
                languages: vec![SQL_LANGUAGE],
            },
        }
    }
}

impl Default for OdbcProviderFactory {
    fn default() -> Self {
        Self::new()
    }
}

impl ProviderFactory for OdbcProviderFactory {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }

    fn open(
        &self,
        config: &ConnectionConfig,
        credentials: &Credentials,
    ) -> Result<SessionHandle, String> {
        let _conn_str = build_connection_string(config, credentials)?;
        match probe_driver_manager() {
            OdbcAvailability::Missing { hint } => Err(format!(
                "ODBC driver manager not found. {hint}"
            )),
            OdbcAvailability::Available { library } => Err(format!(
                "ODBC driver manager detected at {library}, but this binary was built without the optional `odbc` runtime bridge feature (see docs/architecture/odbc-packaging.md)."
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::ConnectionParams;

    #[test]
    fn builds_and_escapes_odbc_connection_strings_safely() {
        let config = ConnectionConfig {
            source_id: 1,
            provider: ProviderId::new("odbc"),
            params: ConnectionParams::from_pairs([
                ("dsn", "analytics"),
                ("user", "alice"),
            ]),
        };
        let creds = Credentials::new().with("password", "p@ss;word}1");
        let built = build_connection_string(&config, &creds).expect("build");
        assert_eq!(built, "DSN=analytics;UID=alice;PWD={p@ss;word}}1}");
    }

    #[test]
    fn rejects_missing_dsn_and_connection_string() {
        let config = ConnectionConfig {
            source_id: 1,
            provider: ProviderId::new("odbc"),
            params: ConnectionParams::default(),
        };
        assert!(build_connection_string(&config, &Credentials::new()).is_err());
    }

    #[test]
    fn open_never_leaks_password_in_errors() {
        let factory = OdbcProviderFactory::new();
        let config = ConnectionConfig {
            source_id: 1,
            provider: ProviderId::new("odbc"),
            params: ConnectionParams::from_pairs([("dsn", "corp")]),
        };
        let creds = Credentials::new().with("password", "super-secret-odbc-pw");
        let err = factory.open(&config, &creds).err().expect("error");
        assert!(!err.contains("super-secret-odbc-pw"));
    }
}
