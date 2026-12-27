//! The request contract for a writer in any language: the schema, the fixtures and the reader
//! agree. `requests/cases.json` lists the fixtures, and what each one gets.
use oce_api::{Engine, MAX_CXF_BYTES};
use oce_bind::{MAX_BYTES, REQUEST_SCHEMA, bind, encode};
use serde_json::{Value as J, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
#[path = "request_contract/edits.rs"]
mod edits;
#[path = "request_contract/guide.rs"]
mod guide;
#[path = "request_contract/json_schema.rs"]
mod json_schema;
#[path = "request_contract/large.rs"]
mod large;
use json_schema::Schema;

const TABLES: [&str; 11] = [
    "scope",
    "uses",
    "domains",
    "constraints",
    "pairings",
    "service",
    "populations",
    "feedback",
    "methods",
    "derivations",
    "provided",
];

fn requests() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/requests")
}
fn read(file: &str) -> Vec<u8> {
    let path = requests().join(file);
    fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}
fn parse(file: &str) -> J {
    serde_json::from_slice(&read(file)).unwrap()
}
fn text(v: &J) -> &str {
    v.as_str().unwrap()
}
fn schema() -> Schema {
    Schema::new(REQUEST_SCHEMA)
}

/// A subject and the index, ready to be bound against any request.
struct Bench {
    subject: Vec<u8>,
    index: Vec<u8>,
}
type Refusal = (&'static str, &'static str);
impl Bench {
    fn new(subject: &str) -> Self {
        Self {
            subject: read(subject),
            index: read(text(&parse("cases.json")["index"])),
        }
    }
    fn report(&self, request: &[u8]) -> Result<oce_bind::Report, Refusal> {
        bind(request, &self.subject, &self.index).map_err(|e| (e.code, e.detail))
    }
    fn refusal(&self, request: &J) -> Option<Refusal> {
        self.report(request.to_string().as_bytes()).err()
    }
}

#[test]
fn every_valid_fixture_conforms_and_is_read() {
    let schema = schema();
    for case in parse("cases.json")["valid"].as_array().unwrap() {
        let file = text(&case["file"]);
        assert!(schema.accepts(&parse(file)), "{file}");
        let report = Bench::new(text(&case["subject"])).report(&read(file));
        let report = report.unwrap();
        assert_eq!(report.eligible(), case["eligible"], "{file}");
        // A request that is not eligible lists each refused input, with its reasons.
        let rows = json!(report)["rows"].as_array().unwrap().clone();
        let refused = rows.iter().filter(|row| row["selected"].is_null());
        let refused = refused.map(|row| {
            let codes = row["reasons"].as_array().unwrap().iter().map(|r| &r[0]);
            json!([row["input"], row["decision"], codes.collect::<Vec<_>>()])
        });
        let listed = case.get("refused").cloned().unwrap_or(json!([]));
        assert_eq!(json!(refused.collect::<Vec<_>>()), listed, "{file}");
    }
}

#[test]
fn every_invalid_fixture_is_refused_where_and_why_it_says() {
    let schema = schema();
    let mut seen = BTreeSet::new();
    for case in parse("cases.json")["invalid"].as_array().unwrap() {
        let file = text(&case["file"]);
        let bytes = read(file);
        let stated = (text(&case["code"]), text(&case["detail"]));
        let refusal = Bench::new(text(&case["subject"])).report(&bytes).err();
        assert_eq!(refusal, Some(stated), "{file}");
        let caught_by = match serde_json::from_slice::<J>(&bytes) {
            Err(_) => "json",
            Ok(document) if !schema.accepts(&document) => "schema",
            Ok(_) => "reader",
        };
        assert_eq!(case["caught_by"], caught_by, "{file}");
        seen.insert(stated.1.to_owned());
    }
    // The limits that need a large document are in `one_past_each_limit_names_it`.
    let small = [
        "dangling",
        "duplicate",
        "malformed",
        "mismatch",
        "term-bytes",
        "unknown",
    ];
    assert!(seen.iter().eq(small), "{seen:?}");
}

