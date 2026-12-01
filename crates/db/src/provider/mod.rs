//! Capability-oriented provider surface: request/result types, the
//! capability traits, and adapters that implement them over concrete
//! engines.

pub mod bson_wire;
pub mod capabilities;
pub mod http_def;
pub mod http_runtime;
pub mod language;
pub mod mongo_provider;
pub mod odbc_provider;
pub mod redis_provider;
pub mod redis_wire;
pub mod registry;
pub mod request;
pub mod session;
pub mod sql;
mod sql_nodes;
pub mod sql_provider;
mod sql_read;
mod sql_values;

pub use capabilities::{CatalogCapability, QueryExecutor, RecordMutator, RecordReader};
pub use http_def::{
    HTTP_PROVIDER_FORMAT_VERSION, HttpAuthDef, HttpCapabilityName, HttpCatalogDef, HttpMethod,
    HttpProviderDef, HttpQueryDef, HttpReadDef,
};
pub use http_runtime::HttpProviderFactory;
pub use language::{CompletionKind, LanguageDescriptor, SQL_LANGUAGE, StatementSplitter};
pub use mongo_provider::{MONGO_LANGUAGE, MongoProviderFactory};
pub use odbc_provider::{
    OdbcAvailability, OdbcProviderFactory, build_connection_string, escape_odbc_value,
    probe_driver_manager,
};
pub use redis_provider::{REDIS_LANGUAGE, RedisProviderFactory};
pub use registry::{
    ConnectionConfig, ConnectionParams, Credentials, FormField, FormKind, ProviderCategory,
    ProviderDescriptor, ProviderFactory, ProviderId, ProviderRegistry, global_registry,
    list_providers, register_provider, unregister_provider,
};
pub use request::{
    Filter, MutationBatch, MutationOp, MutationResult, OutputColumn, Predicate, PredicateOp,
    QueryRequest, ReadRequest, SQL, SortKey, StatementResult,
};
pub use session::{CapabilitySet, SessionHandle};
pub use sql_nodes::meta;
pub use sql_provider::{
    builtin_sql_factory, connection_params, params_from_values, register_sql_providers,
    sql_data_source, sql_registry,
};
