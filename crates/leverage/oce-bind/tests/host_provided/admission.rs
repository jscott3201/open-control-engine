//! What the reader refuses about a `provided` row, and the bounds it holds the table to.
use super::*;

const MALFORMED: (&str, &str) = ("invalid-request", "malformed");
const DUPLICATE: (&str, &str) = ("invalid-request", "duplicate");
const UNKNOWN: (&str, &str) = ("invalid-request", "unknown");
const DANGLING: (&str, &str) = ("invalid-request", "dangling");

fn plain() -> Case {
    Case::boolean(&[flag(json!({}))])
}
/// The plain case with one more row in each of these tables.
fn beside(rows: &[(&str, J)]) -> Case {
    let mut case = plain().with("/host/scope", json!([["S", "site", "urn:site:s"]]));
    for (table, row) in rows {
        let table = case.request.pointer_mut(table).unwrap();
        table.as_array_mut().unwrap().push(row.clone());
    }
    case
}
fn constraint(relation: &str) -> (&'static str, J) {
    ("/host/constraints", json!(["r", relation, "S", [X], ["c"]]))
}
fn proposal() -> (&'static str, J) {
    ("/proposals", json!([X, []]))
}
fn method() -> (&'static str, J) {
    let row = json!([
        "m",
        X,
        ["computation", TEXT],
        false,
        [["host", "none", []]],
        ["c"]
    ]);
    ("/host/methods", row)
}
fn recipe() -> (&'static str, J) {
    let groups = json!([[null, "host", "none", []]]);
    (
        "/host/derivations",
        json!(["d", "urn:site:x", "S", "m", null, groups, ["c"]]),
    )
}
fn second(id: &str, input: &str) -> (&'static str, J) {
    (
        "/host/provided",
        json!([id, input, ["computation", TEXT], ["c"]]),
    )
}

#[test]
fn an_empty_text_an_uncited_row_and_a_constrained_input_are_malformed() {
    let case = plain();
    let empty = case.with("/host/provided/0/2/1", json!(""));
    assert_eq!(empty.refusal(), MALFORMED);
    // One space is a text, which is not the claim's.
    let blank = case.with("/host/provided/0/2/1", json!(" "));
    blank.decides("incompatible", &["wrong-derivation"]);
    let uncited = case.with("/host/provided/0/3", json!([]));
    assert_eq!(uncited.refusal(), MALFORMED);
    for relation in ["pair", "role", "distinct"] {
        let case = beside(&[constraint(relation)]);
        assert_eq!(case.refusal(), MALFORMED, "{relation}");
        // The constraint is sound where the input has no row.
        let case = case.with("/host/provided", json!([]));
        assert_eq!(case.report()["rows"][0]["decision"], "insufficient");
    }
}

#[test]
fn a_constraint_names_a_provided_input_at_no_place() {
    // The host provides the first of two inputs, and the site has a point for the second.
    let mut case = plain().repeated(2);
    let (x, y) = (copy(0), copy(1));
    let mut subject: J = serde_json::from_slice(&case.subject).unwrap();
    let nodes = subject["@graph"].as_array_mut().unwrap();
    let node = nodes.iter_mut().find(|node| node["@id"] == y).unwrap();
    let status = json!({"class": STATUS, "provisional": false}).to_string();
    let record = json!({
        "language": "OCE-Point", "version": "1", "format": "application/json", "payload": status
    });
    node["urn:oce:semantic-records"] = json!(json!([record]).to_string());
    case = case.over(&subject).with(
        "/triples",
        json!([
            ["ty", "urn:site:y", TYPE, STATUS],
            ["ny", "urn:site:n", HAS_POINT, "urn:site:y"]
        ]),
    );
    let host = &mut case.request["host"];
    host["scope"] = json!([["S", "site", "urn:site:n"]]);
    host["domains"] = json!([["dy", "urn:site:y", {"kind": "Boolean"}, [null, null, null, null]]]);
    (host["uses"][1][2], host["uses"][1][3]) = (json!("S"), json!("S"));
    host["provided"].as_array_mut().unwrap().pop();
    let rows = |case: &Case| {
        let report = json!(bind(&bytes(&case.request), &case.subject, INDEX).unwrap());
        [0, 1].map(|i| report["rows"][i]["decision"].clone())
    };
    assert_eq!(rows(&case), ["provided", "determinate"]);
    let over = |relation: &str, inputs: &[&String]| {
        let row = json!(["r", relation, "S", inputs, ["c"]]);
        case.with("/host/constraints", json!([row]))
    };
    for relation in ["pair", "role", "distinct"] {
        // The constraint is sound over the other input alone.
        assert_eq!(rows(&over(relation, &[&y]))[0], "provided", "{relation}");
        for inputs in [[&x, &y], [&y, &x]] {
            let refusal = over(relation, &inputs).refusal();
            assert_eq!(refusal, MALFORMED, "{relation} {inputs:?}");
        }
    }
}