#[test]
fn the_case_list_names_every_fixture_once() {
    let cases = parse("cases.json");
    let rows = ["valid", "invalid"].map(|k| cases[k].as_array().unwrap().clone());
    let mut listed: Vec<_> = rows
        .concat()
        .iter()
        .map(|c| text(&c["file"]).to_owned())
        .collect();
    listed.sort();
    let mut present = vec!["../request.json".to_owned()];
    for dir in ["", "invalid/"] {
        for entry in fs::read_dir(requests().join(dir)).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            if name.ends_with(".json") && !name.ends_with(".cxf.json") && name != "cases.json" {
                present.push(format!("{dir}{name}"));
            }
        }
    }
    present.sort();
    assert_eq!(listed, present);
}

#[test]
fn unused_tables_are_empty_and_never_absent() {
    // The smallest eligible request uses three host tables.
    let gain = Bench::new("../gain.cxf.json");
    let minimal = parse("../request.json");
    assert_eq!(minimal["proposals"], json!([]));
    for table in TABLES {
        let used = matches!(table, "scope" | "uses" | "domains");
        assert_eq!(minimal["host"][table] != json!([]), used, "{table}");
    }
    // A request that is merely read needs a use for each required input,
    // and the source that use cites.
    let bare = parse("uses-only.json");
    let empty = |v: &J| v.as_array().is_some_and(Vec::is_empty);
    assert!(empty(&bare["triples"]) && empty(&bare["proposals"]));
    for table in TABLES {
        assert_eq!(empty(&bare["host"][table]), table != "uses", "{table}");
    }
    for table in ["/sources", "/host/uses"] {
        let mut r = bare.clone();
        *r.pointer_mut(table).unwrap() = json!([]);
        assert_eq!(gain.refusal(&r), Some(("invalid-request", "dangling")));
    }
    // Leaving a table out, or writing null for it, is never the same.
    let schema = schema();
    let malformed = Some(("invalid-request", "malformed"));
    let top = ["sources", "triples", "proposals"].map(|t| format!("/{t}"));
    for at in top.into_iter().chain(TABLES.map(|t| format!("/host/{t}"))) {
        let mut null = bare.clone();
        *null.pointer_mut(&at).unwrap() = J::Null;
        let mut absent = bare.clone();
        let (parent, table) = at.rsplit_once('/').unwrap();
        let parent = absent.pointer_mut(parent).unwrap().as_object_mut().unwrap();
        parent.remove(table).unwrap();
        for r in [null, absent] {
            assert_eq!(gain.refusal(&r), malformed, "{at}");
            assert!(!schema.accepts(&r), "{at}");
        }
    }
}

#[test]
fn a_subject_without_required_inputs_takes_an_empty_uses_table() {
    let real = json!({"@id": "S231:Real"});
    let subject = json!({"@context": {"S231": "http://data.ashrae.org/S231#"}, "@graph": [
        {"@id": "urn:fixed", "@type": "S231:Block",
         "S231:hasOutput": [{"@id": "urn:fixed.y"}], "S231:containsBlock": [{"@id": "urn:fixed.c"}]},
        {"@id": "urn:fixed.c", "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant",
         "S231:hasParameter": [{"@id": "urn:fixed.c.k"}], "S231:hasOutput": [{"@id": "urn:fixed.c.y"}]},
        {"@id": "urn:fixed.c.k", "@type": "S231:Parameter", "S231:isOfDataType": real,
         "S231:value": {"@value": "2.0", "@type": "http://www.w3.org/2001/XMLSchema#double"}},
        {"@id": "urn:fixed.c.y", "@type": "S231:RealOutput", "S231:isOfDataType": real,
         "S231:isConnectedTo": [{"@id": "urn:fixed.y"}]},
        {"@id": "urn:fixed.y", "@type": "S231:RealOutput", "S231:isOfDataType": real}
    ]})
    .to_string()
    .into_bytes();
    let mut r = parse("uses-only.json");
    r["root"] = json!("urn:fixed");
    r["cxf_sha256"] = json!(format!("{:x}", Sha256::digest(&subject)));
    r["sources"] = json!([]);
    r["host"]["uses"] = json!([]);
    assert!(schema().accepts(&r));
    let bench = Bench {
        subject,
        ..Bench::new("../gain.cxf.json")
    };
    let report = bench.report(r.to_string().as_bytes()).unwrap();
    assert!(report.eligible());
    assert_eq!(json!(report)["rows"], json!([]));
}

