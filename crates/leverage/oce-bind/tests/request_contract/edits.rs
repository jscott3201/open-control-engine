//! Edit two requests everywhere, one place at a time, and compare the schema with the reader. The
//! fuller one has rows in every table but `provided`, and the terminal box has a row there.
//! They disagree here when one of them drops a rule that both hold, or adds a rule that
//! the request or one of its edits breaks. A rule that only the reader holds can go unseen here,
//! so the fixtures in `requests/invalid` state those, and `large.rs` looks for a limit that the
//! schema should not have.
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

/// The malformed values no schema can see, worked out from the document. Only parts that are
/// well formed on their own count, so a schema that lets a bad part through is not excused.
fn beyond_a_schema(r: &J) -> bool {
    let rows = |table: &str| r["host"][table].as_array().unwrap();
    let off = rows("domains").iter().any(|row| {
        let ends = [&row[2]["min"], &row[2]["max"]];
        match row[2]["kind"].as_str() {
            Some("Integer") => inverted(ends.map(|e| e.as_str()?.parse::<i64>().ok())),
            Some("Enum") => inverted(ends.map(J::as_i64)),
            Some("Real") => {
                let ends = ends.map(endpoint);
                let differs = |(value, bits): (f64, f64)| value.to_bits() != bits.to_bits();
                ends.into_iter().flatten().any(differs) || inverted(ends.map(|e| Some(e?.0)))
            }
            _ => false,
        }
    });
    let filled = |v: &J| v.as_array().map(Vec::len).filter(|n| *n > 0);
    off || rows("pairings").iter().any(|p| {
        rows("constraints").iter().any(|q| {
            let (inputs, points) = (filled(&q[3]), filled(&p[2]));
            let both = inputs.is_some() && points.is_some();
            q[0] == p[1] && both && (q[1] == "distinct" || inputs != points)
        })
    })
}
fn inverted<T: PartialOrd>([low, high]: [Option<T>; 2]) -> bool {
    matches!((low, high), (Some(low), Some(high)) if low > high)
}
/// A Real endpoint's value, and the finite number that its `bits` spell.
fn endpoint(end: &J) -> Option<(f64, f64)> {
    let text = end["bits"].as_str()?;
    let bits = u64::from_str_radix(text, 16).ok()?;
    let spelled = Some(f64::from_bits(bits)).filter(|n| n.is_finite())?;
    (format!("{bits:016x}") == text).then_some((end["value"].as_f64()?, spelled))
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
    let ends = compare(&schema, "cooling");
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
    // The terminal box has no bounds, no pairings and no triples to spell wrong in ways that a
    // schema cannot see, so it reaches one end less.
    let ends = compare(&schema, "terminal-box");
    assert!(!ends.contains_key(&(true, "malformed")), "{ends:?}");
    assert!(ends[&(true, "read")] > 0 && ends[&(false, "malformed")] > 0);
}

/// (schema accepts, reader's detail) -> how many edits of this fixture ended there.
fn compare(schema: &Schema, fixture: &str) -> BTreeMap<(bool, &'static str), usize> {
    let bench = Bench::new(&format!("{fixture}.cxf.json"));
    let request = parse(&format!("{fixture}.json"));
    let mut at = vec![];
    places(&request, String::new(), &mut at);
    let mut ends = BTreeMap::new();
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
    ends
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
fn numbers_digests_and_iris_have_one_spelling_in_the_schema_and_the_reader() {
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
        ("1\n", false),
        ("", false),
    ] {
        let r = with(json!({"kind": "Integer", "min": spelling, "max": spelling}));
        check("decimal", &format!("{domain}/min"), &r, fits, fits);
    }
    for (code, conforms, read) in [
        (json!(i64::MIN), true, true),
        (json!(i64::MAX), true, true),
        (json!(i64::MAX as u64 + 1), false, false),
        // The first double below the range: one below it rounds back in.
        (json!(-9_223_372_036_854_777_856.0), false, false),
        (json!("1"), false, false),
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
    for (digest, fits) in [
        ("0123456789abcdef".repeat(4), true),
        ("0".repeat(63), false),
        ("0".repeat(65), false),
        ("0".repeat(64) + "\n", false),
        ("A".repeat(64), false),
        ("g".repeat(64), false),
    ] {
        let mut r = request.clone();
        r["sources"][1][2] = json!(digest);
        check("sha256", "/sources/1/2", &r, fits, fits);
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

#[test]
fn a_code_is_written_in_digits_alone() {
    let (schema, bench) = (schema(), Bench::new("../gain.cxf.json"));
    let mut r = parse("../request.json");
    r["host"]["domains"][0][2] =
        json!({"kind": "Enum", "class": "Mode", "min": "CODE", "max": "CODE"});
    let with = |spelling: &str| r.to_string().replace("\"CODE\"", spelling);
    let refusal = |request: &str| bench.report(request.as_bytes()).err();
    for spelling in ["0", "-1", "100"] {
        assert_eq!(refusal(&with(spelling)), None, "{spelling}");
    }
    // JSON Schema goes by value, so each of these is an integer to it. The
    // last is one below the range, which a parser that keeps doubles rounds.
    for spelling in ["1.0", "-0", "1e0", "1E2", "-9223372036854775809"] {
        let request = with(spelling);
        let document = serde_json::from_str(&request).unwrap();
        assert!(schema.accepts(&document), "{spelling}");
        let malformed = Some(("invalid-request", "malformed"));
        assert_eq!(refusal(&request), malformed, "{spelling}");
    }
}
