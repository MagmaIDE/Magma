//! Universal data model tests: nesting, type preservation, binary values,
//! identities, pagination surfaces, and the JSON export mapping.

use db::model::{
    ContinuationToken, DataType, DataValue, FieldDescriptor, Obj, PageWindow, RecordIdentity,
    RecordRow, RecordSet, StructField, TypeCategory,
};
use rust_decimal::Decimal;

fn naive(secs: i64) -> chrono::NaiveDateTime {
    chrono::DateTime::from_timestamp(secs, 0)
        .unwrap()
        .naive_utc()
}

fn aware(secs: i64) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::from_timestamp(secs, 0).unwrap()
}

#[test]
fn nested_values_preserve_type_and_order() {
    let inner = DataValue::object(Obj::from_pairs([
        ("name".into(), DataValue::text("ada")),
        ("count".into(), DataValue::Int(3)),
    ]));
    let doc = DataValue::object(Obj::from_pairs([
        ("zeta".into(), DataValue::Int(1)),
        (
            "alpha".into(),
            DataValue::array([DataValue::Int(1), DataValue::Null, inner]),
        ),
        ("blob".into(), DataValue::blob(vec![0, 1, 2])),
    ]));

    let DataValue::Object(obj) = &doc else {
        panic!("object expected");
    };
    // Insertion order survives: zeta first, alpha second.
    let keys: Vec<&str> = obj.iter().map(|(k, _)| k).collect();
    assert_eq!(keys, vec!["zeta", "alpha", "blob"]);
    assert_eq!(obj.get("alpha").map(DataValue::kind), Some("array"));
    assert_eq!(obj.get("blob").map(DataValue::kind), Some("blob"));
    assert_eq!(obj.get("missing"), None);

    let DataValue::Array(items) = obj.get("alpha").unwrap() else {
        panic!("array expected");
    };
    assert_eq!(items[1], DataValue::Null);
    assert_eq!(items[2].kind(), "object");

    assert_eq!(
        doc.render(),
        r#"{"zeta":1,"alpha":[1,null,{"name":"ada","count":3}],"blob":{"$binary":"000102"}}"#
    );
}

#[test]
fn unsigned_integers_stay_unsigned() {
    let v = DataValue::UInt(u64::MAX);
    assert_eq!(v.render(), "18446744073709551615");
    assert_ne!(v, DataValue::Int(-1));
    assert_eq!(v.to_json(), serde_json::json!(u64::MAX));
}

#[test]
fn text_render_truncates_but_full_text_does_not() {
    let long: String = "x".repeat(300);
    let v = DataValue::text(long.clone());
    assert_eq!(v.render().chars().count(), 257);
    assert!(v.render().ends_with('…'));
    assert_eq!(v.full_text(), long);
}

#[test]
fn blob_renders_as_size_marker() {
    let v = DataValue::blob(vec![0xff; 10]);
    assert_eq!(v.render(), "<blob 10 bytes>");
    assert_eq!(v.kind(), "blob");
}

#[test]
fn json_round_trips_binary_and_custom() {
    let blob = DataValue::blob(vec![0x00, 0xde, 0xad, 0xbe, 0xef]);
    let blob_back = DataValue::from_json(&blob.to_json());
    assert_eq!(blob_back, blob);

    let custom = DataValue::custom("mongo", "decimal128", vec![1, 2, 3, 4]);
    let json = custom.to_json();
    assert_eq!(json["$custom"]["tag"], "decimal128");
    assert_eq!(DataValue::from_json(&json), custom);

    // Unparseable $binary payloads degrade to a plain object, not a panic.
    let bad = serde_json::json!({ "$binary": "zz" });
    assert!(!matches!(DataValue::from_json(&bad), DataValue::Blob(_)));
}

#[test]
fn json_export_maps_temporals_and_decimals_exactly() {
    let dec = DataValue::Decimal(Decimal::new(150, 2));
    assert_eq!(dec.to_json(), serde_json::json!("1.50"));
    assert_eq!(dec.render(), "1.50");

    let naive = DataValue::NaiveDateTime(naive(1_704_096_000));
    assert_eq!(naive.to_json(), serde_json::json!("2024-01-01T08:00:00"));
    assert_eq!(naive.render(), "2024-01-01 08:00:00");

    let aware = DataValue::DateTime(aware(1_704_096_000));
    assert_eq!(
        aware.to_json(),
        serde_json::json!("2024-01-01T08:00:00+00:00")
    );
    assert_eq!(aware.render(), "2024-01-01 08:00:00");
    assert_eq!(aware.full_text(), "2024-01-01T08:00:00+00:00");

    let uuid = DataValue::Uuid("67e55044-10b1-426f-9247-bb680e5fe0c8".parse().unwrap());
    assert_eq!(
        uuid.to_json(),
        serde_json::json!("67e55044-10b1-426f-9247-bb680e5fe0c8")
    );
    assert_eq!(uuid.kind(), "uuid");
}

