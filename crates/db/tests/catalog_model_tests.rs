//! Catalog model tests: opaque node ids, node kinds and classes,
//! per-resource capabilities, metadata, and resource descriptors.

use db::model::{
    CatalogNode, DataType, FieldDescriptor, IndexInfo, NodeCapabilities, NodeClass, NodeId,
    NodeKind, NodeMetadata, RelationMeta, ResourceDescriptor, TypeCategory,
};

#[test]
fn node_ids_are_opaque_and_stable() {
    let a = NodeId::new("mongo://shop/orders/507f1f77");
    let b = NodeId::new(String::from("mongo://shop/orders/507f1f77"));
    assert_eq!(a, b);
    assert_eq!(a.as_str(), "mongo://shop/orders/507f1f77");
    assert_eq!(a.to_string(), "mongo://shop/orders/507f1f77");

    use std::collections::HashSet;
    let mut set = HashSet::new();
    set.insert(a.clone());
    assert!(set.contains(&b));
}

#[test]
fn node_kinds_map_to_display_classes() {
    assert_eq!(NodeKind::Schema.class(), NodeClass::Container);
    assert_eq!(NodeKind::Keyspace.class(), NodeClass::Container);
    assert_eq!(NodeKind::Collection.class(), NodeClass::Resource);
    assert_eq!(NodeKind::Bucket.class(), NodeClass::Resource);
    assert_eq!(NodeKind::Index.class(), NodeClass::Accessory);
    assert_eq!(
        NodeKind::Custom("replica-set".into()).class(),
        NodeClass::Custom
    );
    // Custom kinds stay comparable.
    assert_eq!(
        NodeKind::Custom("replica-set".into()),
        NodeKind::Custom("replica-set".into())
    );
}

#[test]
fn node_capabilities_refine_the_session_per_resource() {
    let base = NodeCapabilities::NONE;
    assert_eq!(base, NodeCapabilities::default());

    let table = base.expandable().readable().editable().inspectable();
    assert!(table.expandable && table.readable && table.editable && table.inspectable);

    // A view: readable structure, no edits.
    let view = base.expandable().readable().inspectable();
    assert!(!view.editable);
}

#[test]
fn nodes_carry_metadata() {
    let node = CatalogNode::new(
        "pg://db/public/users",
        NodeKind::Table,
        "users",
        NodeCapabilities::NONE.readable(),
    )
    .with_metadata(NodeMetadata::from_pairs([
        ("rows", "~1,204"),
        ("size", "8 MB"),
    ]));

    assert_eq!(node.label, "users");
    assert_eq!(node.metadata.get("rows"), Some("~1,204"));
    assert_eq!(node.metadata.get("missing"), None);
    assert_eq!(node.metadata.len(), 2);
    assert!(!node.metadata.is_empty());
    let pairs: Vec<(&str, &str)> = node.metadata.iter().collect();
    assert_eq!(pairs[0], ("rows", "~1,204"));
}

#[test]
fn descriptor_serves_fields_identity_and_sections() {
    let d = ResourceDescriptor::new("sqlite://main/users", NodeKind::Table)
        .with_fields(vec![
            FieldDescriptor::new(
                "id",
                DataType::new(TypeCategory::Integer, "INTEGER").not_null(),
            )
            .identity()
            .generated(),
            FieldDescriptor::new(
                "email",
                DataType::new(TypeCategory::Text, "TEXT").not_null(),
            ),
            FieldDescriptor::new("score", DataType::new(TypeCategory::Decimal, "NUMERIC")),
        ])
        .with_identity(vec!["id".to_string()])
        .with_attribute("engine", "InnoDB")
        .with_relation(RelationMeta {
            name: "orders_user_fk".into(),
            fields: vec!["id".into()],
            target: "public.orders".into(),
            target_fields: vec!["user_id".into()],
            target_node: Some(NodeId::new("/db/public/tables/orders")),
        })
        .with_index(IndexInfo {
            name: "email_idx".into(),
            unique: true,
            fields: vec!["email".into()],
        });

    assert_eq!(d.field("EMAIL").map(|f| f.name.as_str()), Some("email"));
    assert_eq!(d.field("missing"), None);
    let id_names: Vec<&str> = d.identity_fields().map(|f| f.name.as_str()).collect();
    assert_eq!(id_names, vec!["id"]);
    assert_eq!(
        d.identity_type("id").map(|t| t.category),
        Some(TypeCategory::Integer)
    );
    assert_eq!(d.relations.len(), 1);
    assert_eq!(d.relations[0].target, "public.orders");
    assert_eq!(d.indexes.len(), 1);
    assert!(d.indexes[0].unique);
    assert_eq!(
        d.attributes[0],
        ("engine".to_string(), "InnoDB".to_string())
    );
}

#[test]
fn empty_descriptor_is_a_valid_payload() {
    // Providers without structure (a Redis key) still get a descriptor.
    let d = ResourceDescriptor::new("redis://0/keys/session:42", NodeKind::Key);
    assert_eq!(d.fields.len(), 0);
    assert!(d.identity.is_empty());
    assert_eq!(d.field("anything"), None);
    assert_eq!(d.identity_fields().count(), 0);
}
