//! Detached declarations exercise the same matcher, never a public catalog override.
use super::*;
use oce_api::semantic::{Claim, Evidence, Source};
use std::io::Write;
const ROOT: &str = "urn:open-control-library:bundle:syn_native";
const X: &str = "urn:example:x";
const N: &str = "urn:example:n";
const AHU: &str = "https://brickschema.org/schema/Brick#Air_Handling_Unit";
const STATUS: &str = "https://brickschema.org/schema/Brick#Operating_Mode_Status";
fn projection(pairs: Vec<(&'static str, Claim)>) -> Projection {
    pairs
        .into_iter()
        .map(|(key, claim)| {
            (
                key,
                Evidence {
                    effective: Some(0),
                    sources: vec![Source {
                        ordinal: 0,
                        provisional: Some(false),
                        claim,
                    }],
                    ..Default::default()
                },
            )
        })
        .collect()
}
fn detached() -> Json {
    let path = format!("{ROOT}.x");
    json!({"schema":"oce/bind/v1","scenario":"enum-equal","bundle":"SYN-NATIVE","root":ROOT,"sources":[],"cxf_sha256":"","index_sha256":"","triples":[["tx",X,TYPE,STATUS],["nx",N,POINT,X],["tn",N,TYPE,AHU]],"proposals":[],"host":{"scope":[["A","unit",N]],"uses":[["ux",path,"A","A",null,["class","equipment"],[null,null,null,null],["fixture","g"],[],[]]],"domains":[["dx",X,{"kind":"Enum","class":"Mode","min":1,"max":6},[null,null,null,null]]],"constraints":[],"pairings":[],"service":[],"populations":[],"feedback":[],"methods":[],"derivations":[],"provided":[]}})
}
fn run(request: Json, proj: &Projection, domain: impl Fn() -> Domain) -> Report {
    let r: Request = serde_json::from_value(request).unwrap();
    let idx = serde_json::from_slice(include_bytes!("../../tests/equipment.json")).unwrap();
    let mut site = Site::new(&r, &idx);
    let defs = r
        .host
        .uses
        .iter()
        .map(|u| {
            (
                &*u.input,
                Native {
                    domain: domain(),
                    quantity: None,
                    unit: None,
                    projection: proj,
                },
            )
        })
        .collect();
    let rows = components(&r, &mut site, defs).unwrap();
    Report {
        bundle: r.bundle,
        direction: "in",
        eligible: rows.iter().all(|r| r.selected.is_some()),
        root: r.root,
        rows,
        scenario: r.scenario,
        request_hash: String::new(),
    }
}
#[test]
fn detached_native_enum_reports() {
    let p = projection(vec![
        ("class", Claim::Text(STATUS.into())),
        ("equipment", Claim::Text(AHU.into())),
    ]);
    for (case, class, max, reason) in [
        ("enum-class", "Other", 6, "wrong-enum"),
        ("enum-range", "Mode", 5, "wrong-bounds"),
        ("enum-equal", "Mode", 6, "unique"),
    ] {
        let mut req = detached();
        req["scenario"] = json!(case);
        req["host"]["domains"][0][2]["class"] = json!(class);
        req["host"]["domains"][0][2]["max"] = json!(max);
        let r = run(req, &p, || Domain::Enum {
            class: "Mode".into(),
            min: 1,
            max: 6,
        });
        let row = &r.rows[0];
        assert_eq!(r.eligible, case == "enum-equal");
        assert_eq!(json!(row.reasons), json!([[reason, X]]));
        assert_eq!(json!(row.facts), json!(["A", "dx", "nx", "tn", "tx", "ux"]));
        assert_eq!(json!(row.sources), json!(["fixture", "g"]));
        writeln!(
            std::io::stdout(),
            "BEGIN_BIND_RESULT {} END_BIND_RESULT",
            json!(r)
        )
        .unwrap();
    }
}
fn boolean() -> Domain {
    Domain::Boolean {}
}
fn pair() -> Json {
    let mut r = detached();
    let h = &mut r["host"];
    h["uses"] = json!([
        [
            "u",
            "urn:i",
            "A",
            "A",
            null,
            ["class"],
            [null, null, null, null],
            ["g"],
            [],
            []
        ],
        [
            "v",
            "urn:j",
            "A",
            "A",
            null,
            ["class"],
            [null, null, null, null],
            ["g"],
            [],
            []
        ]
    ]);
    h["domains"] = json!([["dx",X,{"kind":"Boolean"},[null,null,null,null]],["dy","urn:y",{"kind":"Boolean"},[null,null,null,null]]]);
    h["constraints"] = json!([["r", "pair", "A", ["urn:i", "urn:j"], ["fixture"]]]);
    h["pairings"] = json!([["yes", "r", [X, "urn:y"], true]]);
    r["triples"].as_array_mut().unwrap().extend([
        json!(["ty", "urn:y", TYPE, STATUS]),
        json!(["ny", N, POINT, "urn:y"]),
    ]);
    r["proposals"] = json!([["urn:i", [X]], ["urn:j", ["urn:y"]]]);
    r
}
#[test]
fn pairing_witnesses_only_for_tested_tuples() {
    let p = projection(vec![("class", Claim::Text(STATUS.into()))]);
    let r = pair();
    assert!(run(r.clone(), &p, boolean).eligible);
    for (mutation, why) in [
        ("empty", "no-candidate"),
        ("claim", "missing-claim"),
        ("unknown", "missing-pair"),
        ("negative", "wrong-pair"),
        ("opposed", "fact-conflict"),
    ] {
        let mut q = r.clone();
        let ps = &mut q["host"]["pairings"];
        match mutation {
            "unknown" => *ps = json!([]),
            "opposed" => ps
                .as_array_mut()
                .unwrap()
                .push(json!(["no", "r", [X, "urn:y"], false])),
            "negative" => ps[0][3] = json!(false),
            "claim" => q["host"]["uses"][0][5] = json!(["class", "selector"]),
            _ => q["proposals"][0][1] = json!([]),
        }
        let out = run(q, &p, boolean);
        let (a, b) = (&out.rows[0], &out.rows[1]);
        assert_eq!(a.facts, b.facts);
        assert!(a.reasons.iter().any(|v| v.0 == why));
        assert!(!out.eligible);
        assert_eq!(
            a.facts.contains("yes"),
            matches!(mutation, "opposed" | "negative")
        );
        if matches!(mutation, "empty" | "claim") {
            assert_eq!(json!(b.reasons), json!([["missing-assignment", null]]));
            assert_eq!(a.facts.contains("dx"), mutation == "claim");
        }
    }
}
#[test]
fn three_pairwise_solutions_do_not_make_a_joint_solution() {
    let p = projection(vec![("class", Claim::Text(STATUS.into()))]);
    let mut r = pair();
    r["host"]["uses"].as_array_mut().unwrap().push(json!([
        "w",
        "urn:k",
        "A",
        "A",
        null,
        ["class"],
        [null, null, null, null],
        ["g"],
        [],
        []
    ]));
    r["proposals"] = json!([]);
    r["host"]["constraints"] = json!([
        ["a", "pair", "A", ["urn:i", "urn:j"], []],
        ["b", "pair", "A", ["urn:j", "urn:k"], []],
        ["c", "pair", "A", ["urn:k", "urn:i"], []]
    ]);
    let mut ps = vec![];
    for k in ["a", "b", "c"] {
        for x in [X, "urn:y"] {
            for y in [X, "urn:y"] {
                ps.push(json!([
                    format!("p{}", ps.len()),
                    k,
                    [x, y],
                    (x == y) != (k == "c")
                ]));
            }
        }
    }
    r["host"]["pairings"] = json!(ps);
    let a = run(r.clone(), &p, boolean);
    for row in &a.rows {
        assert_eq!(row.decision, "incompatible");
        assert_eq!(
            row.reasons
                .iter()
                .filter(|v| v.0 == "no-assignment")
                .count(),
            2
        );
        assert!(row.facts.contains("p11"));
    }
    for k in ["constraints", "pairings", "uses", "domains"] {
        r["host"][k].as_array_mut().unwrap().reverse();
    }
    assert_eq!(encode(&a).unwrap(), encode(&run(r, &p, boolean)).unwrap());
}
#[test]
fn inclusive_extension_budget_counts_rejected_attempts() {
    let mut v = Work {
        row: run(detached(), &Projection::default(), boolean)
            .rows
            .remove(0),
        blocked: false,
        choices: vec![local::Choice {
            point: X.into(),
            local: Rejected,
            joint: Rejected,
            recipe: None,
        }],
    };
    let mut n = 1048575;
    let mut try_one = || {
        search(
            std::slice::from_mut(&mut v),
            &[],
            &Site::default(),
            &mut Witness::default(),
            &mut n,
        )
    };
    try_one().unwrap();
    assert_eq!(try_one(), Err(limit("assignments")));
}

mod derivations;
mod exhaustive;
mod host_provided;
mod projections;
#[test]
fn role_scope_and_service_are_independent_of_context() {
    let mut r = pair();
    let p = projection(vec![
        ("class", Claim::Text(STATUS.into())),
        (
            "selector",
            Claim::Role("valve".into(), "same actuator".into()),
        ),
    ]);
    let a = run(r.clone(), &p, boolean);
    assert!(
        a.rows
            .iter()
            .all(|v| v.reasons.iter().any(|k| k.0 == "missing-role"))
    );
    r["host"]["constraints"][0][1] = json!("role");
    assert!(run(r.clone(), &p, boolean).eligible);
    r["host"]["scope"]
        .as_array_mut()
        .unwrap()
        .push(json!(["L", "loop", "urn:loop"]));
    r["host"]["uses"][0][4] = json!("L");
    let out = run(r.clone(), &p, boolean);
    assert_eq!(json!(out.rows[0].reasons), json!([["missing-service", X]]));
    assert!(out.rows[1].reasons.is_empty());
    r["triples"]
        .as_array_mut()
        .unwrap()
        .push(json!(["feeds", N, FEEDS, "urn:loop"]));
    assert!(run(r.clone(), &p, boolean).eligible);
    r["host"]["service"] = json!([["denied", N, "L", false]]);
    let out = run(r, &p, boolean);
    assert_eq!(json!(out.rows[0].reasons), json!([["fact-conflict", X]]));
    assert!(out.rows[1].facts.contains("denied"));
}
#[test]
fn serving_equipment_requires_explicit_service_not_a_part() {
    let mut r = detached();
    let p = projection(vec![
        ("class", Claim::Text(STATUS.into())),
        (
            "selector",
            Claim::Component(AHU.into(), "serving equipment".into()),
        ),
    ]);
    let h = &mut r["host"];
    h["domains"][0][2] = json!({"kind":"Boolean"});
    h["uses"][0][5] = json!(["class"]);
    h["uses"][0][3] = Json::Null;
    h["uses"][0][4] = json!("L");
    h["scope"]
        .as_array_mut()
        .unwrap()
        .push(json!(["L", "loop", "urn:l"]));
    h["service"] = json!([["yes", N, "L", true]]);
    assert!(run(r.clone(), &p, boolean).eligible);
    r["host"]["service"][0][3] = json!(false);
    assert_eq!(
        json!(run(r, &p, boolean).rows[0].reasons),
        json!([["wrong-service", X]])
    );
}
#[test]
fn direct_part_requires_anchor_and_owning_component() {
    let mut r = detached();
    let p = projection(vec![
        ("class", Claim::Text(STATUS.into())),
        ("selector", Claim::Component(AHU.into(), "part".into())),
    ]);
    r["host"]["uses"][0][5] = json!(["class"]);
    r["host"]["domains"][0][2] = json!({"kind":"Boolean"});
    r["host"]["scope"][0][2] = json!("urn:anchor");
    assert_eq!(
        json!(run(r.clone(), &p, boolean).rows[0].reasons),
        json!([["missing-ownership", X]])
    );
    r["triples"]
        .as_array_mut()
        .unwrap()
        .push(json!(["part", "urn:foreign", PART, N]));
    assert_eq!(
        json!(run(r.clone(), &p, boolean).rows[0].reasons),
        json!([["wrong-scope", X]])
    );
    r["triples"][3][1] = json!("urn:anchor");
    assert!(run(r, &p, boolean).eligible);
}
#[test]
fn a_shared_point_is_not_a_distinct_assignment() {
    let p = projection(vec![("class", Claim::Text(STATUS.into()))]);
    let mut q = pair();
    q["host"]["constraints"][0][1] = json!("distinct");
    q["host"]["pairings"] = json!([]);
    assert!(run(q.clone(), &p, boolean).eligible);
    q["proposals"][1][1] = json!([X]);
    let out = run(q, &p, boolean);
    for r in out.rows {
        assert_eq!(
            json!(r.reasons),
            json!([["no-assignment", X], ["wrong-distinct", X]])
        );
    }
}
#[test]
fn integer_interface_order_and_bounds_are_separate_from_native_enum() {
    let p = projection(vec![
        ("class", Claim::Text(STATUS.into())),
        ("equipment", Claim::Text(AHU.into())),
    ]);
    let mut r = detached();
    let interface = json!(["mode", [[1, "a", "A"], [2, "b", "B"]]]);
    r["host"]["uses"][0][6][3] = interface.clone();
    r["host"]["domains"][0][3][3] = interface;
    r["host"]["domains"][0][2] = json!({"kind":"Integer","min":"1","max":"2"});
    let integer = || Domain::Integer {
        min: "0".into(),
        max: "2147483647".into(),
    };
    assert!(run(r.clone(), &p, integer).eligible);
    r["host"]["domains"][0][3][3][1]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(
        json!(run(r.clone(), &p, integer).rows[0].reasons),
        json!([["wrong-enum", X]])
    );
    r["host"]["domains"][0][2]["min"] = json!("0");
    assert_eq!(
        json!(run(r, &p, integer).rows[0].reasons),
        json!([["wrong-bounds", X], ["wrong-enum", X]])
    );
}
