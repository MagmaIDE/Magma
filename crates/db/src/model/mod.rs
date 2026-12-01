//! Provider-neutral data model: values, type descriptors, record sets, and
//! the catalog.

pub mod catalog;
pub mod datatype;
pub mod parse;
pub mod record;
pub mod value;
pub mod view;

pub use catalog::{
    CatalogNode, IndexInfo, NodeCapabilities, NodeClass, NodeId, NodeKind, NodeMetadata,
    RelationMeta, ResourceDescriptor,
};
pub use datatype::{DataType, StructField, TypeCategory};
pub use record::{
    ContinuationToken, FieldDescriptor, PageWindow, RecordIdentity, RecordRow, RecordSet,
};
pub use value::{CustomValue, DataValue, Obj};
pub use view::{
    DocumentTreeRow, ViewMode, flatten_document_tree, render_document_tree, render_hex_dump,
    render_kv, render_records_json, render_value_viewer,
};