#[test]
fn a_second_row_is_found_wherever_it_stands() {
    let case = plain().repeated(3);
    let rows = case.request["host"]["provided"].as_array().unwrap().clone();
    assert!(
        bind(&bytes(&case.request), &case.subject, INDEX)
            .unwrap()
            .eligible()
    );
    let mut again = rows[0].clone();
    again[0] = json!("again");
    for at in 0..=rows.len() {
        let mut rows = rows.clone();
        rows.insert(at, again.clone());
        let refusal = case.with("/host/provided", json!(rows)).refusal();
        assert_eq!(refusal, DUPLICATE, "{at}");
    }
}

#[test]
fn an_input_is_bound_once() {
    for rows in [
        vec![second("py", X)],
        vec![proposal()],
        vec![method()],
        vec![method(), recipe()],
    ] {
        assert_eq!(beside(&rows).refusal(), DUPLICATE, "{rows:?}");
    }
    // A recipe without the method names nothing.
    assert_eq!(beside(&[recipe()]).refusal(), DANGLING);
    // Without the row, each of the last three is sound.
    for rows in [vec![proposal()], vec![method()], vec![method(), recipe()]] {
        let case = beside(&rows).with("/host/provided", json!([]));
        assert_eq!(
            case.report()["rows"][0]["decision"],
            "insufficient",
            "{rows:?}"
        );
    }
}

#[test]
fn a_row_has_an_id_of_its_own_and_cites_a_source_once() {
    let triple = json!([
        "t",
        "urn:site:s",
        TYPE,
        "https://brickschema.org/schema/Brick#Site"
    ]);
    let case = beside(&[("/triples", triple)]);
    case.decides("provided", &["host-declared"]);
    for id in ["g", "t", "S", "ux"] {
        let case = case.with("/host/provided/0/0", json!(id));
        assert_eq!(case.refusal(), DUPLICATE, "{id}");
    }
    let twice = case.with("/host/provided/0/3", json!(["g", "c", "g"]));
    assert_eq!(twice.refusal(), DUPLICATE);
    // An empty id and a reserved one are refused as in any table.
    let empty = case.with("/host/provided/0/0", json!(""));
    assert_eq!(empty.refusal(), MALFORMED);
    let reserved = case.with("/host/provided/0/0", json!("index:0"));
    assert_eq!(reserved.refusal(), UNKNOWN);
}

#[test]
fn the_tag_is_computation_and_nothing_else() {
    for tag in ["function", "Computation", "computation ", "", "provided"] {
        let case = plain().with("/host/provided/0/2/0", json!(tag));
        assert_eq!(case.refusal(), UNKNOWN, "{tag:?}");
    }
    // A function's second entry is no IRI here, since the tag is none that a row can have.
    let function = json!([
        "function",
        "https://w3id.org/open-control/brick#MaximumValue"
    ]);
    assert_eq!(
        plain().with("/host/provided/0/2", function).refusal(),
        UNKNOWN
    );
}

