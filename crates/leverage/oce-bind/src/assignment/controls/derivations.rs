//! Controlled recipe changes, one stage at a time. Outputs are never directly owned.
use super::*;
const MAX: &str = "https://w3id.org/open-control/brick#MaximumValue";
const SENSOR: &str = "https://brickschema.org/schema/Brick#Valve_Position_Sensor";
const COMMAND: &str = "https://brickschema.org/schema/Brick#Valve_Position_Command";
fn base() -> Json {
    let mut r = detached();
    r["triples"] = json!([
        ["tn", N, TYPE, AHU],
        ["tx", X, TYPE, STATUS],
        ["tp", "urn:p", TYPE, SENSOR],
        ["tq", "urn:q", TYPE, COMMAND],
        ["ap", "urn:a", POINT, "urn:p"],
        ["bq", "urn:b", POINT, "urn:q"]
    ]);
    let h = &mut r["host"];
    let path = h["uses"][0][1].clone();
    h["domains"][0][2] = json!({"kind":"Boolean"});
    h["methods"] = json!([[
        "method",
        path,
        ["function", MAX],
        true,
        [["a", "none", [SENSOR]], ["b", "feedback-absent", [COMMAND]]],
        ["fixture"]
    ]]);
    h["populations"] = json!([["pop", "A", ["urn:a", "urn:b"]]]);
    h["feedback"] = json!([["fb", "pop", "urn:b", false]]);
    h["derivations"] = json!([[
        "recipe",
        X,
        "A",
        "method",
        "pop",
        [
            ["urn:a", "a", "none", ["urn:p"]],
            ["urn:b", "b", "feedback-absent", ["urn:q"]]
        ],
        ["fixture"]
    ]]);
    r
}
fn derived(d: Claim) -> Projection {
    projection(vec![
        ("class", Claim::Text(STATUS.into())),
        ("equipment", Claim::Text(AHU.into())),
        ("derivation", d),
    ])
}
fn mixed() -> Projection {
    derived(Claim::Function(
        MAX.into(),
        vec![COMMAND.into(), SENSOR.into()],
    ))
}
#[test]
fn serving_output_does_not_authorize_unanchored_scalar_sources() {
    let mut r = base();
    let h = &mut r["host"];
    h["uses"][0][3] = Json::Null;
    h["uses"][0][4] = json!("L");
    h["scope"]
        .as_array_mut()
        .unwrap()
        .push(json!(["L", "loop", "urn:l"]));
    h["service"] = json!([["served", N, "L", true]]);
    h["methods"][0][2] = json!(["computation", "lookup"]);
    h["methods"][0][3] = json!(false);
    h["methods"][0][4] = json!([["lookup", "none", [SENSOR]]]);
    h["derivations"][0][4] = Json::Null;
    h["derivations"][0][5] = json!([[null, "lookup", "none", ["urn:p"]]]);
    let serving = |inputs| {
        projection(vec![
            ("class", Claim::Text(STATUS.into())),
            ("equipment", Claim::Text(AHU.into())),
            (
                "selector",
                Claim::Component(AHU.into(), "serving equipment".into()),
            ),
            ("derivation", Claim::Computation("lookup".into(), inputs)),
        ])
    };
    let p = serving(vec![SENSOR.into()]);
    let out = run(r.clone(), &p, boolean);
    assert!(!out.eligible());
    assert_eq!(out.rows[0].decision, "insufficient");
    assert_eq!(json!(out.rows[0].reasons), json!([["missing-scope", X]]));
    for (slot, replacement, decision, reason) in [
        (1, "urn:elsewhere", "insufficient", "missing-class"),
        (3, COMMAND, "incompatible", "wrong-class"),
    ] {
        let mut untyped = r.clone();
        untyped["triples"][2][slot] = json!(replacement);
        let out = run(untyped, &p, boolean);
        assert_eq!(out.rows[0].decision, decision);
        assert_eq!(json!(out.rows[0].reasons), json!([[reason, X]]));
    }
    let mut calendar = r.clone();
    calendar["host"]["methods"][0][4][0][2] = json!([]);
    calendar["host"]["derivations"][0][5][0][3] = json!([]);
    assert!(run(calendar, &serving(vec![]), boolean).eligible());
    let mut missing = r.clone();
    missing["triples"][4][3] = json!("urn:elsewhere");
    assert_eq!(
        json!(run(missing, &p, boolean).rows[0].reasons),
        json!([["missing-ownership", X], ["missing-scope", X]])
    );
    r["host"]["uses"][0][3] = json!("A");
    assert_eq!(
        json!(run(r.clone(), &p, boolean).rows[0].reasons),
        json!([["wrong-ownership", X]])
    );
    r["triples"][4][1] = json!(N);
    assert!(run(r, &p, boolean).eligible());
}
#[test]
fn aggregate_stages_stop_without_cascades() {
    let p = mixed();
    let ok = run(base(), &p, boolean);
    assert_eq!(json!(ok.rows[0].selected), json!({"derivation":"recipe"}));
    assert_eq!(
        json!(ok.rows[0].facts),
        json!([
            "A", "ap", "bq", "dx", "fb", "method", "pop", "recipe", "tn", "tp", "tq", "tx", "ux"
        ])
    );
    for (ptr, value, code) in [
        ("/host/derivations", json!([]), "missing-derivation"),
        ("/host/methods/0/3", json!(false), "wrong-derivation"),
        ("/host/derivations/0/4", Json::Null, "missing-population"),
        (
            "/host/populations/0/2",
            json!(["urn:b"]),
            "wrong-population",
        ),
        (
            "/host/derivations/0/5/1/0",
            json!("urn:a"),
            "wrong-population",
        ),
        (
            "/host/derivations/0/5/0/1",
            json!("unknown"),
            "wrong-derivation",
        ),
        ("/host/derivations/0/5/0/3", json!([]), "wrong-derivation"),
        (
            "/host/methods/0/4/0/2",
            json!(["urn:other"]),
            "wrong-derivation",
        ),
        ("/triples/2/3", json!(COMMAND), "wrong-class"),
        ("/triples/2/1", json!("urn:other"), "missing-class"),
        ("/triples/4/3", json!("urn:other"), "missing-ownership"),
        ("/triples/4/1", json!("urn:b"), "wrong-ownership"),
        ("/host/feedback", json!([]), "missing-feedback"),
        ("/host/feedback/0/3", json!(true), "wrong-feedback"),
        (
            "/host/feedback",
            json!([
                ["fb", "pop", "urn:b", false],
                ["opposed", "pop", "urn:b", true]
            ]),
            "fact-conflict",
        ),
    ] {
        let mut r = base();
        *r.pointer_mut(ptr).unwrap() = value;
        let out = run(r, &p, boolean);
        assert_eq!(json!(out.rows[0].reasons), json!([[code, X]]), "{ptr}");
        assert!(!out.eligible);
    }
}
#[test]
fn fallback_depends_on_claim_union_even_when_host_omits_sensor() {
    let mut r = base();
    r["host"]["methods"][0][4] = json!([["b", "none", [COMMAND]]]);
    r["host"]["derivations"][0][5] = json!([
        ["urn:a", "b", "none", ["urn:p"]],
        ["urn:b", "b", "none", ["urn:q"]]
    ]);
    r["triples"][2][3] = json!(COMMAND);
    r["host"]["feedback"] = json!([]);
    assert_eq!(
        json!(run(r.clone(), &mixed(), boolean).rows[0].reasons),
        json!([["wrong-derivation", X]])
    );
    let p = derived(Claim::Function(MAX.into(), vec![COMMAND.into()]));
    assert!(run(r, &p, boolean).eligible);
}
#[test]
fn commissioned_scalar_alternatives_and_exact_prose() {
    let mut r = base();
    let path = r["host"]["uses"][0][1].clone();
    r["triples"][4][1] = json!(N);
    r["host"]["methods"] = json!([[
        "m",
        path,
        ["function", "urn:lookup"],
        false,
        [["proxy", "none", [COMMAND]], ["lookup", "none", [SENSOR]]],
        []
    ]]);
    r["host"]["derivations"] = json!([[
        "recipe",
        X,
        "A",
        "m",
        null,
        [[null, "lookup", "none", ["urn:p"]]],
        []
    ]]);
    let p = derived(Claim::Function(
        "urn:lookup".into(),
        vec![SENSOR.into(), COMMAND.into()],
    ));
    assert!(run(r.clone(), &p, boolean).eligible);
    let mut unknown = r.clone();
    unknown["host"]["uses"][0][3] = Json::Null;
    let out = run(unknown.clone(), &p, boolean);
    assert_eq!(out.rows[0].decision, "insufficient");
    assert_eq!(json!(out.rows[0].reasons), json!([["missing-scope", X]]));
    unknown["triples"][4][3] = json!("urn:elsewhere");
    assert_eq!(
        json!(run(unknown.clone(), &p, boolean).rows[0].reasons),
        json!([["missing-ownership", X], ["missing-scope", X]])
    );
    unknown["triples"][2][3] = json!(COMMAND);
    let out = run(unknown, &p, boolean);
    assert_eq!(out.rows[0].decision, "incompatible");
    assert_eq!(
        json!(out.rows[0].reasons),
        json!([["missing-scope", X], ["wrong-class", X]])
    );
    let mut foreign = r.clone();
    foreign["triples"][4][1] = json!("urn:other");
    assert_eq!(
        json!(run(foreign, &p, boolean).rows[0].reasons),
        json!([["wrong-ownership", X]])
    );
    r["host"]["derivations"][0][5][0][3] = json!(["urn:p", "urn:q"]);
    assert!(!run(r.clone(), &p, boolean).eligible);
    for cs in [vec![], vec![SENSOR.to_string()]] {
        let points = if cs.is_empty() { vec![] } else { vec!["urn:p"] };
        let policy = "Civil date at this site";
        r["host"]["methods"][0][2] = json!(["computation", policy]);
        r["host"]["methods"][0][4] = json!([["calendar", "none", cs]]);
        r["host"]["derivations"][0][5] = json!([[null, "calendar", "none", points]]);
        let p = derived(Claim::Computation(policy.into(), cs));
        assert!(run(r.clone(), &p, boolean).eligible);
        r["host"]["methods"][0][2][1] = json!("UTC");
        assert!(!run(r.clone(), &p, boolean).eligible);
    }
}
