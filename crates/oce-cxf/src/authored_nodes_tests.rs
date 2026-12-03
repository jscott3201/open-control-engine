//! [`AsWritten`] against the document's own bytes, and the scan of [`AuthoredGraph::read`] (issue
//! #890): the text written down gives a reader the tokens the document gave it, for hostile input
//! too, and only the values of the keys the caller names are written down.

use std::fmt;

use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};

use super::{AsWritten, AuthoredGraph};
use crate::json_text::tests::{Generator, INPUTS};

/// Records what a reader is handed, token by token: a string as its value, however it was
/// escaped and whether or not it was borrowed (no reader of this crate tells those apart), and a
/// number as its type and its bits.
struct Tokens<'a>(&'a mut Vec<String>);

impl<'de> DeserializeSeed<'de> for Tokens<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Tokens<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("any JSON value")
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<(), E> {
        self.0.push(format!("bool {value}"));
        Ok(())
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<(), E> {
        self.0.push(format!("i64 {value}"));
        Ok(())
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<(), E> {
        self.0.push(format!("u64 {value}"));
        Ok(())
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<(), E> {
        self.0.push(format!("f64 {:016x}", value.to_bits()));
        Ok(())
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<(), E> {
        self.0.push(format!("str {value:?}"));
        Ok(())
    }

    fn visit_unit<E: de::Error>(self) -> Result<(), E> {
        self.0.push("null".to_owned());
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        self.0.push("[".to_owned());
        while seq.next_element_seed(Tokens(self.0))?.is_some() {}
        self.0.push("]".to_owned());
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        self.0.push("{".to_owned());
        while let Some(key) = map.next_key::<String>()? {
            self.0.push(format!("key {key:?}"));
            map.next_value_seed(Tokens(self.0))?;
        }
        self.0.push("}".to_owned());
        Ok(())
    }
}

/// The tokens `serde_json` hands a reader of `input`, or its error.
fn tokens(input: &[u8]) -> Result<Vec<String>, serde_json::Error> {
    let mut deserializer = serde_json::Deserializer::from_slice(input);
    let mut read = Vec::new();
    Tokens(&mut read).deserialize(&mut deserializer)?;
    deserializer.end()?;
    Ok(read)
}

/// `input` as written ([`AsWritten`]), or the error `serde_json` reads it with.
fn as_written(input: &[u8]) -> Result<String, serde_json::Error> {
    let mut deserializer = serde_json::Deserializer::from_slice(input);
    let mut text = Vec::new();
    AsWritten(&mut text).deserialize(&mut deserializer)?;
    deserializer.end()?;
    Ok(String::from_utf8(text).expect("the text is UTF-8"))
}

/// The text written down for `input` hands a reader the tokens `input` does, or both refuse
/// `input` alike.
fn agree(input: &[u8]) -> Option<String> {
    match (as_written(input), tokens(input)) {
        (Ok(text), Ok(read)) => {
            let again = tokens(text.as_bytes()).expect("the text written down reads");
            assert_eq!(again, read, "{}", String::from_utf8_lossy(input));
            // And writing it down again changes nothing.
            assert_eq!(as_written(text.as_bytes()).expect("reads"), text);
            Some(text)
        }
        (Err(written), Err(read)) => {
            assert_eq!(
                written.classify(),
                read.classify(),
                "{}: `{written}` against `{read}`",
                String::from_utf8_lossy(input)
            );
            None
        }
        (written, read) => panic!(
            "{}: {written:?} against {read:?}",
            String::from_utf8_lossy(input)
        ),
    }
}

#[test]
fn the_text_written_down_hands_a_reader_the_documents_own_tokens() {
    for input in INPUTS {
        agree(input.as_bytes());
    }
    agree(b"\"\xff\"");
    agree(b"{\"\xc3\x28\":1}");
    // The pinned spellings: members in the order written and each repeat kept, where the
    // canonical text a `JsonText` holds sorts them and refuses a repeat (issues #898 and #899).
    for (input, text) in [
        (r#"{"b":1,"a":2}"#, r#"{"b":1,"a":2}"#),
        (
            r#"{"a":1,"b":2,"a":3,"b":4,"a":5}"#,
            r#"{"a":1,"b":2,"a":3,"b":4,"a":5}"#,
        ),
        (r#"{"a":1,"a":2}"#, r#"{"a":1,"a":2}"#),
        (
            r#"{ "@value" : "K" , "@value" : "degC" , "@type" : "t" }"#,
            r#"{"@value":"K","@value":"degC","@type":"t"}"#,
        ),
        (
            r#" [ 1e2 , 1.50 , -0 , "A" , 18446744073709551616 ] "#,
            r#"[100.0,1.5,-0.0,"A",1.8446744073709552e+19]"#,
        ),
        (
            r#"[{"@id":"a","@id":"b"},[{"@value":"1","@value":"2"}]]"#,
            r#"[{"@id":"a","@id":"b"},[{"@value":"1","@value":"2"}]]"#,
        ),
    ] {
        assert_eq!(agree(input.as_bytes()).as_deref(), Some(text), "{input}");
    }
}

#[test]
fn generated_values_written_down_hand_a_reader_their_own_tokens() {
    let mut generator = Generator(890);
    let mut repeated = 0;
    for _ in 0..4_000 {
        let mut input = String::new();
        generator.value(5, &mut input);
        agree(input.as_bytes()).expect("generated text is JSON");
        // A text that keeps a repeated key, which the canonical text refuses.
        if let Err(error) = serde_json::from_str::<crate::JsonText>(&input) {
            assert!(
                error.to_string().starts_with("an object writes the key `"),
                "{input}: {error}"
            );
            repeated += 1;
        }
    }
    // [measured: 365 of the 4,000]
    assert!(repeated > 300, "{repeated}");
}

#[test]
fn a_value_written_down_nests_as_deep_as_the_document_and_no_deeper() {
    for (open, close) in [("[", "]"), (r#"{"a":"#, "}")] {
        for depth in [1, 126, 127, 128, 1_000] {
            let input = format!("{}0{}", open.repeat(depth), close.repeat(depth));
            assert_eq!(agree(input.as_bytes()).is_some(), depth <= 127, "{depth}");
        }
    }
}

/// [`AuthoredGraph::read`] of `document`, writing down the values of the keys in `named`.
fn scan(document: &str, named: &[&str]) -> Option<AuthoredGraph> {
    AuthoredGraph::read(document.as_bytes(), &|key| named.contains(&key))
}

#[test]
fn the_scan_keeps_every_key_and_writes_down_only_the_named_values() {
    let document = concat!(
        r#"{"@context":{"x":"urn:x#"},"other":[1,{"a":1,"a":2}],"@graph":["#,
        r#"{"@id":"n0","k":{"b":1,"a":2,"b":3},"x:k":0,"k":[1]},"#,
        r#"{"@id":"n1","skipped":{"@value":"1","@value":"2"}},"#,
        r#"{"@id":"n2","k":{"@value":"K","@value":"degC"}}"#,
        r#"]}"#,
    );
    let graph = scan(document, &["k"]).expect("the document scans");
    assert_eq!(graph.keys(0), ["@id", "k", "x:k", "k"]);
    assert_eq!(graph.keys(1), ["@id", "skipped"]);
    assert_eq!(graph.keys(2), ["@id", "k"]);
    assert!(graph.keys(3).is_empty());
    // Only `k` is written down, as written; a node's key written twice is refused before its
    // value is asked for, and the first is the one found.
    assert_eq!(graph.value(0, "k"), Some(r#"{"b":1,"a":2,"b":3}"#));
    assert_eq!(graph.value(0, "x:k"), None);
    assert_eq!(graph.value(1, "skipped"), None);
    assert_eq!(
        graph.value(2, "k"),
        Some(r#"{"@value":"K","@value":"degC"}"#)
    );
    assert_eq!(graph.value(3, "k"), None);
    assert_eq!(graph.values.len(), 3);
    // Naming nothing writes nothing down.
    let none = scan(document, &[]).expect("the document scans");
    assert!(none.values.is_empty());
    assert_eq!(none.keys(0), graph.keys(0));
}

#[test]
fn a_document_the_parse_refuses_is_not_scanned() {
    for document in [
        "",
        "[]",
        r#"{"@context":{}}"#,
        r#"{"@graph":{}}"#,
        r#"{"@graph":[1]}"#,
        r#"{"@graph":[],"@graph":[]}"#,
        r#"{"@graph":[{"k":1e400}]}"#,
        r#"{"@graph":[]} []"#,
    ] {
        assert!(scan(document, &["k"]).is_none(), "{document}");
    }
    // A value the scan skips is checked for its syntax alone, as before it wrote anything down.
    assert!(scan(r#"{"@graph":[{"j":1e400}]}"#, &["k"]).is_some());
}
