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
