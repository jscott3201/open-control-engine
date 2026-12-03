//! [`JsonText`] against `serde_json::Value`, the form it replaces (issue #875): the text the
//! reader writes token by token is what `serde_json` writes for the value the same input parses
//! as, for hostile input too, and an input one refuses the other refuses.

use serde_json::Value;

use super::JsonText;

/// The text the reader holds for `input`, and what `serde_json` writes for the `Value` it parses
/// as: equal, or both refusals.
fn agree(input: &[u8]) -> Option<String> {
    let text = serde_json::from_slice::<JsonText>(input);
    let value = serde_json::from_slice::<Value>(input);
    match (text, value) {
        (Ok(text), Ok(value)) => {
            let written = serde_json::to_string(&value).expect("a value writes");
            assert_eq!(text.as_str(), written, "{}", String::from_utf8_lossy(input));
            Some(written)
        }
        (Err(text), Err(value)) => {
            assert_eq!(
                text.classify(),
                value.classify(),
                "{}: `{text}` against `{value}`",
                String::from_utf8_lossy(input)
            );
            None
        }
        (text, value) => panic!(
            "{}: {text:?} against {value:?}",
            String::from_utf8_lossy(input)
        ),
    }
}

/// Inputs chosen to differ between a reader that copies the document's text and one that writes
/// the parsed value: spacing, key order, repeated keys, escapes and number spellings.
pub(crate) const INPUTS: &[&str] = &[
    "null",
    "true",
    " false ",
    "0",
    "-0",
    "-0.0",
    "1.0",
    "1.50",
    "1e2",
    "1E+2",
    "1e-7",
    "0.1",
    "100000000000000000000",
    "1e400",
    "-1e400",
    "9223372036854775807",
    "9223372036854775808",
    "-9223372036854775808",
    "-9223372036854775809",
    "18446744073709551615",
    "18446744073709551616",
    "123456789012345678901234567890",
    "0.30000000000000004",
    "5e-324",
    "1.7976931348623157e308",
    "01",
    "1.",
    ".5",
    "+1",
    "NaN",
    "Infinity",
    r#""""#,
    r#""a\u0041\/\"\\\b\f\n\r\t""#,
    r#""\u0000\u001f\u007f""#,
    r#""\u2028\u2029\u200b\u202e\ufeff""#,
    "\"\u{200b}\u{202e}\u{feff}\"",
    r#""\ud83d\ude00""#,
    r#""\ud83d""#,
    r#""\ude00""#,
    r#""\ud83d\u0041""#,
    r#""\x41""#,
    "\"a\nb\"",
    "\"unterminated",
    "[]",
    "[ ]",
    "[1, 2 ,3]",
    "[1,]",
    "[,1]",
    "[[],{},[[]],[{}]]",
    "{}",
    "{ }",
    r#"{"b":1,"a":2}"#,
    r#"{"a":1,"a":2}"#,
    r#"{"a":1,"b":2,"a":3,"b":4,"a":5}"#,
    r#"{"a":{"z":1,"y":2,"z":3},"a":{"y":[{"q":1,"p":2}]}}"#,
    r#"{"a":1,"a":2}"#,
    r#"{"\u0061":1,"a":2}"#,
    r#"{"a":1,"\u0061":2}"#,
    r#"{"b":1,"\u0061":2}"#,
    r#"{"":1,"":{"":2}}"#,
    r#"{"é":1,"e":2,"z":3,"Z":4,"\uffff":5,"\ud83d\ude00":6}"#,
    "{\"a\u{200b}\":1,\"a\":2}",
    r#"{"a" : 1 , "b" : [ 1 , { "d" : 2 , "c" : 3 } ] }"#,
    r#"{"a":1,}"#,
    r#"{"a"}"#,
    r#"{"a":}"#,
    r#"{a:1}"#,
    r#"{1:1}"#,
    r#"{"a":1 "b":2}"#,
    r#"{"$serde_json::private::RawValue":"[1,2]"}"#,
    r#"{"$serde_json::private::Number":"1"}"#,
    "1 2",
    "",
    "[",
    "{",
];