#[test]
fn a_row_needs_the_use_and_the_sources_it_names() {
    // An input without a use, beside the row of the input that has one and without it.
    assert_eq!(
        beside(&[second("py", "urn:flag.other")]).refusal(),
        DANGLING
    );
    let other = plain().with("/host/provided/0/1", json!("urn:flag.other"));
    assert_eq!(other.refusal(), DANGLING);
    let output = plain().with("/host/provided/0/1", json!("urn:flag.y"));
    assert_eq!(output.refusal(), DANGLING);
    let source = plain().with("/host/provided/0/3", json!(["c", "absent"]));
    assert_eq!(source.refusal(), DANGLING);
    let relative = plain().with("/host/provided/0/1", json!("x"));
    assert_eq!(relative.refusal(), MALFORMED);
}

#[test]
fn the_first_kind_of_refusal_that_applies_is_the_answer() {
    // One defect of each kind in the table, and each removed in turn.
    let mut case = beside(&[proposal(), constraint("pair")]);
    case.request["host"]["provided"][0] = json!(["px", X, ["function", "urn:f"], ["absent"]]);
    assert_eq!(case.refusal(), MALFORMED);
    case = case.with("/host/constraints", json!([]));
    assert_eq!(case.refusal(), DUPLICATE);
    case = case.with("/proposals", json!([]));
    assert_eq!(case.refusal(), UNKNOWN);
    case = case.with("/host/provided/0/2", json!(["computation", TEXT]));
    assert_eq!(case.refusal(), DANGLING);
    case = case.with("/host/provided/0/3", json!(["c"]));
    case.decides("provided", &["host-declared"]);
    // An empty text is malformed under an unknown tag too.
    let both = case.with("/host/provided/0/2", json!(["function", ""]));
    assert_eq!(both.refusal(), MALFORMED);
}

/// The refusal, and the one of the same request with one triple too many. A value that is
/// spelled wrong gives way to the count, and a shape that does not decode does not.
fn shape(case: &Case) {
    assert_eq!(case.refusal(), MALFORMED);
    assert_eq!(
        crowded(case).refusal(),
        MALFORMED,
        "{}",
        case.request["host"]["provided"]
    );
}
fn crowded(case: &Case) -> Case {
    let triple = json!(["t", "urn:a", "urn:b", "urn:c"]);
    case.with("/triples", json!(vec![triple; 16_385]))
}

#[test]
fn a_request_of_the_layout_before_the_table_is_refused() {
    // What 0.13.0 read: every other table, and no `provided`.
    let mut before = plain();
    let host = before.request["host"].as_object_mut().unwrap();
    host.remove("provided").unwrap();
    assert_eq!(host.len(), 10);
    shape(&before);
    // The table is a host table, and nowhere else.
    before.request["provided"] = json!([]);
    shape(&before);
    let mut twice = plain();
    twice.request["provided"] = json!([]);
    assert_eq!(twice.refusal(), UNKNOWN);
}

#[test]
fn a_table_or_a_row_of_another_shape_is_malformed_before_anything_is_counted() {
    for table in [J::Null, json!({}), json!("px"), json!(0), json!(true)] {
        shape(&plain().with("/host/provided", table));
    }
    let named =
        json!({"id": "px", "input": X, "operation": ["computation", TEXT], "sources": ["c"]});
    for row in [
        J::Null,
        named,
        json!([]),
        json!("px"),
        json!(["px", X, ["computation", TEXT]]),
        json!(["px", X, ["computation", TEXT], ["c"], null]),
    ] {
        shape(&plain().with("/host/provided/0", row));
    }
    for (at, values) in [
        ("0", vec![J::Null, json!(1), json!(["px"])]),
        ("1", vec![J::Null, json!(1), json!([X])]),
        (
            "2",
            vec![
                J::Null,
                json!(TEXT),
                json!([]),
                json!(["computation"]),
                json!([TEXT, 1]),
                json!(["computation", null]),
                json!(["computation", TEXT, []]),
                json!({"computation": TEXT}),
            ],
        ),
        (
            "3",
            vec![
                J::Null,
                json!("c"),
                json!([null]),
                json!([["c"]]),
                json!({"c": "c"}),
            ],
        ),
    ] {
        for value in values {
            shape(&plain().with(&format!("/host/provided/0/{at}"), value));
        }
    }
    // Wrong values in a sound shape: the count comes first.
    for (at, value) in [
        ("2/1", json!("")),
        ("3", json!([])),
        ("1", json!("x")),
        ("0", json!("")),
    ] {
        let case = plain().with(&format!("/host/provided/0/{at}"), value);
        assert_eq!(case.refusal(), MALFORMED);
        assert_eq!(
            crowded(&case).refusal(),
            ("binding-limit", "triples"),
            "{at}"
        );
    }
}