#[test]
fn a_role_needs_a_constraint_and_a_pairing_even_for_one_input() {
    let bench = Bench::new("cooling.cxf.json");
    let command = "urn:cooling.pump_command";
    // The reasons for each input that is not decided.
    let undecided = |constraints: J, pairings: J| {
        let mut r = parse("cooling.json");
        r["host"]["constraints"] = constraints;
        r["host"]["pairings"] = pairings;
        let report = bench.report(r.to_string().as_bytes()).unwrap();
        let rows = json!(report)["rows"].as_array().unwrap().clone();
        let open = rows.iter().filter(|row| row["decision"] != "determinate");
        let open: Vec<_> = open
            .map(|row| json!([row["input"], row["decision"], row["reasons"]]))
            .collect();
        assert_eq!(report.eligible(), open.is_empty());
        open
    };
    // No input is related to another. The one whose selector is a role is
    // still refused, and no other.
    assert_eq!(
        undecided(json!([]), json!([])),
        [json!([
            command,
            "insufficient",
            [["missing-role", "urn:site:pump-command"]]
        ])]
    );
    let role = json!([["one-pump", "role", "Pump", [command], ["commissioning"]]]);
    let pairing = |holds: bool| json!([["pump", "one-pump", ["urn:site:pump-command"], holds]]);
    assert!(undecided(role.clone(), pairing(true)).is_empty());
    for pairings in [json!([]), pairing(false)] {
        let open = undecided(role.clone(), pairings);
        assert!(open.len() == 1 && open[0][0] == command, "{open:?}");
    }
}

/// The same JSON value with every object's members in descending order,
/// whitespace between all tokens and every character of a string escaped.
fn respelled(v: &J) -> String {
    let string = |s: &str| {
        let units: String = s.encode_utf16().map(|u| format!("\\u{u:04x}")).collect();
        format!("\"{units}\"")
    };
    match v {
        J::Object(members) => {
            let members: Vec<_> = members
                .iter()
                .rev()
                .map(|(k, v)| format!("{}\t:\r\n {}", string(k), respelled(v)))
                .collect();
            format!("{{ {} }}\n", members.join(" , "))
        }
        J::Array(items) => {
            let items: Vec<_> = items.iter().map(respelled).collect();
            format!("[\t{} ]", items.join("\n,"))
        }
        J::String(s) => string(s),
        _ => v.to_string(),
    }
}

#[test]
fn member_order_and_whitespace_reach_nothing_but_the_request_digest() {
    for case in parse("cases.json")["valid"].as_array().unwrap() {
        let file = text(&case["file"]);
        let bench = Bench::new(text(&case["subject"]));
        let written = read(file);
        let report = bench.report(&written).unwrap();
        let value = parse(file);
        let compact = value.to_string().into_bytes();
        let spaced = respelled(&value).into_bytes();
        let mut engine = Engine::new();
        let _ = engine.load_cxf(&bench.subject).unwrap();
        for other in [compact, spaced] {
            assert_ne!(other, written);
            let again = bench.report(&other).unwrap();
            // The encoded report is the same to the byte.
            assert_eq!(encode(&again).unwrap(), encode(&report).unwrap(), "{file}");
            // A plan is made from the exact bytes its report was made from.
            if report.eligible() {
                let plan = |report: &oce_bind::Report, request: &[u8]| {
                    let plan = report.prepare(&engine, request, &bench.subject, &bench.index);
                    plan.map(|_| ()).map_err(|e| e.detail)
                };
                assert_eq!(plan(&report, &written), Ok(()));
                assert_eq!(plan(&report, &other), Err("mismatch"));
                assert_eq!(plan(&again, &other), Ok(()));
                assert_eq!(plan(&again, &written), Err("mismatch"));
            }
        }
    }
}

