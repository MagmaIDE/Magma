//! The builtin SQL-family providers: five descriptors (SQLite,
//! PostgreSQL, MySQL, MariaDB, SQL Server) over the four native drivers,
//! each declaring its connection schema for generated forms.

use super::language::{LanguageDescriptor, SQL_LANGUAGE};
use super::registry::{
    ConnectionConfig, Credentials, FormField, FormKind, ProviderCategory, ProviderDescriptor,
    ProviderFactory, ProviderId,
};
use crate::{Connection, DataSource, DriverKind, SslMode};

/// Register the builtin SQL providers into `registry`.
pub fn register_sql_providers(registry: &mut super::registry::ProviderRegistry) {
    let providers: Vec<Box<dyn ProviderFactory>> = vec![
        Box::new(BuiltinSql::sqlite()),
        Box::new(BuiltinSql::postgres()),
        Box::new(BuiltinSql::mysql()),
        Box::new(BuiltinSql::mariadb()),
        Box::new(BuiltinSql::sqlserver()),
    ];
    for p in providers {
        // Builtin descriptors are compile-time correct; registration
        // failures are programmer errors worth surfacing loudly.
        registry
            .register(p)
            .unwrap_or_else(|e| panic!("builtin provider rejected: {e}"));
    }
}

/// Build the legacy connection handle input for one of the builtin SQL
/// providers.  Credentials are not part of the mapping — they flow to
/// [`crate::connect`] at open time and are never persisted.  The kernel
/// uses this while it still persists `DataSource`s; the full registry
/// path supersedes it in M6.
pub fn sql_data_source(provider: &str, config: &ConnectionConfig) -> Result<DataSource, String> {
    let factory = BuiltinSql::for_id(provider)?;
    factory.data_source(config)
}

/// One builtin SQL provider factory by id — for registries that need an
/// individual provider object (tests, selective registration).
pub fn builtin_sql_factory(id: &str) -> Result<BuiltinSql, String> {
    BuiltinSql::for_id(id)
}

pub struct BuiltinSql {
    descriptor: ProviderDescriptor,
}

impl BuiltinSql {
    fn for_id(id: &str) -> Result<Self, String> {
        match id {
            "sqlite" => Ok(Self::sqlite()),
            "postgres" => Ok(Self::postgres()),
            "mysql" => Ok(Self::mysql()),
            "mariadb" => Ok(Self::mariadb()),
            "sqlserver" => Ok(Self::sqlserver()),
            other => Err(format!("{other} is not a builtin SQL provider")),
        }
    }

    fn descriptor(
        id: &'static str,
        label: &str,
        category: ProviderCategory,
        fields: Vec<FormField>,
    ) -> ProviderDescriptor {
        ProviderDescriptor {
            id: ProviderId::new(id),
            label: label.to_string(),
            version: 1,
            category,
            schema: fields,
            languages: vec![SQL_LANGUAGE],
        }
    }

    fn sqlite() -> Self {
        let fields = vec![
            FormField::new("path", "Database file", FormKind::Path)
                .required()
                .with_placeholder("/path/to/database.sqlite"),
        ];
        BuiltinSql {
            descriptor: Self::descriptor("sqlite", "SQLite", ProviderCategory::Embedded, fields),
        }
    }

    fn postgres() -> Self {
        let fields = vec![
            FormField::new("host", "Host", FormKind::Text)
                .required()
                .with_placeholder("localhost"),
            FormField::new("port", "Port", FormKind::Port).with_default("5432"),
            FormField::new("database", "Database", FormKind::Text),
            FormField::new("user", "User", FormKind::Text).with_default("postgres"),
            FormField::new("password", "Password", FormKind::Secret),
            FormField::new(
                "ssl-mode",
                "SSL",
                FormKind::Choice(vec![
                    ("prefer".into(), "Prefer".into()),
                    ("require".into(), "Require".into()),
                    ("disabled".into(), "Disabled".into()),
                ]),
            )
            .with_default("prefer"),
            FormField::new("trust-cert", "Trust server certificate", FormKind::Bool),
            FormField::new("url", "Connection URL", FormKind::Text)
                .with_placeholder("postgres://user@host:5432/db"),
        ];
        BuiltinSql {
            descriptor: Self::descriptor("postgres", "PostgreSQL", ProviderCategory::Sql, fields),
        }
    }