#[test]
fn json_variant_is_distinct_from_object() {
    let as_json = DataValue::json(serde_json::json!({ "a": 1 }));
    let as_object = DataValue::object(Obj::from_pairs([("a".into(), DataValue::Int(1))]));
    assert_ne!(as_json, as_object);
    assert_eq!(as_json.kind(), "json");
    assert_eq!(as_object.kind(), "object");
}

#[test]
fn floats_keep_nan_semantics() {
    assert_ne!(DataValue::Float(f64::NAN), DataValue::Float(f64::NAN));
    assert_eq!(
        DataValue::Float(f64::NAN).to_json(),
        serde_json::Value::Null
    );
}

#[test]
fn parse_guess_matches_grid_editing_behavior() {
    assert_eq!(DataValue::parse_guess(" null "), DataValue::Null);
    assert_eq!(DataValue::parse_guess("TRUE"), DataValue::Bool(true));
    assert_eq!(DataValue::parse_guess("-42"), DataValue::Int(-42));
    assert_eq!(DataValue::parse_guess("3.5"), DataValue::Float(3.5));
    // Beyond i64 stays exact as UInt.
    assert_eq!(
        DataValue::parse_guess("18446744073709551615"),
        DataValue::UInt(u64::MAX)
    );
    // A text cell that merely looks like a keyword stays text at the model
    // level; typed parsing is DataType-directed and comes later.
    assert_eq!(
        DataValue::parse_guess("null-ish"),
        DataValue::text("null-ish")
    );
}

#[test]
fn identity_supports_composite_and_single_parts() {
    let pk = RecordIdentity::from_parts([
        ("tenant".to_string(), DataValue::Int(7)),
        ("user".to_string(), DataValue::text("ada")),
    ]);
    assert_eq!(pk.len(), 2);
    assert_eq!(pk.get("tenant"), Some(&DataValue::Int(7)));
    assert_eq!(pk.get("user"), Some(&DataValue::text("ada")));
    assert_eq!(pk.get("missing"), None);

    let id = RecordIdentity::single("_id", DataValue::text("507f1f77bcf86cd799439011"));
    assert_eq!(
        id.get("_id"),
        Some(&DataValue::text("507f1f77bcf86cd799439011"))
    );

    assert!(RecordIdentity::default().is_empty());
}

#[test]
fn record_set_serves_rectangular_and_identified_rows() {
    let fields: std::sync::Arc<[FieldDescriptor]> = std::sync::Arc::from(vec![
        FieldDescriptor::new(
            "id",
            DataType::new(TypeCategory::Integer, "int8").not_null(),
        )
        .identity()
        .generated(),
        FieldDescriptor::new("Name", DataType::new(TypeCategory::Text, "text")),
    ]);
    let mut set = RecordSet::rectangular(
        fields.clone(),
        vec![vec![DataValue::Int(1), DataValue::text("a")]],
    );
    assert_eq!(set.row_count(), 1);
    assert_eq!(set.column_count(), 2);
    // Case-insensitive lookup: providers disagree on case, the grid should not care.
    assert_eq!(set.field_index("name"), Some(1));
    assert_eq!(set.field_index("nope"), None);
    assert!(set.fields[0].identity);
    assert!(set.fields[0].generated);

    set.rows.push(RecordRow::with_identity(
        RecordIdentity::single("id", DataValue::Int(2)),
        vec![DataValue::Int(2), DataValue::text("b")],
    ));
    assert_eq!(
        set.rows[1].identity.as_ref().and_then(|i| i.get("id")),
        Some(&DataValue::Int(2))
    );
}

#[test]
fn page_window_and_continuation_round_trip() {
    let window = PageWindow { start: 400 };
    assert_eq!(window.end(200), 600);

    let token = ContinuationToken::new("cursor:eyJsaW1pdCI6MjAwfQ");
    assert_eq!(token.as_str(), "cursor:eyJsaW1pdCI6MjAwfQ");
    assert_eq!(token.to_string(), "cursor:eyJsaW1pdCI6MjAwfQ");
    assert_eq!(
        token,
        ContinuationToken::new("cursor:eyJsaW1pdCI6MjAwfQ".to_string())
    );
}

