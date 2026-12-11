//! Pin the store's existing serde forms against literal JSON, including struct field order.

use oce_store::*;
use serde::{Serialize, de::DeserializeOwned};

fn assert_shape<T: Serialize + DeserializeOwned>(value: T, expected: &str) {
    assert_eq!(serde_json::to_string(&value).unwrap(), expected);
    let decoded: T = serde_json::from_str(expected).unwrap();
    assert_eq!(serde_json::to_string(&decoded).unwrap(), expected);
}

#[test]
fn stored_records_keep_field_order_names_and_payload_representation() {
    let key = DomainKey::new("ahu");
    assert_shape(
        PointSample::new(OcValue::Int(-1), PointStatus::Stale, 42),
        r#"{"value":{"Int":-1},"status":"Stale","at_unix_nanos":42}"#,
    );
    assert_shape(
        EquipmentDto::new(key.clone()),
        r#"{"key":"ahu","subtype":null,"tags_json":"{}","embedding":null}"#,
    );
    assert_shape(
        EquipmentDto::new(key.clone())
            .with_subtype("AHU")
            .with_tags_json(r#"{"ahu":true}"#)
            .with_embedding(vec![0.5]),
        r#"{"key":"ahu","subtype":"AHU","tags_json":"{\"ahu\":true}","embedding":[0.5]}"#,
    );
    assert_shape(
        RelationDto::new(key.clone(), DomainKey::new("sat"), RelationKind::HasPoint),
        r#"{"src":"ahu","dst":"sat","kind":"HasPoint"}"#,
    );
    let payload = SemanticPayloadDto::new(key, "Brick", "text/turtle", "raw\n");
    assert_shape(
        payload.clone(),
        r#"{"subject":"ahu","language":"Brick","mime":"text/turtle","version":null,"payload":"raw\n"}"#,
    );
    assert_shape(
        payload.with_version("1.3"),
        r#"{"subject":"ahu","language":"Brick","mime":"text/turtle","version":"1.3","payload":"raw\n"}"#,
    );
}

#[test]
fn missing_timestamp_does_not_invent_a_sample_time() {
    let missing_time = r#"{"value":{"Int":-1},"status":"Stale"}"#;
    let err = serde_json::from_str::<PointSample>(missing_time).unwrap_err();
    assert!(err.to_string().contains("missing field `at_unix_nanos`"));
}

#[test]
fn missing_equipment_tags_do_not_replace_tags_with_an_empty_object() {
    let missing_tags = r#"{"key":"ahu","subtype":null,"embedding":null}"#;
    let err = serde_json::from_str::<EquipmentDto>(missing_tags).unwrap_err();
    assert!(err.to_string().contains("missing field `tags_json`"));
}

#[test]
fn stored_vocabularies_keep_their_tags_and_unknown_quality_is_not_ok() {
    let elements = [
        ElementKind::BlockClass,
        ElementKind::CdlBlock,
        ElementKind::Point,
        ElementKind::Equipment,
        ElementKind::Zone,
        ElementKind::Package,
    ];
    assert_shape(
        elements,
        r#"["BlockClass","CdlBlock","Point","Equipment","Zone","Package"]"#,
    );
    let statuses = [
        PointStatus::Ok,
        PointStatus::Stale,
        PointStatus::Override,
        PointStatus::Fault,
        PointStatus::Uninitialized,
    ];
    assert_shape(
        statuses,
        r#"["Ok","Stale","Override","Fault","Uninitialized"]"#,
    );
    assert!(
        serde_json::from_str::<PointSample>(
            r#"{"value":{"Int":0},"status":"FutureQuality","at_unix_nanos":0}"#
        )
        .is_err()
    );
    let relations = [
        RelationKind::HasPoint,
        RelationKind::Exposes,
        RelationKind::Controls,
        RelationKind::Contains,
        RelationKind::Feeds,
        RelationKind::ConnectedTo,
    ];
    assert_shape(
        relations,
        r#"["HasPoint","Exposes","Controls","Contains","Feeds","ConnectedTo"]"#,
    );
    assert_shape(
        [Durability::Critical, Durability::Telemetry],
        r#"["Critical","Telemetry"]"#,
    );
}
