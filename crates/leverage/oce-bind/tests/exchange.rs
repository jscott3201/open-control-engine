//! Independent controls over an unlisted gain and synthetic commissioned stroke.
use oce_api::{Engine, EngineStateError, NonFiniteInputPolicy, OcError, Value};
use oce_bind::{MAX_BYTES, MAX_REPORT, bind, encode};
use serde_json::{Value as J, json};
use sha2::{Digest, Sha256};
#[path = "exchange/admission.rs"]
mod admission;
#[path = "exchange/claims.rs"]
mod claims;
const R: &[u8] = include_bytes!("request.json");
const I: &[u8] = include_bytes!("equipment.json");
const G: &[u8] = include_bytes!("gain.cxf.json");
fn request() -> J {
    serde_json::from_slice(R).unwrap()
}
fn bytes(v: &J) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}
fn report(r: &J) -> J {
    json!(bind(&bytes(r), G, I).unwrap())
}
fn digest(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn load() -> Engine {
    let mut e = Engine::new();
    let _ = e.load_cxf(G).unwrap();
    e
}
fn reason(r: &J, d: &str, reasons: J) {
    let result = report(r);
    let row = &result["rows"][0];
    assert_eq!(row["decision"], d, "{result}");
    assert_eq!(row["reasons"], reasons);
    assert_eq!(row["selected"].is_null(), d != "determinate");
    assert_eq!(result["eligible"], d == "determinate");
}
#[test]
fn citations_are_required_by_obligation_and_subject_digest() {
    let mut r = request();
    r["sources"][0][0] = json!("subject-ref");
    r["sources"][0][1] = json!("renamed");
    r["host"]["uses"][0][7] = json!(["subject-ref", "c"]);
    assert!(bind(&bytes(&r), G, I).unwrap().eligible());
    r["host"]["uses"][0][7] = json!(["c"]);
    assert_eq!(bind(&bytes(&r), G, I).unwrap_err().detail, "mismatch");
    r["host"]["uses"][0][7] = json!(["subject-ref", "c"]);
    r["host"]["constraints"] = json!([["q", "pair", "D", ["urn:gain.u"], ["c"]]]);
    r["host"]["methods"] = json!([[
        "m",
        "urn:gain.u",
        ["computation", "lookup"],
        false,
        [],
        ["c"]
    ]]);
    r["host"]["derivations"] = json!([["d", "urn:out", "D", "m", null, [], ["c"]]]);
    assert!(bind(&bytes(&r), G, I).is_ok());
    for ptr in [
        "/host/uses/0/7",
        "/host/constraints/0/4",
        "/host/methods/0/5",
        "/host/derivations/0/6",
    ] {
        for (refs, why) in [(json!([]), "malformed"), (json!(["absent"]), "dangling")] {
            let mut q = r.clone();
            *q.pointer_mut(ptr).unwrap() = refs;
            assert_eq!(bind(&bytes(&q), G, I).unwrap_err().detail, why, "{ptr}");
        }
    }
    for (i, code) in [
        (8, "missing-quantity-requirement"),
        (9, "missing-scale-requirement"),
    ] {
        let mut q = request();
        q["host"]["uses"][0][i] = json!([]);
        reason(&q, "insufficient", json!([[code, null]]));
    }
}
#[test]
fn positive_oracle_and_permutation() {
    let mut r = request();
    let answer = report(&r);
    assert_eq!(
        answer["rows"][0]["facts"],
        json!(["D", "domain", "dx", "index:414", "td", "tx", "u"])
    );
    assert_eq!(answer["rows"][0]["selected"], json!({"point":"urn:x"}));
    assert!(load().point_list().is_empty());
    r["triples"].as_array_mut().unwrap().reverse();
    r["sources"].as_array_mut().unwrap().reverse();
    assert_eq!(encode(&report(&r)).unwrap(), encode(&answer).unwrap());
    r["triples"][2][3] = json!("https://brickschema.org/schema/Brick#Supply_Fan");
    reason(&r, "incompatible", json!([["wrong-equipment", "urn:x"]]));
    assert!(
        report(&r)["rows"][0]["facts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str().unwrap().starts_with("index:"))
    );
}
#[test]
fn unrelated_and_strict_subclass_points_are_never_discovered() {
    for t in [
        "urn:strict-subclass",
        "https://brickschema.org/schema/Brick#Start_Stop_Command",
    ] {
        let mut r = request();
        r["triples"][1][3] = json!(t);
        reason(&r, "insufficient", json!([["no-candidate", null]]));
        r["proposals"] = json!([["urn:gain.u", ["urn:x"]]]);
        reason(&r, "incompatible", json!([["wrong-class", "urn:x"]]));
    }
}
#[test]
fn independent_requirements_and_delivery_conflicts() {
    for (ptr, value, code, target) in [
        (
            "/host/uses/0/8",
            json!([]),
            "missing-quantity-requirement",
            false,
        ),
        (
            "/host/uses/0/9",
            json!([]),
            "missing-scale-requirement",
            false,
        ),
        ("/host/uses/0/6/1", json!("1"), "fact-conflict", false),
        ("/host/domains/0/3/0", J::Null, "missing-quantity", true),
        ("/host/domains/0/3/1", json!("1"), "wrong-scale", true),
        ("/host/domains/0/3/2", J::Null, "missing-scale", true),
        (
            "/host/domains/0/2",
            json!({"kind":"Boolean"}),
            "wrong-kind",
            true,
        ),
        ("/host/domains", json!([]), "missing-kind", true),
        ("/host/uses/0/3", J::Null, "missing-scope", true),
    ] {
        let mut r = request();
        *r.pointer_mut(ptr).unwrap() = value;
        reason(
            &r,
            if code.starts_with("wrong") {
                "incompatible"
            } else {
                "insufficient"
            },
            json!([[code, target.then_some("urn:x")]]),
        );
    }
    let mut r = request();
    r["host"]["domains"]
        .as_array_mut()
        .unwrap()
        .push(json!(["bad","urn:x",{"kind":"Boolean"},[null,null,null,null]]));
    reason(&r, "insufficient", json!([["fact-conflict", "urn:x"]]));
}
#[test]
fn a_proven_choice_does_not_hide_an_unknown_but_two_proofs_suffice() {
    let mut r = request();
    for n in ["y", "z"] {
        let iri = format!("urn:{n}");
        for i in [1, 2] {
            let mut t = r["triples"][i].clone();
            t[0] = json!(format!("{n}{i}"));
            t[if i == 1 { 1 } else { 3 }] = json!(iri);
            r["triples"].as_array_mut().unwrap().push(t);
        }
        if n == "y" {
            reason(&r, "insufficient", json!([["missing-kind", "urn:y"]]));
            let mut d = r["host"]["domains"][0].clone();
            d[0] = json!("dy");
            d[1] = json!(iri);
            r["host"]["domains"].as_array_mut().unwrap().push(d);
            reason(&r, "ambiguous", json!([["multiple", null]]));
        }
    }
    reason(
        &r,
        "ambiguous",
        json!([["missing-kind", "urn:z"], ["multiple", null]]),
    );
}
#[test]
fn equal_execution_identity_cannot_authorize_new_evidence() {
    let original = load();
    let a = bind(R, G, I).unwrap();
    for flag in [true, false] {
        let mut g: J = serde_json::from_slice(G).unwrap();
        let key = &mut g["@graph"][5]["urn:oce:semantic-records"];
        let mut rs: Vec<J> = serde_json::from_str(key.as_str().unwrap()).unwrap();
        rs.insert(
            0,
            json!({"language":"V","version":"1","format":"a/b","payload":"opaque"}),
        );
        rs.push(json!({"language":"OCE-Point","version":"1","format":"application/json","payload":json!({"class":"urn:other","provisional":flag}).to_string()}));
        *key = json!(serde_json::to_string(&rs).unwrap());
        let subject = bytes(&g);
        let mut e = Engine::new();
        let _ = e.load_cxf(&subject).unwrap();
        assert_eq!(e.content_id().unwrap(), original.content_id().unwrap());
        assert!(a.prepare(&e, R, G, I).is_err());
        let mut r = request();
        r["cxf_sha256"] = json!(digest(&subject));
        assert_eq!(
            bind(&bytes(&r), &subject, I).unwrap_err().detail,
            "mismatch"
        );
        r["sources"][0][2] = json!(digest(&subject));
        let out = json!(bind(&bytes(&r), &subject, I).unwrap());
        let row = &out["rows"][0];
        assert_eq!(row["claims"][0][3][0][1], 1);
        if flag {
            assert_eq!(row["claims"][0][1], 0);
            assert_eq!(row["claims"][0][2], 1);
            assert_eq!(
                row["reasons"],
                json!([["tentative-dissent", null], ["unique", "urn:x"]])
            );
        } else {
            assert_eq!(row["reasons"], json!([["claim-conflict", null]]));
            assert_eq!(row["leads"], json!(["urn:x"]));
            assert!(row["claims"][0][1].is_null())
        }
    }
}
#[test]
fn slot_incarnation_and_readiness_are_decided_at_submission() {
    let mut e = load();
    let report = bind(R, G, I).unwrap();
    let plan = report.prepare(&e, R, G, I).unwrap();
    assert_eq!(plan.inputs().next().unwrap().0.path, "urn:gain.u");
    let values = [Value::Real(12.)];
    let stale = |e: &mut Engine| {
        let before = e.state_snapshot().unwrap();
        assert!(matches!(
            plan.execute(e, 1., &values),
            Err(OcError::StalePreparedFrame)
        ));
        assert_eq!(before.as_bytes(), e.state_snapshot().unwrap().as_bytes());
    };
    stale(&mut load());
    assert!(matches!(
        plan.execute(&mut Engine::new(), 1., &values),
        Err(OcError::State {
            source: EngineStateError::NoLoadedModel,
            ..
        })
    ));
    let snapshot = e.state_snapshot().unwrap();
    e.halt().unwrap();
    let _ = e.resume().unwrap();
    e.restore_state(&snapshot).unwrap();
    assert_eq!(plan.execute(&mut e, 0., &values).unwrap().sequence(), 1);
    e.halt().unwrap();
    let k = "urn:gain.g.k";
    e.set_param(k, e.get_param(k).unwrap()).unwrap();
    assert!(matches!(
        plan.execute(&mut e, 1., &values),
        Err(OcError::State {
            source: EngineStateError::PendingParameterEdits,
            ..
        })
    ));
    let _ = e.resume().unwrap();
    stale(&mut e);
    let renewed = report.prepare(&e, R, G, I).unwrap();
    let _ = e.load_cxf(G).unwrap();
    stale(&mut e);
    assert!(matches!(
        renewed.execute(&mut e, 1., &values),
        Err(OcError::StalePreparedFrame)
    ));
    let mut r = request();
    r["host"]["domains"] = json!([]);
    assert!(report.prepare(&e, &bytes(&r), G, I).is_err());
    assert!(
        bind(&bytes(&r), G, I)
            .unwrap()
            .prepare(&e, &bytes(&r), G, I)
            .is_err()
    );
    e.set_non_finite_input_policy(NonFiniteInputPolicy::Admit);
    assert!(report.prepare(&e, R, G, I).is_err());
}
#[test]
fn structural_errors_and_index_substitution_are_atomic() {
    let bad = |r: &J, kind| assert_eq!(bind(&bytes(r), G, I).unwrap_err().detail, kind);
    let mut r = request();
    r["host"]["uses"][0][3] = json!("absent");
    bad(&r, "dangling");
    r["triples"][0][2] = json!("urn:inverse");
    bad(&r, "unknown");
    r["triples"][0][0] = json!("dx");
    bad(&r, "duplicate");
    r["sources"][0][2] = json!("BAD");
    bad(&r, "malformed");
    let mut r = request();
    r["proposals"] = json!([["urn:gain.u", [r["triples"][1][3]]]]);
    bad(&r, "dangling");
    let mut r = request();
    let mut index: J = serde_json::from_slice(I).unwrap();
    index["edges"][0][0] = json!("urn:fake");
    r["index_sha256"] = json!(digest(&bytes(&index)));
    assert_eq!(
        bind(&bytes(&r), G, &bytes(&index)).unwrap_err().detail,
        "mismatch"
    );
}
#[test]
fn inclusive_bytes_and_encoding_limits() {
    let mut r = R.to_vec();
    r.resize(MAX_BYTES, b' ');
    assert!(bind(&r, G, I).is_ok());
    r.push(b' ');
    assert_eq!(bind(&r, G, I).unwrap_err().detail, "request-bytes");
    let mut g = G.to_vec();
    g.resize(oce_api::MAX_CXF_BYTES, b' ');
    let mut req = request();
    req["cxf_sha256"] = json!(digest(&g));
    req["sources"][0][2] = json!(digest(&g));
    assert!(bind(&bytes(&req), &g, I).is_ok());
    g.push(b' ');
    assert_eq!(bind(R, &g, I).unwrap_err().detail, "subject-bytes");
    let mut i = I.to_vec();
    i.resize(MAX_BYTES, b' ');
    assert_eq!(bind(R, G, &i).unwrap_err().detail, "mismatch");
    i.push(b' ');
    assert_eq!(bind(R, G, &i).unwrap_err().detail, "index-bytes");
    let mut s = "x".repeat(MAX_REPORT - 5);
    s.push('\n');
    assert_eq!(encode(&s).unwrap().len(), MAX_REPORT);
    s.push('x');
    assert_eq!(encode(&s).unwrap_err().code, "report-too-large");
}
#[test]
fn decoded_terms_and_raw_triple_count() {
    let mut r = request();
    let ts = r["triples"].as_array_mut().unwrap();
    for i in ts.len()..16384 {
        ts.push(json!([
            format!("f{i}"),
            "urn:d",
            "https://brickschema.org/schema/Brick#feeds",
            format!("urn:o{i}")
        ]));
    }
    let term = format!("urn:{}", "λ".repeat(510));
    r["triples"][3][3] = json!(term);
    assert!(bind(&bytes(&r), G, I).unwrap().eligible());
    let t = r["triples"][3].clone();
    r["triples"].as_array_mut().unwrap().push(t);
    assert_eq!(bind(&bytes(&r), G, I).unwrap_err().detail, "triples");
    r["triples"][3][3] = json!(format!("{term}x"));
    assert_eq!(bind(&bytes(&r), G, I).unwrap_err().detail, "term-bytes");
}

#[test]
fn table_decoding_precedes_counts_which_precede_duplicate_checks() {
    let mut r = request();
    let triple = r["triples"][0].clone();
    r["triples"] = J::Array(vec![triple; 16_385]);
    let mut invalid = r.clone();
    invalid["host"]["uses"] = json!({});
    let mut index: J = serde_json::from_slice(I).unwrap();
    index["edges"][0] = json!(["urn:child"]);
    for (request, index, code, detail) in [
        (bytes(&invalid), I.to_vec(), "invalid-request", "malformed"),
        (bytes(&r), bytes(&index), "invalid-request", "malformed"),
        (bytes(&r), I.to_vec(), "binding-limit", "triples"),
    ] {
        let e = bind(&request, G, &index).unwrap_err();
        assert_eq!((e.code, e.detail), (code, detail));
    }
    r["triples"].as_array_mut().unwrap().pop();
    assert_eq!(bind(&bytes(&r), G, I).unwrap_err().detail, "duplicate");
}
#[test]
fn exact_term_and_index_edge_boundaries() {
    let mut index: J = serde_json::from_slice(I).unwrap();
    let edges: Vec<_> = (0..32768)
        .map(|i| json!([format!("urn:{i}"), "urn:parent"]))
        .collect();
    index["edges"] = json!(edges);
    assert_eq!(bind(R, G, &bytes(&index)).unwrap_err().detail, "mismatch");
    index["edges"]
        .as_array_mut()
        .unwrap()
        .push(json!(["urn:next", "urn:parent"]));
    assert_eq!(bind(R, G, &bytes(&index)).unwrap_err().detail, "edges");
}

#[test]
fn all_root_spellings_count_before_duplicate_refusal() {
    let idx: J = serde_json::from_slice(I).unwrap();
    let mut terms = std::collections::BTreeSet::new();
    for e in idx["edges"].as_array().unwrap() {
        for v in e.as_array().unwrap() {
            terms.insert(v.as_str().unwrap());
        }
    }
    let mut r = request();
    let orig = r.clone();
    for t in orig["triples"].as_array().unwrap() {
        for v in &t.as_array().unwrap()[1..] {
            terms.insert(v.as_str().unwrap());
        }
    }
    terms.extend([
        "urn:gain",
        "urn:gain.u",
        "http://qudt.org/vocab/unit/PERCENT",
    ]);
    let ns = r["host"]["scope"].as_array_mut().unwrap();
    for i in terms.len()..65536 {
        ns.push(json!([format!("scope{i}"), "unit", format!("urn:node{i}")]));
    }
    assert!(bind(&bytes(&r), G, I).unwrap().eligible());
    // urn:x is already a site point. Only the decoded urn:gain adds a
    // distinct term, irrespective of which occurrence is retained.
    let check = |r: &J, code: &str, detail: &str| {
        let doc = r.to_string();
        for pair in [
            r#""root":"urn:gain","r\u006fot":"urn:\u0078""#,
            r#""r\u006fot":"urn:\u0078","root":"urn:gain""#,
        ] {
            let repeated = doc.replacen(r#""root":"urn:gain""#, pair, 1);
            let err = bind(repeated.as_bytes(), G, I).unwrap_err();
            assert_eq!((err.code, err.detail), (code, detail), "{pair}");
        }
    };
    check(&r, "invalid-request", "duplicate");
    r["host"]["scope"]
        .as_array_mut()
        .unwrap()
        .push(json!(["more", "site", "urn:extra"]));
    assert_eq!(bind(&bytes(&r), G, I).unwrap_err().detail, "terms");
    check(&r, "binding-limit", "terms");
}

#[test]
fn effective_graph_slots_are_independent_of_source_claims_and_delivery() {
    let mut g: J = serde_json::from_slice(G).unwrap();
    let d = &mut g["@graph"][5];
    d["S231:unit"] = json!("K");
    d["S231:displayUnit"] = json!("degC");
    d["S231:quantity"] = json!("ThermodynamicTemperature");
    d["S231:min"] = json!(0.);
    d["S231:max"] = json!(400.);
    let t = "urn:site:temperature";
    let k = "http://qudt.org/vocab/unit/K";
    let claim = json!({"class":t,"provisional":false,"sourceUnit":"K","unit":k});
    d["urn:oce:semantic-records"]=json!(json!([{"language":"OCE-Point","version":"1","format":"application/json","payload":claim.to_string()}]).to_string());
    let g = bytes(&g);
    let mut r = request();
    r["cxf_sha256"] = json!(digest(&g));
    r["sources"][0][2] = json!(digest(&g));
    r["triples"][1][3] = json!(t);
    let eng = json!(["ThermodynamicTemperature", "K", k, null]);
    let u = &mut r["host"]["uses"][0];
    u[5] = json!(["class", "sourceUnit", "unit"]);
    u[6] = eng.clone();
    u[8] = json!(["g"]);
    u[9] = json!(["g"]);
    r["host"]["domains"][0][3] = eng;
    r["host"]["domains"][0][2] = json!({"kind":"Real","min":{"bits":"0000000000000000","value":0.0},"max":{"bits":"4079000000000000","value":400.0}});
    let decide = |r: &J| json!(bind(&bytes(r), &g, I).unwrap());
    assert_eq!(decide(&r)["eligible"], true);
    for (ptr, v, why) in [
        (
            "/host/uses/0/6/0",
            json!("TemperatureDifference"),
            json!([["fact-conflict", null]]),
        ),
        (
            "/host/uses/0/6/1",
            json!("degC"),
            json!([["fact-conflict", null]]),
        ),
        (
            "/host/uses/0/6/0",
            J::Null,
            json!([["missing-quantity-requirement", null]]),
        ),
        (
            "/host/domains/0/3/0",
            json!("TemperatureDifference"),
            json!([["wrong-quantity", "urn:x"]]),
        ),
        (
            "/host/domains/0/2/min",
            json!({"bits":"bff0000000000000","value":-1.0}),
            json!([["wrong-bounds", "urn:x"]]),
        ),
        (
            "/host/domains/0/2/max",
            J::Null,
            json!([["wrong-bounds", "urn:x"]]),
        ),
    ] {
        let mut q = r.clone();
        *q.pointer_mut(ptr).unwrap() = v;
        assert_eq!(decide(&q)["rows"][0]["reasons"], why);
    }
}
#[test]
fn duplicate_values_are_checked_before_discarding_either_spelling() {
    let mut r = request();
    r["host"]["domains"][0][2]["min"] = json!({"bits":"0000000000000000","value":0});
    r["extra"] = json!(true);
    r["host"]["uses"][0][2] = json!("dangling");
    let request = r.to_string();
    let index = serde_json::from_slice::<J>(I).unwrap().to_string();
    for (in_index, field, other, expected) in [
        (
            false,
            r#""scenario":"stroke""#,
            r#""scenario":42"#,
            "malformed",
        ),
        (
            false,
            r#""scenario":"stroke""#,
            r#""scen\u0061rio":"""#,
            "malformed",
        ),
        (
            false,
            r#""scenario":"stroke""#,
            r#""scen\u0061rio":"alternative""#,
            "duplicate",
        ),
        (
            false,
            r#""constraints":[]"#,
            r#""constraints":[["a","pair","D",[],["g"]]]"#,
            "malformed",
        ),
        (
            false,
            r#""constraints":[]"#,
            r#""constraints":false"#,
            "malformed",
        ),
        (
            false,
            r#""kind":"Real""#,
            r#""k\u0069nd":null"#,
            "malformed",
        ),
        (
            false,
            r#""kind":"Real""#,
            r#""k\u0069nd":"Future""#,
            "duplicate",
        ),
        (false, r#""value":0"#, r#""v\u0061lue":1"#, "malformed"),
        (false, r#""value":0"#, r#""v\u0061lue":0.0"#, "duplicate"),
        (
            false,
            r#""bits":"0000000000000000""#,
            r#""bits":"8000000000000000""#,
            "malformed",
        ),
        (
            true,
            r#""schema":"oce/equipment/v1""#,
            r#""sch\u0065ma":{}"#,
            "malformed",
        ),
        (
            true,
            r#""schema":"oce/equipment/v1""#,
            r#""sch\u0065ma":"future""#,
            "duplicate",
        ),
    ] {
        let doc = if in_index { &index } else { &request };
        assert!(doc.contains(field));
        for pair in [format!("{field},{other}"), format!("{other},{field}")] {
            let changed = doc.replacen(field, &pair, 1);
            let err = if in_index {
                bind(request.as_bytes(), G, changed.as_bytes())
            } else {
                bind(changed.as_bytes(), G, I)
            }
            .unwrap_err();
            assert_eq!(err.detail, expected, "{pair}");
        }
    }
    // A malformed middle occurrence must not be hidden by either end,
    // even with many independently repeated members.
    let repeated = r#""scenario":"s","bundle":"b","#.repeat(4096);
    let doc = request.replacen(
        '{',
        &format!(r#"{{{repeated}"scenario":false,{repeated}"extra":1,"#),
        1,
    );
    assert_eq!(bind(doc.as_bytes(), G, I).unwrap_err().detail, "malformed");
}
#[test]
fn duplicate_bound_extrema_are_validated_for_each_recognized_kind() {
    let mut r = request();
    r["host"]["domains"][0][2] = json!("domain-placeholder");
    for (kind, low, high, max) in [
        (r#""kind":"Integer""#, r#""1""#, r#""3""#, r#""2""#),
        (r#""kind":"Enum","class":"Mode""#, "1", "3", "2"),
        (
            r#""kind":"Real""#,
            "null",
            r#"{"bits":"4008000000000000","value":3}"#,
            r#"{"bits":"4000000000000000","value":2}"#,
        ),
    ] {
        for (a, b) in [(low, high), (high, low)] {
            let domain = format!(r#"{{{kind},"min":{a},"m\u0069n":{b},"max":{max}}}"#);
            let doc = r.to_string().replace("\"domain-placeholder\"", &domain);
            assert_eq!(
                bind(doc.as_bytes(), G, I).unwrap_err().detail,
                "malformed",
                "{domain}"
            );
        }
    }
}
#[test]
fn object_and_reference_errors_have_stable_precedence() {
    let r = String::from_utf8(R.to_vec()).unwrap();
    let nested = r.replacen("\"kind\":", r#""k\u0069nd":"Real","kind":"#, 1);
    assert_eq!(
        bind(nested.as_bytes(), G, I).unwrap_err().detail,
        "duplicate"
    );
    for (ptr, v, why) in [
        ("/host/uses/0/7", json!(["g", "g"]), "duplicate"),
        ("/host/uses/0/8", json!(["bogus"]), "dangling"),
        ("/host/uses/0/5", json!(["class", "magic"]), "unknown"),
        ("/host/domains/0/2/kind", json!("String"), "unknown"),
        (
            "/host/domains/0/2/min",
            json!({"bits":"0000000000000000","value":1}),
            "malformed",
        ),
        (
            "/host/domains/0/2/min",
            json!([0, "0000000000000000"]),
            "malformed",
        ),
        (
            "/host/derivations",
            json!([["recipe", "urn:x", "D", "missing", null, [], ["c"]]]),
            "dangling",
        ),
        (
            "/host/methods",
            json!([[
                "m",
                "urn:gain.u",
                ["computation", "text"],
                false,
                [["a", "unknown", []]],
                ["c"]
            ]]),
            "unknown",
        ),
        (
            "/host/methods",
            json!([[
                "m",
                "urn:gain.u",
                ["computation", "text"],
                false,
                [["a", "none", []], ["a", "none", []]],
                ["c"]
            ]]),
            "duplicate",
        ),
    ] {
        let mut r = request();
        *r.pointer_mut(ptr).unwrap() = v;
        assert_eq!(bind(&bytes(&r), G, I).unwrap_err().detail, why, "{ptr}");
    }
    let mut r = request();
    r["ignored"] = json!(true);
    r["triples"][0][0] = json!("tx");
    assert_eq!(bind(&bytes(&r), G, I).unwrap_err().detail, "duplicate");
}
