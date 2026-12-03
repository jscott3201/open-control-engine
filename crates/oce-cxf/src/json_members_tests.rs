//! [`JsonMembers`] against the `BTreeMap<String, serde_json::Value>` it replaces (issue #875):
//! the same members in the same order for every input, written the same way, at a pointer a
//! holder; and an object that writes a key twice, which the map read as its last value, refused
//! (issues #898 and #899).

use std::collections::BTreeMap;

use serde_json::Value;

use super::JsonMembers;
use crate::dto::{CxfValue, IriRef, Node, TermAttr};
use crate::json_text::JsonText;
use crate::repeated_members::Place;

/// The map the DTO held before.
type Oracle = BTreeMap<String, Value>;

/// `input` read both ways: equal member for member, in `Debug` and as written; or both refused.
fn agree(input: &str) -> Option<JsonMembers> {
    let members = serde_json::from_str::<JsonMembers>(input);
    let oracle = serde_json::from_str::<Oracle>(input);
    let (members, oracle) = match (members, oracle) {
        (Ok(members), Ok(oracle)) => (members, oracle),
        (Err(_), Err(_)) => return None,
        (members, oracle) => panic!("{input}: {members:?} against {oracle:?}"),
    };
    assert_eq!(members.len(), oracle.len(), "{input}");
    assert_eq!(members.is_empty(), oracle.is_empty(), "{input}");
    assert!(
        members.keys().eq(oracle.keys().map(String::as_str)),
        "{input}"
    );
    for ((key, text), (oracle_key, value)) in members.iter().zip(&oracle) {
        assert_eq!(key, oracle_key, "{input}");
        assert_eq!(&text.to_value().expect("parses"), value, "{input}");
        assert_eq!(members.get(key), Some(text));
        assert!(members.contains_key(key));
    }
    assert_eq!(format!("{members:?}"), format!("{oracle:?}"), "{input}");
    assert_eq!(format!("{members:#?}"), format!("{oracle:#?}"), "{input}");
    assert_eq!(
        serde_json::to_string(&members).expect("writes"),
        serde_json::to_string(&oracle).expect("writes"),
        "{input}"
    );
    assert_eq!(
        serde_json::to_value(&members).expect("writes"),
        serde_json::to_value(&oracle).expect("writes"),
        "{input}"
    );
    assert_eq!(
        members.to_object().as_str(),
        serde_json::to_string(&oracle).expect("writes"),
        "{input}"
    );
    Some(members)
}

#[test]
fn members_read_as_the_map_read_them() {
    for input in [
        "{}",
        r#"{"a":1}"#,
        r#"{"b":1,"a":2}"#,
        r#"{"c":1,"b":2,"a":3}"#,
        r#"{"b":[1,{"z":1,"y":2}],"a":{"b":1,"a":2},"c":"last","":null}"#,
        r#"{"\u0061":1,"A":3,"aa":4,"a ":5," a":6}"#,
        "{\"a\u{200b}\":1,\"a\":2,\"\u{202e}\":3}",
        r#"{"@context":{"x":"urn:x"},"@index":"i","@type":["a"],"@id":1}"#,
        r#"{"é":1,"z":2,"\uffff":3,"\ud83d\ude00":4}"#,
        r#"{"a":1e2,"b":-0,"c":18446744073709551616,"d":"\u0041"}"#,
        // Refused by both.
        "[]",
        "1",
        "null",
        r#""a""#,
        r#"{"a":1"#,
        r#"{"a":}"#,
        r#"{"a":"\ud83d"}"#,
    ] {
        agree(input);
    }
    assert!(agree("{}").expect("reads").is_empty());
    assert_eq!(agree("[]"), None);
}

/// The error an object that writes `key` `count` times is refused with, before its position.
fn written_twice(key: &str, count: usize) -> String {
    format!(
        "an object writes the key `{key}` {count} times; an object may write a key once, and a \
         repeat would silently keep only one of the values"
    )
}