    fn mysql_common(id: &'static str, label: &str) -> Self {
        let fields = vec![
            FormField::new("host", "Host", FormKind::Text)
                .required()
                .with_placeholder("localhost"),
            FormField::new("port", "Port", FormKind::Port).with_default("3306"),
            FormField::new("database", "Database", FormKind::Text),
            FormField::new("user", "User", FormKind::Text).with_default("root"),
            FormField::new("password", "Password", FormKind::Secret),
            FormField::new(
                "ssl-mode",
                "SSL",
                FormKind::Choice(vec![
                    ("prefer".into(), "Prefer".into()),
                    ("require".into(), "Require".into()),
                    ("disabled".into(), "Disabled".into()),
                ]),
            )
            .with_default("prefer"),
            FormField::new("trust-cert", "Trust server certificate", FormKind::Bool),
            FormField::new("url", "Connection URL", FormKind::Text),
        ];
        BuiltinSql {
            descriptor: Self::descriptor(id, label, ProviderCategory::Sql, fields),
        }
    }

    fn mysql() -> Self {
        Self::mysql_common("mysql", "MySQL")
    }

    fn mariadb() -> Self {
        Self::mysql_common("mariadb", "MariaDB")
    }

    fn sqlserver() -> Self {
        let fields = vec![
            FormField::new("host", "Host", FormKind::Text)
                .required()
                .with_placeholder("localhost"),
            FormField::new("port", "Port", FormKind::Port).with_default("1433"),
            FormField::new("database", "Database", FormKind::Text),
            FormField::new("user", "User", FormKind::Text).with_default("sa"),
            FormField::new("password", "Password", FormKind::Secret),
            FormField::new("trust-cert", "Trust server certificate", FormKind::Bool),
        ];
        BuiltinSql {
            descriptor: Self::descriptor("sqlserver", "SQL Server", ProviderCategory::Sql, fields),
        }
    }

    /// Non-secret facts as the legacy connection handle input.  Field ids
    /// mirror the declared schema, and absent params fall back to the
    /// schema's declared defaults — the descriptor is the single source of
    /// truth.
    fn data_source(&self, config: &ConnectionConfig) -> Result<DataSource, String> {
        let id = self.descriptor.id.as_str();
        let kind = DriverKind::parse(id).ok_or_else(|| format!("{id} has no native driver"))?;
        let param = |field: &str| -> Option<String> {
            config
                .params
                .get(field)
                .map(str::to_string)
                .or_else(|| {
                    self.descriptor
                        .schema
                        .iter()
                        .find(|f| f.id == field)
                        .and_then(|f| f.default.clone())
                })
                .filter(|s| !s.is_empty())
        };
        let host = if kind == DriverKind::Sqlite {
            param("path").ok_or_else(|| "sqlite needs a database file path".to_string())?
        } else {
            param("host").ok_or_else(|| format!("{id} needs a host"))?
        };
        Ok(DataSource {
            id: config.source_id,
            name: self.descriptor.label.clone(),
            kind,
            host,
            port: param("port")
                .and_then(|s| s.parse::<u16>().ok())
                .unwrap_or_else(|| kind.default_port()),
            database: param("database").unwrap_or_default(),
            user: param("user").unwrap_or_default(),
            ssl_mode: param("ssl-mode")
                .and_then(|s| SslMode::parse(&s))
                .unwrap_or(SslMode::Prefer),
            trust_cert: param("trust-cert").is_some_and(|s| s == "true"),
            save_password: false,
            url: param("url"),
        })
    }
}

impl ProviderFactory for BuiltinSql {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }

    fn open(
        &self,
        config: &ConnectionConfig,
        credentials: &Credentials,
    ) -> Result<Connection, String> {
        let source = self.data_source(config)?;
        crate::connect(&source, credentials.get("password"))
    }
}

/// Language ids the SQL family declares — re-exported for descriptor
/// consumers that match on the language rather than the provider.
pub fn sql_language() -> &'static LanguageDescriptor {
    &SQL_LANGUAGE
}