#[test]
fn row_order_never_matters_and_order_inside_a_row_can() {
    let bench = Bench::new("cooling.cxf.json");
    let mut r = parse("cooling.json");
    // Three tables of the fixture have one row, which has no order to change.
    for (table, row) in [
        ("/proposals", json!(["urn:cooling.mode", ["urn:site:mode"]])),
        (
            "/host/populations",
            json!(["valves-too", "Loop", ["urn:site:valve-1"]]),
        ),
        (
            "/host/service",
            json!(["hall-service-too", "urn:site:loop", "Hall", true]),
        ),
    ] {
        let rows = r.pointer_mut(table).unwrap().as_array_mut().unwrap();
        rows.push(row);
    }
    let answer = bench.report(r.to_string().as_bytes()).unwrap();
    assert!(answer.eligible());
    let answer = encode(&answer).unwrap();
    let top = ["sources", "triples", "proposals"].map(|t| format!("/{t}"));
    // This request has no provided row. `host_provided.rs` reverses a table of many.
    let host = TABLES.into_iter().filter(|table| *table != "provided");
    for at in top.into_iter().chain(host.map(|t| format!("/host/{t}"))) {
        let mut r = r.clone();
        let rows = r.pointer_mut(&at).unwrap().as_array_mut().unwrap();
        assert!(rows.len() > 1, "{at}");
        rows.reverse();
        let report = bench.report(r.to_string().as_bytes()).unwrap();
        assert_eq!(encode(&report).unwrap(), answer, "{at}");
    }
    // A pairing follows its constraint's inputs. An enumeration is in its
    // declared order, which a use and a delivery must share.
    for at in ["/host/pairings/0/2", "/host/domains/2/3/3/1"] {
        let mut r = r.clone();
        let items = r.pointer_mut(at).unwrap().as_array_mut().unwrap();
        assert_eq!(items.len(), 2, "{at}");
        items.reverse();
        let report = bench.report(r.to_string().as_bytes()).unwrap();
        assert!(!report.eligible(), "{at}");
    }
}

#[test]
fn a_byte_order_mark_and_a_lone_surrogate_are_malformed() {
    let bench = Bench::new("../gain.cxf.json");
    let malformed = ("invalid-request", "malformed");
    let marked = [b"\xef\xbb\xbf".to_vec(), read("../request.json")].concat();
    assert_eq!(bench.report(&marked).unwrap_err(), malformed);
    // An escaped pair is one character, and half of it is none.
    let mut r = parse("../request.json");
    r["scenario"] = json!("TEXT");
    let with = |text: &str| r.to_string().replace("TEXT", text).into_bytes();
    assert!(bench.report(&with("\\ud83d\\udca7")).is_ok());
    for half in ["\\ud83d", "\\udca7"] {
        assert_eq!(bench.report(&with(half)).unwrap_err(), malformed);
    }
}

