//! Edit the fuller request everywhere, one place at a time, and compare the schema with the
//! reader. A rule added to, or dropped from, either one shows up as a disagreement here.
use super::*;

/// Every place in the document, as a JSON pointer.
fn places(v: &J, at: String, out: &mut Vec<String>) {
    match v {
        J::Object(members) => {
            for (k, v) in members {
                places(v, format!("{at}/{k}"), out);
            }
        }
        J::Array(items) => {
            for (i, v) in items.iter().enumerate() {
                places(v, format!("{at}/{i}"), out);
            }
        }
        _ => (),
    }
    out.push(at);
}

/// What can go wrong at one place: another value, another member, a
/// missing member, or a list that is one shorter or one longer.
fn edits(v: &J) -> Vec<J> {
    let mut out = vec![
        J::Null,
        json!(true),
        json!(0),
        json!(1.5),
        json!(""),
        json!("x"),
        json!("index:0"),
        json!([]),
        json!({}),
    ];
    if let Some(members) = v.as_object() {
        for k in members.keys() {
            let mut fewer = members.clone();
            fewer.remove(k);
            out.push(J::Object(fewer));
        }
        let mut more = members.clone();
        more.insert("more".to_owned(), json!("x"));
        out.push(J::Object(more));
    }
    if let Some((last, others)) = v.as_array().and_then(|a| a.split_last()) {
        out.push(json!(others));
        for more in [last.clone(), J::Null, json!("x")] {
            out.push(J::Array([others, &[last.clone(), more]].concat()));
        }
    }
    out.retain(|other| other != v);
    out
}