#[test]
fn a_key_written_twice_is_refused_wherever_it_is_written_where_the_map_kept_its_last_value() {
    // `(input, the key named, its count, the column the error is at, the value the map kept)`:
    // the first key written twice in key order is named, and the error is where the object
    // ends.
    for (input, key, count, column, kept) in [
        (r#"{"a":1,"a":2,"a":3}"#, "a", 3, 19, ("a", "3")),
        (
            r#"{"b":1,"a":2,"b":3,"c":4,"a":5,"b":6}"#,
            "a",
            2,
            37,
            ("a", "5"),
        ),
        // In ascending order already, but for the repeat at the end.
        (r#"{"a":1,"b":2,"c":3,"c":4}"#, "c", 2, 25, ("c", "4")),
        // One key under two spellings is one key.
        (r#"{"\u0061":1,"a":2}"#, "a", 2, 18, ("a", "2")),
        // A key at the top of a value nested in a member, and in a list.
        (r#"{"x":{"b":1,"b":2}}"#, "b", 2, 18, ("x", r#"{"b":2}"#)),
        (
            r#"{"x":[0,{"b":1,"b":2}]}"#,
            "b",
            2,
            21,
            ("x", r#"[0,{"b":2}]"#),
        ),
        (
            r#"{"b":[1,{"z":1,"y":2}],"a":{"b":1,"a":2},"b":"last","":null}"#,
            "b",
            2,
            60,
            ("b", r#""last""#),
        ),
    ] {
        let error = serde_json::from_str::<JsonMembers>(input).expect_err(input);
        assert_eq!(
            error.to_string(),
            format!("{} at line 1 column {column}", written_twice(key, count)),
            "{input}"
        );
        let oracle = serde_json::from_str::<Oracle>(input).expect("the map reads it");
        assert_eq!(
            serde_json::to_string(&oracle[kept.0]).expect("writes"),
            kept.1,
            "{input}"
        );
    }
}

#[test]
fn inserting_and_removing_agree_with_the_map() {
    // A fixed sequence of inserts and removes over a small key space, checked against the map
    // after every step.
    let mut members = JsonMembers::new();
    let mut oracle = Oracle::new();
    let mut state: u64 = 875;
    for step in 0..2_000 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let key = format!("k{}", (state >> 40) % 12);
        if (state >> 33).is_multiple_of(3) {
            assert_eq!(
                members
                    .remove(&key)
                    .map(|text| text.to_value().expect("parses")),
                oracle.remove(&key),
                "step {step}"
            );
        } else {
            let value = Value::from(step);
            let text = JsonText::from_value(&value).expect("shallow");
            assert_eq!(
                members
                    .insert(&key, text)
                    .map(|text| text.to_value().expect("parses")),
                oracle.insert(key, value),
                "step {step}"
            );
        }
        assert_eq!(format!("{members:?}"), format!("{oracle:?}"), "step {step}");
        assert_eq!(members.is_empty(), oracle.is_empty());
        // Emptied members are the members never filled: nothing is held.
        if oracle.is_empty() {
            assert_eq!(members, JsonMembers::new());
        }
    }
    let read: JsonMembers =
        serde_json::from_str(&serde_json::to_string(&oracle).expect("writes")).expect("reads");
    assert_eq!(read, members);
}

#[test]
fn members_written_with_a_key_twice_are_refused_at_the_first_such_key_in_key_order() {
    // Outside a parse, at the first key written twice; inside one the parse records every one
    // (`repeated_members_tests.rs`).
    let text = |value: i64| JsonText::from_value(&Value::from(value)).expect("shallow");
    let written = |pairs: &[(&str, i64)]| -> Vec<(Box<str>, JsonText)> {
        pairs
            .iter()
            .map(|(key, value)| (Box::from(*key), text(*value)))
            .collect()
    };
    let refused = JsonMembers::from_written::<serde_json::Error>(
        written(&[("b", 1), ("a", 2), ("b", 3), ("a", 4), ("c", 5)]),
        Place::Nested,
    )
    .expect_err("a and b are written twice");
    assert_eq!(refused.to_string(), written_twice("a", 2));
    let held = JsonMembers::from_written::<serde_json::Error>(
        written(&[("b", 1), ("a", 2), ("c", 5)]),
        Place::Nested,
    )
    .expect("each key once");
    assert_eq!(held.to_object().as_str(), r#"{"a":2,"b":1,"c":5}"#);
    assert_eq!(
        JsonMembers::from_written::<serde_json::Error>(Vec::new(), Place::Nested)
            .expect("no member"),
        JsonMembers::new()
    );
}

#[test]
fn retaining_keys_keeps_the_order_and_releases_an_emptied_list() {
    let mut members: JsonMembers = serde_json::from_str(r#"{"c":3,"a":1,"b":2}"#).expect("reads");
    members.retain_keys(|key| key != "b");
    assert_eq!(members.to_object().as_str(), r#"{"a":1,"c":3}"#);
    members.retain_keys(|_| false);
    assert_eq!(members, JsonMembers::new());
    let mut none = JsonMembers::new();
    none.retain_keys(|_| true);
    assert_eq!(none, JsonMembers::new());
}

#[test]
fn members_write_flattened_into_their_holder_as_the_map_wrote_them() {
    // Every holder with other keys, out of order, written back: the bytes `serde_json` writes
    // for the document read as a `Value`, with its object keys sorted (a `serde_json::Map` is a
    // `BTreeMap` in this build) and the DTO's own key order.
    let node: Node = serde_json::from_str(
        r#"{"z":[1, {"b":1,"a":2}],"@id":"urn:n","S231:hasInput":{"k":3,"@id":"urn:p","j":{"y":1,"x":2}},
            "S231:value":{"m":1.50,"@type":"t","@value":"1","l":"x"},
            "S231:unit":{"@id":"unit:K","@index":"i"},"S231:quantity":{"u":2,"@value":"q","@type":"t","t":1},
            "S231:displayUnit":{"b":[1e2],"a":{"d":1,"c":2}},"a":"last"}"#,
    )
    .expect("the node reads");
    assert_eq!(
        serde_json::to_string(&node).expect("writes"),
        concat!(
            r#"{"@id":"urn:n","S231:hasInput":{"@id":"urn:p","j":{"x":2,"y":1},"k":3},"#,
            r#""S231:value":{"@value":"1","@type":"t","l":"x","m":1.5},"#,
            r#""S231:unit":{"@id":"unit:K","@index":"i"},"#,
            r#""S231:quantity":{"@value":"q","@type":"t","t":1,"u":2},"#,
            r#""S231:displayUnit":{"a":{"c":2,"d":1},"b":[100.0]},"#,
            r#""a":"last","z":[1,{"a":2,"b":1}]}"#
        )
    );
    // And a holder with none writes none.
    let bare: IriRef = serde_json::from_str(r#"{"@id":"urn:p"}"#).expect("reads");
    assert_eq!(
        serde_json::to_string(&bare).expect("writes"),
        r#"{"@id":"urn:p"}"#
    );
}

#[test]
#[cfg(target_pointer_width = "64")]
fn members_cost_a_holder_one_pointer_and_nothing_when_there_are_none() {
    // Each was 24 bytes more as a `BTreeMap`: a reference 48, a typed literal and a term 72.
    assert_eq!(std::mem::size_of::<JsonMembers>(), 8);
    assert_eq!(std::mem::size_of::<IriRef>(), 32);
    assert_eq!(std::mem::size_of::<crate::dto::TypedLiteral>(), 56);
    assert_eq!(std::mem::size_of::<TermAttr>(), 56);
    assert_eq!(std::mem::size_of::<CxfValue>(), 32);
}
