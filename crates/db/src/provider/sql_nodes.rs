//! Tree translation for the SQL adapter: engine `Child`s become catalog
//! nodes, and the node ids those nodes carry are engine tree keys
//! (`NodeRef::key` format).  Only this adapter parses them, so nothing
//! outside learns the path syntax.

use std::sync::Arc;

use super::sql_values::infer_category;
use crate::engine::{Child, FolderKind};
use crate::model::{
    CatalogNode, DataType, FieldDescriptor, NodeCapabilities, NodeKind, NodeMetadata,
};
use crate::{ColumnMeta, TableKind};

/// Metadata keys the SQL adapter emits on tree nodes.  Consumers treat
/// them as display facts, never as provider identity.
pub mod meta {
    pub const TYPE: &str = "type";
    pub const PRIMARY_KEY: &str = "primary-key";
    pub const UNIQUE: &str = "unique";
    pub const COLUMNS: &str = "columns";
    pub const REFERENCE: &str = "reference";
    /// The minted node id of a relation's referenced resource.
    pub const TARGET_NODE: &str = "target-node";
    pub const SIGNATURE: &str = "signature";
    pub const PROCEDURE: &str = "procedure";
}

/// One introspected child as a catalog node under `parent_key`.
pub(super) fn child_node(parent_key: &str, child: Child) -> Option<CatalogNode> {
    let leaf = NodeCapabilities::NONE;
    Some(match child {
        Child::Database { name, label } => CatalogNode::new(
            child_key(parent_key, &name),
            NodeKind::Database,
            if label.is_empty() { name } else { label },
            leaf.expandable(),
        ),
        Child::Schema { name } => CatalogNode::new(
            child_key(parent_key, &name),
            NodeKind::Schema,
            name,
            leaf.expandable(),
        ),
        Child::Folder { kind } => CatalogNode::new(
            child_key(parent_key, folder_segment(kind)),
            NodeKind::Group,
            folder_label(kind),
            leaf.expandable(),
        ),
        Child::Table { name, kind } => {
            let (kind, editable) = match kind {
                TableKind::Table => (NodeKind::Table, true),
                TableKind::View => (NodeKind::View, false),
                TableKind::MaterializedView => (NodeKind::MaterializedView, false),
            };
            let mut caps = leaf.expandable().readable().inspectable();
            if editable {
                caps = caps.editable();
            }
            CatalogNode::new(child_key(parent_key, &name), kind, name, caps)
        }
        Child::Column { meta } => {
            let mut metadata = vec![(meta::TYPE.to_string(), meta.data_type.clone())];
            if meta.primary_key {
                metadata.push((meta::PRIMARY_KEY.to_string(), "true".to_string()));
            }
            CatalogNode::new(
                child_key(parent_key, &format!("columns/{}", meta.name)),
                NodeKind::Custom(Arc::from("column")),
                meta.name,
                leaf,
            )
            .with_metadata(NodeMetadata::from_pairs(metadata))
        }
        Child::Index { meta } => {
            let mut metadata = vec![(meta::COLUMNS.to_string(), meta.columns.join(", "))];
            if meta.unique {
                metadata.push((meta::UNIQUE.to_string(), "true".to_string()));
            }
            CatalogNode::new(
                child_key(parent_key, &format!("indexes/{}", meta.name)),
                NodeKind::Index,
                meta.name,
                leaf,
            )
            .with_metadata(NodeMetadata::from_pairs(metadata))
        }
        Child::ForeignKey { meta } => {
            // Mint the referenced resource's node in the same id space:
            // "/db/schema/tables/users" + fk → its referenced table.
            let segments: Vec<&str> = parent_key.split('/').filter(|p| !p.is_empty()).collect();
            let db = segments.first().copied().unwrap_or("");
            let schema = if meta.ref_schema.is_empty() {
                segments.get(1).copied().unwrap_or("")
            } else {
                meta.ref_schema.as_str()
            };
            let target = format!("/{db}/{schema}/tables/{}", meta.ref_table);
            CatalogNode::new(
                child_key(parent_key, &format!("foreign-keys/{}", meta.name)),
                NodeKind::Custom(Arc::from("foreign-key")),
                meta.name,
                leaf,
            )
            .with_metadata(NodeMetadata::from_pairs([
                (meta::COLUMNS.to_string(), meta.columns.join(", ")),
                (
                    meta::REFERENCE.to_string(),
                    format!("{}.{}", meta.ref_schema, meta.ref_table),
                ),
                (meta::TARGET_NODE.to_string(), target),
            ]))
        }
        Child::Sequence { meta } => CatalogNode::new(
            child_key(parent_key, &meta.name),
            NodeKind::Sequence,
            meta.name,
            leaf,
        ),
        Child::Function { meta } => {
            let mut metadata = vec![(meta::SIGNATURE.to_string(), meta.signature.clone())];
            if meta.is_procedure {
                metadata.push((meta::PROCEDURE.to_string(), "true".to_string()));
            }
            CatalogNode::new(
                child_key(parent_key, &meta.name),
                NodeKind::Function,
                meta.name,
                leaf,
            )
            .with_metadata(NodeMetadata::from_pairs(metadata))
        }
    })
}

/// The column of a table detail as a record field.
pub(super) fn field_descriptor(c: &ColumnMeta) -> FieldDescriptor {
    let mut field = FieldDescriptor::new(
        c.name.clone(),
        DataType::new(infer_category(&c.data_type), c.data_type.clone()).nullable(c.nullable),
    );
    if c.primary_key {
        field = field.identity();
    }
    if c.auto_increment {
        field = field.generated();
    }
    if let Some(default) = &c.default {
        field = field.with_default(default.clone());
    }
    field
}

/// Append a child name to a parent key.  The root key already ends with
/// its separator; every other key needs one added.
fn child_key(parent_key: &str, name: &str) -> String {
    if parent_key == "/" {
        format!("/{name}")
    } else {
        format!("{parent_key}/{name}")
    }
}

fn folder_segment(kind: FolderKind) -> &'static str {
    match kind {
        FolderKind::Tables => "tables",
        FolderKind::Views => "views",
        FolderKind::Sequences => "sequences",
        FolderKind::Functions => "functions",
    }
}

fn folder_label(kind: FolderKind) -> &'static str {
    match kind {
        FolderKind::Tables => "Tables",
        FolderKind::Views => "Views",
        FolderKind::Sequences => "Sequences",
        FolderKind::Functions => "Functions",
    }
}