/// The malformed values no schema can see, worked out from the document.
fn beyond_a_schema(r: &J) -> bool {
    let host = &r["host"];
    let rows = |table: &str| host[table].as_array().unwrap().clone();
    let off = rows("domains").iter().any(|row| {
        let (low, high) = (&row[2]["min"], &row[2]["max"]);
        let differs = |end: &J| {
            end.is_object()
                && format!("{:016x}", end["value"].as_f64().unwrap().to_bits()) != end["bits"]
        };
        let number = |end: &J| {
            let text = end.as_str().and_then(|s| s.parse().ok());
            end["value"].as_f64().or(end.as_f64()).or(text)
        };
        differs(low)
            || differs(high)
            || matches!((number(low), number(high)), (Some(a), Some(b)) if a > b)
    });
    let arity: BTreeMap<String, usize> = rows("constraints")
        .iter()
        .filter(|q| q[1] != "distinct")
        .map(|q| (q[0].to_string(), q[3].as_array().unwrap().len()))
        .collect();
    off || rows("pairings").iter().any(|p| {
        let points = p[2].as_array().unwrap().len();
        host["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .any(|q| q[0] == p[1])
            && arity.get(&p[1].to_string()) != Some(&points)
    })
}

/// Whether some list of plain strings repeats one. The schema sees that;
/// a repeated id, key or triple it does not.
fn repeats_a_string(v: &J) -> bool {
    match v {
        J::Object(members) => members.values().any(repeats_a_string),
        J::Array(items) => {
            let strings: BTreeSet<_> = items.iter().filter_map(J::as_str).collect();
            items.iter().all(J::is_string) && strings.len() < items.len()
                || items.iter().any(repeats_a_string)
        }
        _ => false,
    }
}

#[test]
fn the_schema_and_the_reader_agree_on_every_edit() {
    let schema = schema();
    let bench = Bench::new("cooling.cxf.json");
    let request = parse("cooling.json");
    let mut at = vec![];
    places(&request, String::new(), &mut at);
    // (schema accepts, reader's detail) -> how many edits ended there.
    let mut ends: BTreeMap<(bool, &str), usize> = BTreeMap::new();
    for at in at {
        let here = request.pointer(&at).unwrap();
        for edit in edits(here) {
            let mut r = request.clone();
            *r.pointer_mut(&at).unwrap() = edit.clone();
            let accepted = schema.accepts(&r);
            let refusal = bench.refusal(&r);
            let what = || {
                format!(
                    "{at} = {:.200}: schema {accepted}, reader {refusal:?}",
                    edit.to_string()
                )
            };
            let detail = match (accepted, refusal) {
                // Never stricter than the reader.
                (false, None) => panic!("{}", what()),
                // As strict as the reader, but for what it cannot state.
                (true, Some(("invalid-request", "malformed"))) if !beyond_a_schema(&r) => {
                    panic!("{}", what())
                }
                (true, Some(("invalid-request", "duplicate"))) if repeats_a_string(&r) => {
                    panic!("{}", what())
                }
                (true, Some((_, "unknown") | ("binding-limit" | "report-too-large", _))) => {
                    panic!("{}", what())
                }
                (_, refusal) => refusal.map_or("read", |(_, detail)| detail),
            };
            *ends.entry((accepted, detail)).or_default() += 1;
        }
    }
    let reached: Vec<_> = ends.keys().copied().collect();
    assert_eq!(
        reached,
        [
            (false, "dangling"),
            (false, "duplicate"),
            (false, "malformed"),
            (false, "unknown"),
            (true, "dangling"),
            (true, "duplicate"),
            (true, "malformed"),
            (true, "mismatch"),
            (true, "read"),
        ],
        "{ends:?}"
    );
}

#[test]
fn the_reader_knows_every_listed_value() {
    let schema = schema();
    // A place in the fuller request for each closed list of the schema.
    let places: BTreeMap<_, _> = [
        ("/$defs/fallback", "/host/methods/0/4/0/1"),
        ("/$defs/triple/prefixItems/2", "/triples/0/2"),
        ("/$defs/scope/prefixItems/1", "/host/scope/0/1"),
        ("/$defs/use/prefixItems/5/items", "/host/uses/0/5/1"),
        ("/$defs/constraint/prefixItems/1", "/host/constraints/2/1"),
    ]
    .into();
    let listed = schema.enumerations();
    let found: BTreeSet<_> = listed.iter().map(|(at, _)| at.as_str()).collect();
    assert_eq!(found, places.keys().copied().collect());
    let bench = Bench::new("cooling.cxf.json");
    let request = parse("cooling.json");
    for (list, values) in listed {
        let at = places[list.as_str()];
        assert!(values.iter().any(|v| request.pointer(at).unwrap() == v));
        for value in values {
            let mut r = request.clone();
            *r.pointer_mut(at).unwrap() = json!(value);
            let refusal = bench.refusal(&r);
            let known = refusal.is_none_or(|(_, detail)| detail != "unknown");
            assert!(known, "{list}: {value} is {refusal:?}");
        }
    }
}

#[test]
fn numbers_and_iris_have_one_spelling_in_the_schema_and_the_reader() {
    let schema = schema();
    let bench = Bench::new("../gain.cxf.json");
    let request = parse("../request.json");
    let malformed = Some(("invalid-request", "malformed"));
    let check = |definition: &str, at: &str, document: &J, conforms: bool, read: bool| {
        let value = document.pointer(at).unwrap();
        assert_eq!(
            schema.definition_accepts(definition, value),
            conforms,
            "{value}"
        );
        assert_eq!(schema.accepts(document), conforms, "{value}");
        let expected = if read { None } else { malformed };
        assert_eq!(bench.refusal(document), expected, "{value}");
    };
    let domain = "/host/domains/0/2";
    let with = |value: J| {
        let mut r = request.clone();
        *r.pointer_mut(domain).unwrap() = value;
        r
    };
    // The whole 64-bit range, and one past each end.
    for (spelling, fits) in [
        ("0", true),
        ("-1", true),
        ("999999999999999999", true),
        ("9223372036854775799", true),
        ("9223372036854775807", true),
        ("-9223372036854775807", true),
        ("-9223372036854775808", true),
        ("9223372036854775808", false),
        ("-9223372036854775809", false),
        ("9300000000000000000", false),
        ("10000000000000000000", false),
        ("-0", false),
        ("+1", false),
        ("01", false),
        (" 1", false),
        ("1.0", false),
        ("", false),
    ] {
        let r = with(json!({"kind": "Integer", "min": spelling, "max": spelling}));
        check("decimal", &format!("{domain}/min"), &r, fits, fits);
    }
    for (code, conforms, read) in [
        (json!(i64::MIN), true, true),
        (json!(i64::MAX), true, true),
        (json!(i64::MAX as u64 + 1), false, false),
        (json!("1"), false, false),
        // An integer to JSON Schema, and a fraction to the reader.
        (json!(1.0), true, false),
    ] {
        let r = with(json!({"kind": "Enum", "class": "Mode", "min": code, "max": code}));
        check("code", &format!("{domain}/min"), &r, conforms, read);
    }
    // Finite numbers with their own bits. The schema cannot compare the two.
    let end = |value: f64, bits: u64| json!({"value": value, "bits": format!("{bits:016x}")});
    for (end, conforms, read) in [
        (end(0.0, 0), true, true),
        (end(-0.0, 1 << 63), true, true),
        (end(0.0, 1 << 63), true, false),
        (end(f64::MAX, f64::MAX.to_bits()), true, true),
        (end(f64::MIN, f64::MIN.to_bits()), true, true),
        (end(5e-324, 1), true, true),
        (end(0.0, f64::INFINITY.to_bits()), false, false),
        (end(0.0, f64::NEG_INFINITY.to_bits()), false, false),
        (end(0.0, f64::NAN.to_bits()), false, false),
        (
            json!({"value": 1, "bits": "3FF0000000000000"}),
            false,
            false,
        ),
        (json!({"value": 1, "bits": "3ff0000000000000"}), true, true),
    ] {
        let r = with(json!({"kind": "Real", "min": end, "max": null}));
        check("endpoint", &format!("{domain}/min"), &r, conforms, read);
    }
    let node = "/host/scope/0/2";
    for (iri, conforms, read) in [
        ("urn:d", true, true),
        ("a+b-c.1:x", true, true),
        ("urn:#", true, true),
        ("urn:x?q=/?#f/?", true, true),
        ("urn:%C3%a9", true, true),
        ("urn:é\u{2028}", true, true),
        ("file:///x", true, true),
        ("https://user:pw@host.test:8080/a:b@c", true, true),
        ("https://[::1]:80/x?y#z", true, true),
        ("https://[v1.a:b]", true, true),
        ("https://host:", true, true),
        ("https:/one/slash", true, true),
        ("d", false, false),
        ("", false, false),
        ("urn:", false, false),
        ("1urn:x", false, false),
        ("urn:a b", false, false),
        ("urn:a\n", false, false),
        ("urn:a\u{85}", false, false),
        ("<urn:x>", false, false),
        ("urn:a\"b", false, false),
        ("urn:%C", false, false),
        ("urn:%zz", false, false),
        ("urn:a#b#c", false, false),
        ("urn:a[b]", false, false),
        ("https://host:80a/x", false, false),
        ("https://a@b@c/x", false, false),
        ("https://[::1/x", false, false),
        ("https://[::1]x/y", false, false),
        ("https://host/[x]", false, false),
        // What the schema leaves to the reader.
        ("https://[1::2::3]/x", true, false),
        ("urn:\u{e000}", true, false),
        ("urn:\u{fffe}", true, false),
    ] {
        let mut r = request.clone();
        *r.pointer_mut(node).unwrap() = json!(iri);
        // Only the scope names this node, so the rest still resolves.
        r["triples"] = json!([request["triples"][1]]);
        check("iri", node, &r, conforms, read);
    }
}
