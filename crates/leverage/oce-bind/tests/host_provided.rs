//! Inputs that the host computes, with no building point behind them. One case for each row of
//! the two tables in "Inputs that the host provides" of the Library's binding exchange.
use oce_api::{Engine, Value};
use oce_bind::{INDEX_SHA256, MAX_BYTES, bind, encode};
use serde_json::{Value as J, json};
use sha2::{Digest, Sha256};
#[path = "host_provided/admission.rs"]
mod admission;

const INDEX: &[u8] = include_bytes!("equipment.json");
const COMMISSIONING: &[u8] = include_bytes!("commissioning.txt");
const X: &str = "urn:flag.x";
const TEXT: &str = "True when the host missed no scheduled frame since the previous one";
const SOFTWARE: &str = "https://w3id.org/open-control/brick#SoftwareSignal";
const DERIVED: &str = "https://w3id.org/open-control/brick#DerivedSignal";
const STATUS: &str = "https://brickschema.org/schema/Brick#Occupied_Mode_Status";
const AHU: &str = "https://brickschema.org/schema/Brick#Air_Handling_Unit";
const TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const HAS_POINT: &str = "https://brickschema.org/schema/Brick#hasPoint";

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn bytes(v: &J) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

/// One subject and the request that binds its input `x` by the row `px`.
#[derive(Clone)]
struct Case {
    subject: Vec<u8>,
    request: J,
}
/// The input that `Case::repeated` names for this copy.
fn copy(i: usize) -> String {
    format!("urn:flag.i{i}_x")
}
/// The claims of a frame continuity flag, with `changes` merged into them. A null removes one.
fn flag(changes: J) -> J {
    let mut claims = json!({
        "class": SOFTWARE,
        "derivation": {"computation": TEXT, "inputs": []},
        "provisional": false
    });
    let members = claims.as_object_mut().unwrap();
    for (key, value) in changes.as_object().unwrap() {
        members.insert(key.clone(), value.clone());
        if value.is_null() {
            members.remove(key);
        }
    }
    claims
}
impl Case {
    /// A Boolean input with these claims, one record for each.
    fn boolean(records: &[J]) -> Self {
        Self::new("Boolean", "Logical.Not", json!({}), records)
    }
    /// A Real input, with what the graph itself states about it.
    fn real(graph: J, records: &[J]) -> Self {
        Self::new("Real", "Reals.Abs", graph, records)
    }
    fn new(kind: &str, block: &str, graph: J, records: &[J]) -> Self {
        let class = format!("http://example.org#Buildings.Controls.OBC.CDL.{block}");
        let data = json!({"@id": format!("S231:{kind}")});
        let port = |id: &str, way: &str, to: Option<&str>| {
            let mut port = json!({
                "@id": id, "@type": format!("S231:{kind}{way}"), "S231:isOfDataType": data
            });
            if let Some(to) = to {
                port["S231:isConnectedTo"] = json!([{"@id": to}]);
            }
            port
        };
        let mut input = port(X, "Input", Some("urn:flag.b.u"));
        for (key, value) in graph.as_object().unwrap() {
            input[key] = value.clone();
        }
        let records: Vec<_> = records
            .iter()
            .map(|claims| {
                json!({
                    "language": "OCE-Point", "version": "1", "format": "application/json",
                    "payload": claims.to_string()
                })
            })
            .collect();
        input["urn:oce:semantic-records"] = json!(json!(records).to_string());
        let subject = bytes(&json!({
            "@context": {"S231": "http://data.ashrae.org/S231#"},
            "@graph": [
                {"@id": "urn:flag", "@type": "S231:Block",
                 "S231:hasInput": [{"@id": X}], "S231:hasOutput": [{"@id": "urn:flag.y"}],
                 "S231:containsBlock": [{"@id": "urn:flag.b"}]},
                {"@id": "urn:flag.b", "@type": class,
                 "S231:hasInput": [{"@id": "urn:flag.b.u"}],
                 "S231:hasOutput": [{"@id": "urn:flag.b.y"}]},
                port("urn:flag.b.u", "Input", None),
                port("urn:flag.b.y", "Output", Some("urn:flag.y")),
                input,
                port("urn:flag.y", "Output", None)
            ]
        }));
        let request = json!({
            "schema": "oce/bind/v1", "scenario": "provided", "bundle": "flag", "root": "urn:flag",
            "cxf_sha256": digest(&subject), "index_sha256": INDEX_SHA256,
            "sources": [
                ["g", "flag.cxf.json", digest(&subject)],
                ["c", "commissioning.txt", digest(COMMISSIONING)]
            ],
            "triples": [], "proposals": [],
            "host": {
                "scope": [], "domains": [], "constraints": [], "pairings": [], "service": [],
                "populations": [], "feedback": [], "methods": [], "derivations": [],
                "uses": [["ux", X, null, null, null, ["class"], [null, null, null, null],
                          ["g"], [], []]],
                "provided": [["px", X, ["computation", TEXT], ["c"]]]
            }
        });
        Self { subject, request }
    }
    /// The same case over another subject, cited by its digest.
    fn over(&self, subject: &J) -> Self {
        let mut case = self.clone();
        case.subject = bytes(subject);
        case.request["cxf_sha256"] = json!(digest(&case.subject));
        case.request["sources"][0][2] = json!(digest(&case.subject));
        case
    }
    /// The same input `n` times, as `copy(0)` and so on, with a use and a row for each.
    fn repeated(&self, n: usize) -> Self {
        let subject: J = serde_json::from_slice(&self.subject).unwrap();
        let (top, parts) = subject["@graph"].as_array().unwrap().split_first().unwrap();
        let copies = |v: &J| -> Vec<J> {
            let text = v.to_string();
            let copy = |i| text.replace("urn:flag.", &format!("urn:flag.i{i}_"));
            let copies = (0..n).map(|i| serde_json::from_str::<Vec<J>>(&copy(i)).unwrap());
            copies.flatten().collect()
        };
        let mut top = top.clone();
        for list in ["S231:hasInput", "S231:hasOutput", "S231:containsBlock"] {
            top[list] = json!(copies(&top[list]));
        }
        let graph = [vec![top], copies(&json!(parts))].concat();
        let mut case = self.over(&json!({"@context": subject["@context"], "@graph": graph}));
        for (table, id) in [("uses", "u"), ("provided", "p")] {
            let row = case.request["host"][table][0].clone();
            let rows = (0..n).map(|i| {
                let mut row = row.clone();
                row[0] = json!(format!("{id}{i}"));
                row[1] = json!(copy(i));
                row
            });
            case.request["host"][table] = rows.collect();
        }
        case
    }
    /// The same case with one place in the request replaced.
    fn with(&self, at: &str, value: J) -> Self {
        let mut case = self.clone();
        *case.request.pointer_mut(at).unwrap() = value;
        case
    }
    /// The same case with the row's text not the claim's.
    fn other_text(&self) -> Self {
        self.with("/host/provided/0/2/1", json!("Another computation"))
    }
    /// The report. Every table in the reverse order gives the same bytes.
    fn report(&self) -> J {
        let report = bind(&bytes(&self.request), &self.subject, INDEX).unwrap();
        let mut request = self.request.clone();
        for table in ["sources", "triples", "proposals"] {
            request[table].as_array_mut().unwrap().reverse();
        }
        for rows in request["host"].as_object_mut().unwrap().values_mut() {
            rows.as_array_mut().unwrap().reverse();
        }
        let reversed = bind(&bytes(&request), &self.subject, INDEX).unwrap();
        assert_eq!(encode(&reversed).unwrap(), encode(&report).unwrap());
        let rows = json!(report)["rows"].as_array().unwrap().len();
        let refused = report.refusals().count();
        assert_eq!((rows, report.eligible()), (1, refused == 0));
        json!(report)
    }
    /// The one row. No answer of a provided input has a candidate or a lead, and every reason
    /// is about the input itself.
    fn row(&self) -> J {
        let row = self.report()["rows"][0].clone();
        assert_eq!(row["input"], X);
        assert_eq!(row["candidates"], json!([]));
        assert_eq!(row["leads"], json!([]));
        for reason in row["reasons"].as_array().unwrap() {
            assert_eq!(reason[1], J::Null);
        }
        row
    }
    fn decides(&self, decision: &str, reasons: &[&str]) {
        let row = self.row();
        let codes: Vec<_> = row["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| &r[0])
            .collect();
        assert_eq!(
            (&row["decision"], json!(codes)),
            (&json!(decision), json!(reasons))
        );
        let selected = match decision {
            "provided" => json!({"provided": "px"}),
            _ => J::Null,
        };
        assert_eq!(row["selected"], selected);
        assert_eq!(self.report()["eligible"], decision == "provided");
    }
    fn refusal(&self) -> (&'static str, &'static str) {
        let error = bind(&bytes(&self.request), &self.subject, INDEX).unwrap_err();
        (error.code, error.detail)
    }
}
/// The claim that makes an input's selector a role.
fn role() -> J {
    json!({"name": "sample gate", "binds": "the flag of the same rule"})
}

#[test]
fn a_flag_rests_on_the_declaration_of_the_host() {
    let case = Case::boolean(&[flag(json!({"sourceUnit": "bool"}))]);
    assert_eq!(
        case.report(),
        json!({
            "scenario": "provided", "bundle": "flag", "root": "urn:flag", "direction": "in",
            "eligible": true,
            "rows": [{
                "input": X, "candidates": [], "leads": [],
                "decision": "provided", "selected": {"provided": "px"},
                "reasons": [["host-declared", null]],
                "claims": [
                    ["class", 0, 0, [[0, 0, false, {"kind": "text", "value": SOFTWARE}]]],
                    ["equipment", null, null, []],
                    ["selector", null, null, []],
                    ["sourceUnit", 0, 0, [[0, 0, false, {"kind": "text", "value": "bool"}]]],
                    ["unit", null, null, []],
                    ["derivation", 0, 0, [[0, 0, false,
                        {"kind": "computation", "computation": TEXT, "inputs": []}]]]
                ],
                "facts": ["px", "ux"], "sources": ["c", "g"]
            }]
        })
    );
}

// Step 1. Everything behind the claims is wrong as well, and no answer says so.
#[test]
fn a_gap_in_the_claims_is_the_whole_answer() {
    let tentative = flag(json!({"class": STATUS, "role": role(), "provisional": true}));
    let unflagged = flag(json!({"class": STATUS, "role": role(), "provisional": null}));
    let confirmed = flag(json!({"class": STATUS, "role": role()}));
    let conflicting = flag(json!({"class": DERIVED, "role": role()}));
    let unclassed = flag(json!({"class": null, "role": role()}));
    let underived = flag(json!({"class": STATUS, "derivation": null, "role": role()}));
    for (records, reasons) in [
        (vec![unclassed], &["no-confirmed-mapping"][..]),
        (vec![confirmed.clone(), conflicting], &["claim-conflict"]),
        (vec![tentative.clone()], &["provisional"]),
        (vec![unflagged.clone()], &["unspecified"]),
        // Every reason of the step, not the first one.
        (vec![tentative, unflagged], &["provisional", "unspecified"]),
        (vec![underived], &["missing-claim"]),
    ] {
        let case = Case::boolean(&records).other_text();
        case.decides("insufficient", reasons);
        // A Real without a requirement is in the next step.
        Case::real(json!({}), &records).decides("insufficient", reasons);
    }
    // A field that the use asks for, and the record does not state.
    let case = Case::boolean(&[confirmed]).other_text();
    let fields = json!(["class", "unit", "derivation"]);
    let case = case.with("/host/uses/0/5", fields);
    case.decides("insufficient", &["missing-claim"]);
}

#[test]
fn a_provided_input_needs_a_derivation_whether_or_not_its_use_lists_one() {
    let case = Case::boolean(&[flag(json!({"derivation": null}))]);
    for fields in [json!(["class"]), json!(["class", "derivation"])] {
        let case = case.with("/host/uses/0/5", fields);
        case.decides("insufficient", &["missing-claim"]);
    }
    // Without the row it is an ordinary input again, whose claims are complete.
    let discovered = case.with("/host/provided", json!([])).row();
    assert_eq!(discovered["reasons"], json!([["no-candidate", null]]));
}

// Step 2. The class and the text are wrong as well.
#[test]
fn a_gap_in_the_requirements_comes_before_the_class() {
    let records = [flag(
        json!({"class": STATUS, "sourceUnit": "1", "role": role()}),
    )];
    let case = Case::real(json!({}), &records).other_text();
    let (quantity, scale) = ("missing-quantity-requirement", "missing-scale-requirement");
    for (stated, cited, reasons) in [
        (
            json!([null, null]),
            [json!([]), json!([])],
            &[quantity, scale][..],
        ),
        (json!([null, "1"]), [json!([]), json!(["g"])], &[quantity]),
        (
            json!(["dimensionless", null]),
            [json!(["g"]), json!([])],
            &[scale],
        ),
        // Stated and not cited is no requirement either.
        (
            json!(["dimensionless", "1"]),
            [json!([]), json!(["g"])],
            &[quantity],
        ),
        (
            json!(["dimensionless", "1"]),
            [json!(["g"]), json!([])],
            &[scale],
        ),
        // The claim says 1.
        (
            json!(["dimensionless", "%"]),
            [json!(["g"]), json!(["g"])],
            &["fact-conflict"],
        ),
        (
            json!([null, "%"]),
            [json!([]), json!(["g"])],
            &["fact-conflict", quantity],
        ),
        (
            json!(["dimensionless", "1"]),
            [json!(["g"]), json!(["g"])],
            &["wrong-class"],
        ),
    ] {
        let decision = if reasons == ["wrong-class"] {
            "incompatible"
        } else {
            "insufficient"
        };
        let [quantity, scale] = cited;
        let case = case
            .with("/host/uses/0/6", json!([stated[0], stated[1], null, null]))
            .with("/host/uses/0/8", quantity)
            .with("/host/uses/0/9", scale);
        case.decides(decision, reasons);
    }
    // The graph's own quantity and unit are requirements too.
    let graph = json!({"S231:quantity": "Efficiency", "S231:unit": "1"});
    let case = Case::real(graph, &[flag(json!({}))])
        .with("/host/uses/0/6", json!(["Efficiency", "%", null, null]))
        .with("/host/uses/0/8", json!(["g"]))
        .with("/host/uses/0/9", json!(["g"]));
    case.decides("insufficient", &["fact-conflict"]);
    case.with("/host/uses/0/6/1", json!("1"))
        .decides("provided", &["host-declared"]);
    // No kind but Real needs a quantity, and every kind keeps what is stated.
    let case = Case::boolean(&[flag(json!({"class": STATUS, "sourceUnit": "bool"}))]);
    let case = case.with("/host/uses/0/6/1", json!("%"));
    case.decides("insufficient", &["fact-conflict"]);
}

// Step 3. The text is wrong and a role is claimed as well.
#[test]
fn only_a_software_signal_passes_and_every_other_class_is_wrong() {
    let brick = |name: &str| format!("https://brickschema.org/schema/Brick#{name}");
    for class in [
        STATUS.to_owned(),
        DERIVED.to_owned(),
        // The parent of the software signals, and a class below the derived ones.
        brick("Point"),
        "https://w3id.org/open-control/brick#Max_Zone_Damper_Position".to_owned(),
        // Names a reader could take for the class, or for one below it.
        brick("SoftwareSignal"),
        format!("{SOFTWARE}s"),
        "https://w3id.org/open-control/brick#softwaresignal".to_owned(),
        "https://w3id.org/open-control/brick#Observation_Continuity".to_owned(),
    ] {
        let case = Case::boolean(&[flag(json!({"class": class, "role": role()}))]).other_text();
        case.decides("incompatible", &["wrong-class"]);
        assert_eq!(case.row()["facts"], json!(["px", "ux"]), "{class}");
    }
    // An equipment class has pairs in the index, and each one reached is cited.
    let case = Case::boolean(&[flag(json!({"class": brick("Zone_Damper")}))]);
    case.decides("incompatible", &["wrong-class"]);
    let index: J = serde_json::from_slice(INDEX).unwrap();
    let mut above = vec![brick("Zone_Damper")];
    let mut cited = vec!["px".to_owned(), "ux".to_owned()];
    while let Some(class) = above.pop() {
        for (i, pair) in index["edges"].as_array().unwrap().iter().enumerate() {
            if pair[0] == class {
                above.push(pair[1].as_str().unwrap().to_owned());
                cited.push(format!("index:{i}"));
            }
        }
    }
    cited.sort();
    cited.dedup();
    assert!(cited.len() > 3, "{cited:?}");
    assert_eq!(case.row()["facts"], json!(cited));
}

// Step 4. The class passes from here on.
#[test]
fn the_derivation_and_the_role_are_judged_together() {
    let function = json!({"function": "urn:site:expected", "inputs": [STATUS]});
    let inputs = json!({"computation": TEXT, "inputs": [STATUS]});
    for derivation in [function, inputs] {
        let case = Case::boolean(&[flag(json!({"derivation": derivation}))]);
        case.decides("incompatible", &["wrong-derivation"]);
        let case = Case::boolean(&[flag(json!({"derivation": derivation, "role": role()}))]);
        case.decides("incompatible", &["has-role", "wrong-derivation"]);
    }
    let plain = Case::boolean(&[flag(json!({}))]);
    // The text is compared exactly.
    for text in [
        &format!("{TEXT} "),
        &format!("{TEXT}."),
        &TEXT.to_uppercase(),
        &TEXT[1..],
    ] {
        let case = plain.with("/host/provided/0/2/1", json!(text));
        case.decides("incompatible", &["wrong-derivation"]);
    }
    let roles = Case::boolean(&[flag(json!({"role": role()}))]);
    roles.decides("incompatible", &["has-role"]);
    roles
        .other_text()
        .decides("incompatible", &["has-role", "wrong-derivation"]);
}

#[test]
fn a_role_in_any_record_is_a_role() {
    let component = json!({
        "component": "https://brickschema.org/schema/Brick#Supply_Fan", "relation": "part"
    });
    let place = json!({"belonging": "site"});
    for confirmed in [component, place] {
        let confirmed = flag(confirmed);
        Case::boolean(std::slice::from_ref(&confirmed)).decides("provided", &["host-declared"]);
        for provisional in [json!(true), J::Null] {
            let other = flag(json!({"role": role(), "provisional": provisional}));
            let reasons = &["has-role", "tentative-dissent"];
            for records in [
                [confirmed.clone(), other.clone()],
                [other, confirmed.clone()],
            ] {
                Case::boolean(&records).decides("incompatible", reasons);
            }
        }
        // Two confirmed selectors are a gap in the claims, which comes first.
        let records = [confirmed, flag(json!({"role": role()}))];
        Case::boolean(&records).decides("insufficient", &["claim-conflict"]);
    }
}

#[test]
fn tentative_dissent_stands_beside_every_answer_and_changes_none() {
    let confirmed = flag(json!({}));
    for provisional in [json!(true), J::Null] {
        let other = flag(json!({"class": STATUS, "provisional": provisional}));
        let case = Case::boolean(&[confirmed.clone(), other]);
        case.decides("provided", &["host-declared", "tentative-dissent"]);
        let other = flag(json!({
            "derivation": {"computation": "Another computation", "inputs": []},
            "provisional": provisional
        }));
        let case = Case::boolean(&[confirmed.clone(), other]);
        case.decides("provided", &["host-declared", "tentative-dissent"]);
        // The confirmed record is where the second entry of the claims row says.
        let claim = &case.row()["claims"][5];
        assert_eq!(
            (&claim[1], &claim[3][0][3]["computation"]),
            (&json!(0), &json!(TEXT))
        );
        // The row states the confirmed text, not the tentative one.
        case.other_text()
            .decides("incompatible", &["tentative-dissent", "wrong-derivation"]);
    }
}

#[test]
fn nothing_of_the_site_is_sought_or_tested() {
    let plain = Case::boolean(&[flag(json!({}))]);
    let answer = plain.report();
    // All that discovery would find and accept for the input, and then a delivery it refuses.
    let mut site = plain.with(
        "/triples",
        json!([
            ["tn", "urn:site:n", TYPE, AHU],
            ["tx", "urn:site:x", TYPE, SOFTWARE],
            ["nx", "urn:site:n", HAS_POINT, "urn:site:x"]
        ]),
    );
    for kind in ["Boolean", "Unlike"] {
        let domain = match kind {
            "Boolean" => json!({"kind": "Boolean"}),
            _ => json!({"kind": "Integer", "min": "0", "max": "1"}),
        };
        site.request["host"]["domains"] =
            json!([["dx", "urn:site:x", domain, [null, null, null, null]]]);
        assert_eq!(site.report(), answer);
    }
    // Without the row, the same site is searched.
    let searched = site.with("/host/provided", json!([])).report();
    assert_eq!(searched["rows"][0]["candidates"], json!(["urn:site:x"]));
}

#[test]
fn an_equipment_claim_a_place_and_the_scopes_are_cited_and_not_tested() {
    let claims = flag(json!({"equipment": AHU, "belonging": "space"}));
    let case = Case::boolean(&[claims]);
    case.decides("provided", &["host-declared"]);
    // Neither the context's type nor the kind of the anchor is what the claims ask for.
    let vav = "https://brickschema.org/schema/Brick#VAV";
    let case = case
        .with(
            "/triples",
            json!([
                ["tn", "urn:site:n", TYPE, vav],
                ["other", "urn:site:m", TYPE, vav]
            ]),
        )
        .with(
            "/host/scope",
            json!([["N", "unit", "urn:site:n"], ["M", "unit", "urn:site:m"]]),
        )
        .with("/host/uses/0/2", json!("N"))
        .with("/host/uses/0/3", json!("M"));
    let row = case.row();
    assert_eq!(row["decision"], "provided");
    // The scopes of the use and the types of its context, and no index pair of an equipment.
    assert_eq!(row["facts"], json!(["M", "N", "px", "tn", "ux"]));
    let of = |field: usize| row["claims"][field][3][0][3]["value"].clone();
    assert_eq!((of(1), of(2)), (json!(AHU), json!("space")));
    // A refusal keeps the same facts.
    let refused = case.other_text().row();
    assert_eq!(refused["decision"], "incompatible");
    assert_eq!(refused["facts"], row["facts"]);
    assert_eq!(refused["sources"], row["sources"]);
}

#[test]
fn a_plan_names_the_row_for_the_host_to_fill() {
    let case = Case::boolean(&[flag(json!({}))]);
    let request = bytes(&case.request);
    let report = bind(&request, &case.subject, INDEX).unwrap();
    let mut engine = Engine::new();
    let _ = engine.load_cxf(&case.subject).unwrap();
    let plan = report
        .prepare(&engine, &request, &case.subject, INDEX)
        .unwrap();
    let inputs: Vec<_> = plan
        .inputs()
        .map(|(d, s)| (d.path.as_str(), s.clone()))
        .collect();
    assert_eq!(inputs, [(X, json!({"provided": "px"}))]);
    plan.execute(&mut engine, 0.0, &[Value::Boolean(true)])
        .unwrap();
    // A refused input has no plan.
    let refused = case.other_text();
    let request = bytes(&refused.request);
    let report = bind(&request, &case.subject, INDEX).unwrap();
    let error = report
        .prepare(&engine, &request, &case.subject, INDEX)
        .unwrap_err();
    assert_eq!(error.detail, "ineligible");
}

#[test]
fn many_inputs_are_each_decided_by_their_own_row() {
    const MANY: usize = 400;
    let mut case = Case::boolean(&[flag(json!({}))]).repeated(MANY);
    // One row in four states another text, and one in four binds its input in another way.
    for i in (0..MANY).step_by(4) {
        case.request["host"]["provided"][i][2][1] = json!("Another computation");
    }
    let rows = case.request["host"]["provided"].as_array_mut().unwrap();
    let kept = rows.iter().enumerate().filter(|(i, _)| i % 4 != 1);
    *rows = kept.map(|(_, row)| row.clone()).collect();
    let answer = bind(&bytes(&case.request), &case.subject, INDEX).unwrap();
    let report = json!(answer);
    assert_eq!(report["rows"].as_array().unwrap().len(), MANY);
    for row in report["rows"].as_array().unwrap() {
        let i = (0..MANY).find(|i| row["input"] == copy(*i)).unwrap();
        let (own, using) = (format!("p{i}"), format!("u{i}"));
        let (decision, selected, facts) = match i % 4 {
            0 => ("incompatible", J::Null, json!([own, using])),
            1 => ("insufficient", J::Null, json!([using])),
            _ => ("provided", json!({"provided": own}), json!([own, using])),
        };
        let stated = (&row["decision"], &row["selected"], &row["facts"]);
        assert_eq!(stated, (&json!(decision), &selected, &facts), "{i}");
    }
    assert_eq!(answer.refusals().count(), MANY / 2);
    let rows = case.request["host"]["provided"].as_array_mut().unwrap();
    rows.reverse();
    let reversed = bind(&bytes(&case.request), &case.subject, INDEX).unwrap();
    assert_eq!(encode(&reversed).unwrap(), encode(&answer).unwrap());
}