#[test]
fn type_descriptor_carries_native_and_structure() {
    let t = DataType::new(TypeCategory::Decimal, "numeric(10,2)")
        .not_null()
        .with_precision(10, Some(2));
    assert_eq!(t.native, "numeric(10,2)");
    assert_eq!(t.precision, Some(10));
    assert_eq!(t.scale, Some(2));
    assert!(!t.nullable);

    let doc = DataType::new(TypeCategory::Struct, "object").struct_of(vec![
        StructField {
            name: "street".into(),
            data_type: DataType::new(TypeCategory::Text, "string"),
        },
        StructField {
            name: "tags".into(),
            data_type: DataType::new(TypeCategory::Array, "array")
                .array_of(DataType::new(TypeCategory::Text, "string")),
        },
    ]);
    let fields = doc.fields.unwrap();
    assert_eq!(fields.len(), 2);
    assert_eq!(
        fields[1].data_type.element.as_ref().map(|e| e.category),
        Some(TypeCategory::Text)
    );
}

#[test]
fn every_variant_has_a_kind() {
    let values = vec![
        DataValue::Null,
        DataValue::Bool(true),
        DataValue::Int(1),
        DataValue::UInt(1),
        DataValue::Float(1.0),
        DataValue::Decimal(Decimal::ONE),
        DataValue::text("s"),
        DataValue::blob(vec![1]),
        DataValue::Date(chrono::NaiveDate::from_ymd_opt(2024, 1, 1).unwrap()),
        DataValue::Time(chrono::NaiveTime::from_hms_opt(1, 2, 3).unwrap()),
        DataValue::NaiveDateTime(naive(0)),
        DataValue::DateTime(aware(0)),
        DataValue::Uuid(uuid::Uuid::nil()),
        DataValue::array([DataValue::Int(1)]),
        DataValue::object(Obj::new()),
        DataValue::json(serde_json::Value::Null),
        DataValue::custom("x", "t", vec![]),
    ];
    let kinds: Vec<&str> = values.iter().map(DataValue::kind).collect();
    assert_eq!(
        kinds,
        vec![
            "null", "bool", "number", "number", "number", "number", "text", "blob", "date", "time",
            "datetime", "datetime", "uuid", "array", "object", "json", "custom",
        ]
    );
    for v in &values {
        assert!(!v.render().is_empty());
    }
}

#[test]
fn lossless_variants_round_trip_through_json() {
    // These carry everything through the JSON mapping.
    let lossless = vec![
        DataValue::Null,
        DataValue::Bool(true),
        DataValue::Int(-5),
        DataValue::UInt(u64::MAX),
        DataValue::Float(1.5),
        DataValue::text("s"),
        DataValue::blob(vec![1, 2]),
        DataValue::array([DataValue::Int(1), DataValue::Null]),
        DataValue::object(Obj::from_pairs([("a".into(), DataValue::Int(1))])),
        DataValue::custom("x", "t", vec![9]),
    ];
    for v in &lossless {
        assert_eq!(DataValue::from_json(&v.to_json()), *v);
    }
    // JSON numbers carry no signedness: a small UInt maps back as Int.
    // Only values beyond i64 stay unsigned.
    assert_eq!(
        DataValue::from_json(&DataValue::UInt(5).to_json()),
        DataValue::Int(5)
    );
    // Temporals, decimals, UUIDs, and raw JSON go out as strings/scalars by
    // design: JSON has no exact carrier, and from_json never guesses types.
    assert_ne!(
        DataValue::from_json(&DataValue::Uuid(uuid::Uuid::nil()).to_json()),
        DataValue::Uuid(uuid::Uuid::nil())
    );
}

#[test]
fn object_render_preserves_document_order() {
    // to_json canonicalizes key order (serde_json map); the display form
    // must not.
    let doc = DataValue::object(Obj::from_pairs([
        ("zeta".into(), DataValue::Int(1)),
        (
            "alpha".into(),
            DataValue::object(Obj::from_pairs([
                ("y".into(), DataValue::Int(2)),
                ("b".into(), DataValue::Int(3)),
            ])),
        ),
    ]));
    assert_eq!(doc.render(), r#"{"zeta":1,"alpha":{"y":2,"b":3}}"#);
    assert_eq!(doc.full_text(), doc.render());
}