#[test]
fn the_text_is_what_serde_json_writes_for_the_parsed_value() {
    for input in INPUTS {
        agree(input.as_bytes());
    }
    // Bytes that are no UTF-8, in a string and in a key.
    agree(b"\"\xff\"");
    agree(b"{\"\xc3\x28\":1}");
    // The pinned spellings, so the comparison is not two readers agreeing on a wrong text.
    for (input, text) in [
        (r#"{"b":1,"a":2}"#, r#"{"a":2,"b":1}"#),
        (r#"{"a":1,"b":2,"a":3,"b":4,"a":5}"#, r#"{"a":5,"b":4}"#),
        (r#"{"a":1,"\u0061":2}"#, r#"{"a":2}"#),
        (
            r#" [ 1e2 , 1.50 , -0 , "\u0041" ] "#,
            r#"[100.0,1.5,-0.0,"A"]"#,
        ),
        (r#""\u2028""#, "\"\u{2028}\""),
    ] {
        assert_eq!(agree(input.as_bytes()).as_deref(), Some(text));
    }
}

#[test]
fn nesting_is_refused_where_serde_json_refuses_it() {
    for (open, close) in [("[", "]"), (r#"{"a":"#, "}")] {
        for depth in [1, 2, 126, 127, 128, 129, 1_000, 100_000] {
            let input = format!("{}0{}", open.repeat(depth), close.repeat(depth));
            let read = agree(input.as_bytes());
            assert_eq!(read.is_some(), depth <= 127, "{depth}");
        }
    }
}

/// A deterministic generator of JSON text with repeated and unordered keys, odd spacing and
/// every scalar spelling: a linear congruential sequence, so a failure reproduces.
pub(crate) struct Generator(pub(crate) u64);

impl Generator {
    fn next(&mut self, bound: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % bound
    }

    fn space(&mut self, out: &mut String) {
        out.push_str(["", "", " ", "\n", "\t "][self.next(5) as usize]);
    }

    fn key(&mut self, out: &mut String) {
        out.push_str(
            [
                r#""a""#,
                r#""b""#,
                r#""\u0061""#,
                r#""""#,
                r#""@context""#,
                r#""a b""#,
                "\"\u{200b}\"",
                r#""\u200b""#,
                r#""B""#,
                r#""aa""#,
            ][self.next(10) as usize],
        );
    }

    pub(crate) fn value(&mut self, depth: u32, out: &mut String) {
        self.space(out);
        match self.next(if depth == 0 { 8 } else { 12 }) {
            0 => out.push_str("null"),
            1 => out.push_str(["true", "false"][self.next(2) as usize]),
            2 => out.push_str(&(self.next(2_000) as i64 - 1_000).to_string()),
            3 => out.push_str(
                [
                    "1.0",
                    "1e2",
                    "-0",
                    "0.1",
                    "1E-3",
                    "2.50",
                    "1e30",
                    "123456789012345678901",
                ][self.next(8) as usize],
            ),
            4..=7 => self.key(out),
            8 | 9 => {
                out.push('[');
                for index in 0..self.next(4) {
                    if index > 0 {
                        out.push(',');
                    }
                    self.value(depth - 1, out);
                }
                self.space(out);
                out.push(']');
            }
            _ => {
                out.push('{');
                for index in 0..self.next(6) {
                    if index > 0 {
                        out.push(',');
                    }
                    self.space(out);
                    self.key(out);
                    self.space(out);
                    out.push(':');
                    self.value(depth - 1, out);
                }
                self.space(out);
                out.push('}');
            }
        }
        self.space(out);
    }
}

#[test]
fn generated_values_read_as_serde_json_writes_them() {
    let mut generator = Generator(875);
    let (mut objects, mut reordered) = (0, 0);
    for _ in 0..4_000 {
        let mut input = String::new();
        generator.value(5, &mut input);
        let written = agree(input.as_bytes()).expect("generated text is JSON");
        objects += usize::from(written.contains('{'));
        // A text that differs from its input with the spacing removed was reordered, had a
        // repeated key dropped or a scalar respelled.
        let spaceless: String = input.split_whitespace().collect();
        reordered += usize::from(spaceless != written);
        // The same tokens through `serde_json::Value`'s deserializer, the path a node re-read
        // for its property keys takes.
        let value: Value = serde_json::from_str(&input).expect("parses");
        let through: JsonText = serde_json::from_value(value).expect("reads");
        assert_eq!(through.as_str(), written);
    }
    assert!(objects > 400 && reordered > 400, "{objects}, {reordered}");
}

#[test]
fn a_text_writes_its_value_and_never_a_string_of_it() {
    for input in INPUTS {
        let Ok(text) = serde_json::from_str::<JsonText>(input) else {
            continue;
        };
        let value: Value = serde_json::from_str(input).expect("the value parses too");
        // Compact: the text itself. Pretty and as a `Value`: what the value gives.
        assert_eq!(serde_json::to_string(&text).expect("writes"), text.as_str());
        assert_eq!(
            serde_json::to_string_pretty(&text).expect("writes"),
            serde_json::to_string_pretty(&value).expect("writes")
        );
        assert_eq!(serde_json::to_value(&text).expect("writes"), value);
        assert_eq!(text.to_value().expect("parses"), value);
        assert_eq!(format!("{text}"), value.to_string());
        assert_eq!(format!("{text:?}"), format!("{value:?}"));
        assert_eq!(format!("{text:#?}"), format!("{value:#?}"));
        assert_eq!(JsonText::from_value(&value).expect("shallow"), text);
        // Reading the text again changes nothing: it is canonical.
        let again: JsonText = serde_json::from_str(text.as_str()).expect("reads");
        assert_eq!(again, text);
    }
}

#[test]
fn a_string_and_an_object_are_read_out_of_their_text() {
    let string = JsonText::string("a\"b\\\n\u{200b}\u{1F600}");
    assert_eq!(string.as_str(), "\"a\\\"b\\\\\\n\u{200b}\u{1F600}\"");
    assert!(string.is_string() && !string.is_object());
    assert_eq!(
        string.as_string().as_deref(),
        Some("a\"b\\\n\u{200b}\u{1F600}")
    );
    assert_eq!(string.members(), None);
    assert_eq!(
        JsonText::string("").as_string().as_deref(),
        Some(""),
        "the empty string is a string"
    );

    let object: JsonText =
        serde_json::from_str(r#"{"b":{"y":1,"x":[2]},"a":"s","b":{"x":1},"":null}"#)
            .expect("reads");
    assert!(object.is_object() && !object.is_string());
    assert_eq!(object.as_string(), None);
    let members = object.members().expect("an object");
    let held: Vec<(&str, &str)> = members
        .iter()
        .map(|(key, value)| (key, value.as_str()))
        .collect();
    assert_eq!(held, [("", "null"), ("a", r#""s""#), ("b", r#"{"x":1}"#)]);
    assert_eq!(members.to_object(), object);

    for other in ["null", "1", "[1]", "true"] {
        let text: JsonText = serde_json::from_str(other).expect("reads");
        assert!(!text.is_string() && !text.is_object());
        assert_eq!((text.as_string(), text.members()), (None, None));
    }
    assert_eq!(JsonText::null().as_str(), "null");
}

#[test]
fn a_value_too_deep_to_read_back_is_not_held() {
    let nested = |depth: usize| {
        let mut value = Value::Null;
        for _ in 0..depth {
            value = Value::Array(vec![value]);
        }
        value
    };
    let held = JsonText::from_value(&nested(127)).expect("serde_json reads 127 levels");
    assert_eq!(held.to_value().expect("parses"), nested(127));
    let refused = JsonText::from_value(&nested(128)).expect_err("one level more is not read back");
    assert!(refused.to_string().contains("recursion limit"), "{refused}");
}

#[test]
fn a_text_built_past_the_nesting_limit_fails_to_write_and_never_panics() {
    // `serde_json::Value` in memory has no nesting limit, so reading a text from one can build a
    // text `serde_json` will not read back. Every way out of it is an error.
    let mut value = Value::Null;
    for _ in 0..200 {
        value = Value::Array(vec![value]);
    }
    let text = serde_json::from_value::<JsonText>(value.clone()).expect("no limit in memory");
    assert_eq!(
        text.as_str(),
        serde_json::to_string(&value).expect("writes")
    );
    let unread = text.to_value().expect_err("too deep to read back");
    assert!(unread.to_string().contains("recursion limit"), "{unread}");
    assert!(serde_json::to_string(&text).is_err());
    assert!(serde_json::to_value(&text).is_err());
    assert!(!format!("{text:?}").is_empty());
    assert_eq!((text.as_string(), text.members()), (None, None));

    // Held by a document, it refuses the write with the typed error.
    let mut document =
        crate::parse_document(br#"{"@context":{},"@graph":[{"@id":"urn:n"}]}"#).expect("parses");
    document.graph[0].other.insert("k", text.clone());
    assert!(matches!(
        crate::write_document(&document),
        Err(crate::CxfError::Json(_))
    ));
    document.graph[0].other.remove("k");
    document.other.insert("k", text);
    assert!(matches!(
        crate::write_document(&document),
        Err(crate::CxfError::Json(_))
    ));
}

#[test]
#[cfg(target_pointer_width = "64")]
fn a_text_is_held_in_one_fat_pointer() {
    assert_eq!(std::mem::size_of::<JsonText>(), 16);
    assert_eq!(std::mem::size_of::<Option<JsonText>>(), 16);
}
