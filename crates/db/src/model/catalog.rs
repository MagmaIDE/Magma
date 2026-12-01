//! Provider-neutral catalog: the nodes a provider minted, opaque to the
//! kernel and UI.  Only the provider that created a [`NodeId`] interprets
//! it; everyone else carries it verbatim, so Mongo collections, Redis
//! keys, and Elasticsearch indices need no relational vocabulary.

use std::sync::Arc;

use super::datatype::DataType;
use super::record::FieldDescriptor;

/// Opaque resource address minted by its provider.  Stable across
/// refreshes whenever the provider can guarantee it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NodeId(Arc<str>);

impl NodeId {
    pub fn new(id: impl Into<Arc<str>>) -> Self {
        NodeId(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for NodeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for NodeId {
    fn from(s: &str) -> Self {
        NodeId::new(s)
    }
}

impl From<String> for NodeId {
    fn from(s: String) -> Self {
        NodeId::new(s)
    }
}

/// What a catalog node is.  `Group` covers provider-defined grouping
/// folders (the SQL "Tables"/"Views" folders become plain groups);
/// `Custom` carries kinds no builtin variant names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NodeKind {
    Database,
    Namespace,
    Schema,
    Table,
    View,
    MaterializedView,
    Collection,
    Index,
    Function,
    Sequence,
    Keyspace,
    Key,
    Bucket,
    Stream,
    Graph,
    Group,
    Custom(Arc<str>),
}

impl NodeKind {
    /// Coarse display class for tree styling: containers, data resources,
    /// and leaves.  The UI derives icons and colors from this, never from
    /// provider identities.
    pub fn class(&self) -> NodeClass {
        match self {
            NodeKind::Database
            | NodeKind::Namespace
            | NodeKind::Schema
            | NodeKind::Keyspace
            | NodeKind::Group => NodeClass::Container,
            NodeKind::Table
            | NodeKind::View
            | NodeKind::MaterializedView
            | NodeKind::Collection
            | NodeKind::Key
            | NodeKind::Bucket
            | NodeKind::Stream
            | NodeKind::Graph => NodeClass::Resource,
            NodeKind::Index | NodeKind::Function | NodeKind::Sequence => NodeClass::Accessory,
            NodeKind::Custom(_) => NodeClass::Custom,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeClass {
    Container,
    Resource,
    Accessory,
    Custom,
}

/// What may be done with one node — the per-resource refinement of the
/// session-level capabilities.  A view inside an editable provider is
/// readable but not editable; a keyspace may be expandable but not
/// readable.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NodeCapabilities {
    /// The provider can enumerate children of this node.
    pub expandable: bool,
    /// The RecordReader capability can fetch records from this node.
    pub readable: bool,
    /// The RecordMutator capability can insert/update/delete here.
    pub editable: bool,
    /// The provider can produce a ResourceDescriptor for this node
    /// (the structure view's data source).
    pub inspectable: bool,
}

impl NodeCapabilities {
    pub const NONE: NodeCapabilities = NodeCapabilities {
        expandable: false,
        readable: false,
        editable: false,
        inspectable: false,
    };

    pub fn expandable(mut self) -> Self {
        self.expandable = true;
        self
    }

    pub fn readable(mut self) -> Self {
        self.readable = true;
        self
    }

    pub fn editable(mut self) -> Self {
        self.editable = true;
        self
    }

    pub fn inspectable(mut self) -> Self {
        self.inspectable = true;
        self
    }
}

/// Free-form node facts for the tree (type strings, row estimates, icons
/// hints).  Ordered; small.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NodeMetadata {
    entries: Vec<(String, String)>,
}

impl NodeMetadata {
    pub fn new() -> Self {
        NodeMetadata {
            entries: Vec::new(),
        }
    }

    pub fn from_pairs<I: IntoIterator<Item = (impl Into<String>, impl Into<String>)>>(
        entries: I,
    ) -> Self {
        NodeMetadata {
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

/// One entry of the lazily-expanded catalog tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogNode {
    pub id: NodeId,
    pub kind: NodeKind,
    pub label: String,
    pub metadata: NodeMetadata,
    pub capabilities: NodeCapabilities,
}

impl CatalogNode {
    pub fn new(
        id: impl Into<NodeId>,
        kind: NodeKind,
        label: impl Into<String>,
        capabilities: NodeCapabilities,
    ) -> Self {
        CatalogNode {
            id: id.into(),
            kind,
            label: label.into(),
            metadata: NodeMetadata::new(),
            capabilities,
        }
    }

    pub fn with_metadata(mut self, metadata: NodeMetadata) -> Self {
        self.metadata = metadata;
        self
    }
}

/// A cross-reference from one resource to another: relational foreign keys
/// today, document references and graph edges later.  `target` is a
/// display string; `target_node` is the minted node the reader can fetch
/// when the provider can address it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationMeta {
    pub name: String,
    pub fields: Vec<String>,
    pub target: String,
    pub target_fields: Vec<String>,
    pub target_node: Option<NodeId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexInfo {
    pub name: String,
    pub unique: bool,
    pub fields: Vec<String>,
}

/// Detail payload for one node — the structure view's data source.
/// Providers fill the sections that apply and leave the rest empty.
#[derive(Debug, Clone, PartialEq)]
pub struct ResourceDescriptor {
    pub node: NodeId,
    pub kind: NodeKind,
    pub fields: Arc<[FieldDescriptor]>,
    /// Names of the fields that constitute record identity (empty when the
    /// resource has none).
    pub identity: Vec<String>,
    /// Provider-specific facts that fit no other section (TTL, encoding,
    /// engine, storage parameters).
    pub attributes: Vec<(String, String)>,
    pub relations: Vec<RelationMeta>,
    pub indexes: Vec<IndexInfo>,
}

impl ResourceDescriptor {
    pub fn new(node: impl Into<NodeId>, kind: NodeKind) -> Self {
        ResourceDescriptor {
            node: node.into(),
            kind,
            fields: Arc::from(Vec::new()),
            identity: Vec::new(),
            attributes: Vec::new(),
            relations: Vec::new(),
            indexes: Vec::new(),
        }
    }

    pub fn with_fields(mut self, fields: Vec<FieldDescriptor>) -> Self {
        self.fields = Arc::from(fields);
        self
    }

    pub fn with_identity(mut self, identity: Vec<String>) -> Self {
        self.identity = identity;
        self
    }

    pub fn with_attribute(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.attributes.push((key.into(), value.into()));
        self
    }

    pub fn with_relation(mut self, relation: RelationMeta) -> Self {
        self.relations.push(relation);
        self
    }

    pub fn with_index(mut self, index: IndexInfo) -> Self {
        self.indexes.push(index);
        self
    }

    /// Case-insensitive field lookup; an empty name matches nothing.
    pub fn field(&self, name: &str) -> Option<&FieldDescriptor> {
        self.fields
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(name))
    }

    /// Which field descriptors carry record identity.
    pub fn identity_fields(&self) -> impl Iterator<Item = &FieldDescriptor> {
        self.fields.iter().filter(|f| f.identity)
    }

    /// The type of one identity-bearing field, for typed identity rendering.
    pub fn identity_type(&self, name: &str) -> Option<&DataType> {
        self.field(name).map(|f| &f.data_type)
    }
}
