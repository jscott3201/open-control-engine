//! Shape must decode before counting. Invalid values cannot hide a limit
//! or reach matching even when a valid spelling is also present.
use super::*;

fn check(doc: &str, index: &[u8], shaped: bool) {
    let err = bind(doc.as_bytes(), G, index).unwrap_err();
    assert_eq!((err.code, err.detail), ("invalid-request", "malformed"));
    // Replace just the table, preserving duplicate JSON members verbatim.
    let triples = request()["triples"].to_string();
    let over = doc.replacen(
        &triples,
        &format!("[{}]", vec![r#"["t","u:a","u:b","u:c"]"#; 16_385].join(",")),
        1,
    );
    assert!(over.len() > doc.len() && over.len() < MAX_BYTES);
    let err = bind(over.as_bytes(), G, index).unwrap_err();
    let expected = if shaped {
        ("binding-limit", "triples")
    } else {
        ("invalid-request", "malformed")
    };
    assert_eq!((err.code, err.detail), expected);
}

#[test]
fn structural_limits_precede_invalid_scalar_values_in_either_document() {
    for ptr in [
        "/scenario",
        "/bundle",
        "/cxf_sha256",
        "/index_sha256",
        "/sources/0/1",
        "/sources/0/2",
    ] {
        let mut r = request();
        *r.pointer_mut(ptr).unwrap() = json!("");
        check(&r.to_string(), I, true);
    }
    for key in ["brick_sha256", "oco_sha256"] {
        let mut idx: J = serde_json::from_slice(I).unwrap();
        idx[key] = json!("invalid");
        check(&request().to_string(), &bytes(&idx), true);
    }
    for pair in [
        r#""scenario":"","scen\u0061rio":"stroke""#,
        r#""scen\u0061rio":"stroke","scenario":"""#,
    ] {
        let doc = request()
            .to_string()
            .replacen(r#""scenario":"stroke""#, pair, 1);
        check(&doc, I, true);
    }
}

// A full 40-hex commit, the member every source row carried before #1237.
const EARLIER_REVISION: &str = "0123456789abcdef0123456789abcdef01234567";

#[test]
fn a_source_row_carrying_a_commit_is_refused_before_counting() {
    // The earlier layout, [id, commit, path, digest], in every row and in
    // either row alone. Its shape is refused even beside 16,385 triples.
    for rows in [&[0usize, 1][..], &[0][..], &[1][..]] {
        let mut r = request();
        for &i in rows {
            let row = r["sources"][i].as_array_mut().unwrap();
            row.insert(1, json!(EARLIER_REVISION));
            assert_eq!(row.len(), 4);
        }
        check(&r.to_string(), I, false);
    }
    // One member short or one long, or the members named: never a row.
    let digest = request()["sources"][0][2].clone();
    for row in [
        json!(["g", digest]),
        json!(["g", "gain.cxf.json"]),
        json!(["g", "gain.cxf.json", digest, EARLIER_REVISION]),
        json!(["g", EARLIER_REVISION, "gain.cxf.json", digest, "extra"]),
        json!({"id":"g","path":"gain.cxf.json","digest":digest}),
        json!({"id":"g","commit":EARLIER_REVISION,"path":"gain.cxf.json","digest":digest}),
    ] {
        let mut r = request();
        r["sources"][0] = row;
        check(&r.to_string(), I, false);
    }
    // A repeated `sources` member with a commit row is refused as a shape
    // error, never as a duplicate, whichever occurrence comes first.
    let doc = request().to_string();
    let table = request()["sources"].to_string();
    let mut earlier = request();
    earlier["sources"][1]
        .as_array_mut()
        .unwrap()
        .insert(1, json!(EARLIER_REVISION));
    let earlier = format!(r#""s\u006furces":{}"#, earlier["sources"]);
    let field = format!(r#""sources":{table}"#);
    assert!(doc.contains(&field));
    for pair in [format!("{field},{earlier}"), format!("{earlier},{field}")] {
        check(&doc.replacen(&field, &pair, 1), I, false);
    }
    // Control: two valid occurrences are a duplicate, in either order.
    let valid = format!(r#""s\u006furces":{table}"#);
    for pair in [format!("{field},{valid}"), format!("{valid},{field}")] {
        let err = bind(doc.replacen(&field, &pair, 1).as_bytes(), G, I).unwrap_err();
        assert_eq!((err.code, err.detail), ("invalid-request", "duplicate"));
    }
}

#[test]
fn a_source_is_identified_by_path_and_digest_alone() {
    // The re-blessed fixture binds, in either source order.
    let mut r = request();
    assert_eq!(r["sources"][0].as_array().unwrap().len(), 3);
    let answer = encode(&bind(&bytes(&r), G, I).unwrap()).unwrap();
    r["sources"].as_array_mut().unwrap().reverse();
    assert_eq!(encode(&bind(&bytes(&r), G, I).unwrap()).unwrap(), answer);
    // A path is never resolved, so a row that kept the commit in place of
    // its path is a legal row naming that path. The subject digest check is
    // `citations_are_required_by_obligation_and_subject_digest`.
    for i in [0usize, 1] {
        let mut r = request();
        r["sources"][i][1] = json!(EARLIER_REVISION);
        assert_eq!(encode(&bind(&bytes(&r), G, I).unwrap()).unwrap(), answer);
    }
    // A commit in the digest's place is no digest, and neither is any
    // spelling of a SHA-256 but 64 lowercase hex digits. These are values,
    // so the triple count still takes precedence.
    let digest = request()["sources"][0][2].as_str().unwrap().to_owned();
    for bad in [
        EARLIER_REVISION.to_owned(),
        digest.to_uppercase(),
        digest[1..].to_owned(),
        format!("{digest}0"),
        format!("{}g", &digest[1..]),
    ] {
        for i in [0usize, 1] {
            let mut r = request();
            r["sources"][i][2] = json!(bad);
            check(&r.to_string(), I, true);
        }
    }
}

#[test]
fn domain_values_defer_to_counts_but_wrong_types_and_absent_bounds_do_not() {
    let mut r = request();
    // Explicit nulls remain the spelling for unbounded Real endpoints.
    assert!(bind(&bytes(&r), G, I).unwrap().eligible());
    let one = json!({"bits":"3ff0000000000000","value":1});
    let zero = json!({"bits":"0000000000000000","value":0});
    for domain in [
        json!({"kind":"Integer","min":"3","max":"1"}),
        json!({"kind":"Integer","min":"01","max":"2"}),
        json!({"kind":"Integer","min":"-","max":"2"}),
        json!({"kind":"Integer","min":"1","max":"9223372036854775808"}),
        json!({"kind":"Enum","min":1,"max":2,"class":""}),
        json!({"kind":"Enum","min":2,"max":1,"class":"Mode"}),
        json!({"kind":"Real","min":one,"max":zero}),
        json!({"kind":"Real","min":{"bits":"0000000000000000","value":1},"max":null}),
    ] {
        r["host"]["domains"][0][2] = domain;
        check(&r.to_string(), I, true);
    }
    for domain in [
        json!({"kind":"Integer","min":1,"max":"2"}),
        json!({"kind":"Enum","min":1,"max":2,"class":false}),
        json!({"kind":"Real","min":null}),
        json!({"kind":"Real","max":null}),
        json!({"kind":"Real"}),
        json!({"kind":"Real","min":{"bits":0,"value":0},"max":null}),
    ] {
        r["host"]["domains"][0][2] = domain;
        check(&r.to_string(), I, false);
    }
}

#[test]
fn a_bad_value_does_not_short_circuit_later_shape_checks() {
    let mut r = request();
    r["scenario"] = json!("");
    r["host"]["domains"][0][2] =
        json!({"kind":"Real","min":{"bits":"0000000000000000","value":0},"max":null});
    for (other, shaped) in [("1", true), ("false", false)] {
        let other = format!(r#""val\u0075e":{other}"#);
        for pair in [
            format!(r#""value":0,{other}"#),
            format!(r#"{other},"value":0"#),
        ] {
            check(&r.to_string().replacen(r#""value":0"#, &pair, 1), I, shaped);
        }
    }
}