#[test]
fn a_repeated_table_is_read_whole_before_it_is_refused() {
    let case = plain();
    let text = case.request.to_string();
    let table = format!("\"provided\":{}", case.request["host"]["provided"]);
    assert!(text.contains(&table));
    for (other, expected) in [
        ("[]", DUPLICATE),
        ("null", MALFORMED),
        ("[[\"py\"]]", MALFORMED),
        (r#"[["py","x",["computation","t"],["c"]]]"#, MALFORMED),
    ] {
        let other = format!(r#""pr\u006fvided":{other}"#);
        for pair in [format!("{table},{other}"), format!("{other},{table}")] {
            let request = text.replacen(&table, &pair, 1);
            let error = bind(request.as_bytes(), &case.subject, INDEX).unwrap_err();
            assert_eq!((error.code, error.detail), expected, "{pair}");
        }
    }
}

#[test]
fn the_table_is_held_to_the_limits_of_the_request() {
    let long = |n: usize| format!("urn:{}", "n".repeat(n - 4));
    let case = plain().with("/host/provided/0/1", json!(long(1024)));
    assert_eq!(case.refusal(), DANGLING);
    let case = plain().with("/host/provided/0/1", json!(long(1025)));
    assert_eq!(case.refusal(), ("binding-limit", "term-bytes"));
    // An IRI of the table counts as any other, once however often it is written. The index has
    // some already, and the root and the input's use two.
    let index: J = serde_json::from_slice(INDEX).unwrap();
    let pairs = index["edges"].as_array().unwrap();
    let classes: std::collections::BTreeSet<_> = pairs
        .iter()
        .flat_map(|pair| pair.as_array().unwrap())
        .map(J::to_string)
        .collect();
    let rows = |n: usize| -> Vec<J> {
        (0..n)
            .map(|i| {
                json!([
                    format!("p{i}"),
                    format!("urn:{i}"),
                    ["computation", "t"],
                    ["c"]
                ])
            })
            .collect()
    };
    let fits = 65_536 - classes.len() - 2;
    let mut full = rows(fits);
    full.push(json!(["again", X, ["computation", "t"], ["c"]]));
    let case = plain().with("/host/provided", json!(full));
    assert_eq!(case.refusal(), DANGLING);
    let case = plain().with("/host/provided", json!(rows(fits + 1)));
    assert_eq!(case.refusal(), ("binding-limit", "terms"));
    // The document has one size, whatever fills it.
    let text = case.with("/host/provided", json!([]));
    let used = bytes(&text.request).len();
    let row = |n: usize| json!([["px", X, ["computation", "t".repeat(n)], ["c"]]]);
    let spare = MAX_BYTES - used - (bytes(&row(1)).len() - 3);
    let case = plain().with("/host/provided", row(spare));
    assert_eq!(bytes(&case.request).len(), MAX_BYTES);
    case.decides("incompatible", &["wrong-derivation"]);
    let case = plain().with("/host/provided", row(spare + 1));
    assert_eq!(case.refusal(), ("binding-limit", "request-bytes"));
}
