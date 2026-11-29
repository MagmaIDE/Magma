//! Provider-neutral data model: values, type descriptors, record sets, and
//! the catalog.

pub mod catalog;
pub mod datatype;
pub mod record;
pub mod value;

pub use catalog::{
    CatalogNode, IndexInfo, NodeCapabilities, NodeClass, NodeId, NodeKind, NodeMetadata,
    RelationMeta, ResourceDescriptor,
};
pub use datatype::{DataType, StructField, TypeCategory};
pub use record::{
    ContinuationToken, FieldDescriptor, PageWindow, RecordIdentity, RecordRow, RecordSet,
};
pub use value::{CustomValue, DataValue, Obj};