#[test]
fn one_past_each_limit_names_it() {
    let schema = schema();
    let gain = Bench::new("../gain.cxf.json");
    let minimal = parse("../request.json");
    let limit = |detail| Some(("binding-limit", detail));
    // Whitespace counts towards the document.
    let mut bytes = read("../request.json");
    bytes.resize(MAX_BYTES, b' ');
    assert!(gain.report(&bytes).is_ok());
    bytes.push(b' ');
    assert_eq!(gain.report(&bytes).err(), limit("request-bytes"));
    // The schema states the triple count, and the reader the same one.
    let mut r = minimal.clone();
    let triples = r["triples"].as_array_mut().unwrap();
    for i in triples.len()..16_384 {
        let feeds = "https://brickschema.org/schema/Brick#feeds";
        triples.push(json!([format!("f{i}"), "urn:d", feeds, format!("urn:{i}")]));
    }
    assert!(schema.accepts(&r));
    assert_eq!(gain.refusal(&r), None);
    let triples = r["triples"].as_array_mut().unwrap();
    triples.push(json!(["one-more", "urn:d", triples[3][2], "urn:more"]));
    assert!(!schema.accepts(&r));
    assert_eq!(gain.refusal(&r), limit("triples"));
    // An IRI in two places counts once, and the index's IRIs count too.
    let mut r = minimal;
    let mut terms: BTreeSet<String> = ["urn:gain", "urn:gain.u", "urn:d", "urn:x"]
        .map(str::to_owned)
        .into();
    terms.insert("http://qudt.org/vocab/unit/PERCENT".to_owned());
    for table in [&parse("../equipment.json")["edges"], &r["triples"]] {
        for iri in table.as_array().unwrap().iter().flat_map(|row| {
            let row = row.as_array().unwrap();
            row[row.len().saturating_sub(3)..].iter()
        }) {
            terms.insert(text(iri).to_owned());
        }
    }
    let scope = r["host"]["scope"].as_array_mut().unwrap();
    for i in terms.len()..65_536 {
        scope.push(json!([format!("s{i}"), "unit", format!("urn:{i}")]));
    }
    assert_eq!(gain.refusal(&r), None);
    let scope = r["host"]["scope"].as_array_mut().unwrap();
    scope.push(json!(["again", "site", "urn:d"]));
    assert_eq!(gain.refusal(&r), None);
    let scope = r["host"]["scope"].as_array_mut().unwrap();
    scope.push(json!(["one-more", "site", "urn:more"]));
    assert!(schema.accepts(&r), "only the reader counts IRIs");
    assert_eq!(gain.refusal(&r), limit("terms"));
    // Two inputs that share a constraint are searched together: one attempt
    // for each point of the first, and one for each pair.
    let bench = Bench::new("cooling.cxf.json");
    let mut r = parse("cooling.json");
    let points: Vec<_> = (0..1024).map(|i| format!("urn:point:{i}")).collect();
    let triples = r["triples"].as_array_mut().unwrap();
    for (i, point) in points.iter().enumerate() {
        let (kind, owner) = (triples[4].clone(), triples[5].clone());
        triples.push(json!([format!("type-{i}"), point, kind[2], kind[3]]));
        triples.push(json!([format!("owner-{i}"), owner[1], owner[2], point]));
    }
    r["proposals"] = json!([
        ["urn:cooling.pump_command", points],
        ["urn:cooling.pump_status", points]
    ]);
    assert_eq!(bench.refusal(&r), limit("assignments"));
    // With one point less for the second input the pairs fit exactly. The
    // other inputs have nothing to try, and a blocked input costs nothing.
    r["proposals"][1][1].as_array_mut().unwrap().pop();
    r["proposals"].as_array_mut().unwrap().extend([
        json!(["urn:cooling.water_flow", []]),
        json!(["urn:cooling.mode", []]),
        json!(["urn:cooling.day", []]),
        json!(["urn:cooling.valve_max", []]),
    ]);
    assert_eq!(bench.refusal(&r), None);
}

#[test]
fn the_other_documents_have_limits_of_their_own() {
    let request = read("../request.json");
    let mut bench = Bench::new("../gain.cxf.json");
    bench.subject.resize(MAX_CXF_BYTES + 1, b' ');
    let refusal = bench.report(&request).unwrap_err();
    assert_eq!(refusal, ("binding-limit", "subject-bytes"));
    let mut bench = Bench::new("../gain.cxf.json");
    bench.index.resize(MAX_BYTES + 1, b' ');
    let refusal = bench.report(&request).unwrap_err();
    assert_eq!(refusal, ("binding-limit", "index-bytes"));
}
