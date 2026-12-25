//! Producer and CLI agree on outcomes, witnesses and atomic errors.
mod support;
use serde_json::{Value, json};
use support::{case, oce};
const SUBJECT: &str = "../oce-bind/tests/gain.cxf.json";
const INDEX: &str = "../oce-bind/tests/equipment.json";
const REQUEST: &[u8] = include_bytes!("../../oce-bind/tests/request.json");
const ARGS: &[&str] = &[
    "bind",
    "-",
    "--subject",
    SUBJECT,
    "--index",
    INDEX,
    "--json",
];
#[test]
fn transcripts() {
    case("help_bind", 0, &["bind", "--help"], b"");
    case("bind_gain", 0, ARGS, REQUEST);
    let mut r: Value = serde_json::from_slice(REQUEST).unwrap();
    r["host"]["domains"] = json!([]);
    case("bind_refused", 1, ARGS, &serde_json::to_vec(&r).unwrap());
    case("bind_invalid", 2, ARGS, b"{}");
    case("bind_usage", 2, &["bind", "x", "--json"], b"");
}
#[test]
fn payload_matches_embedded_for_all_four_decisions() {
    let mut r: Value = serde_json::from_slice(REQUEST).unwrap();
    for d in ["determinate", "insufficient", "incompatible", "ambiguous"] {
        match d {
            "insufficient" => r["host"]["domains"] = json!([]),
            "incompatible" => {
                r["host"]["domains"] =
                    json!([["bad","urn:x",{"kind":"Boolean"},[null,null,null,null]]])
            }
            "ambiguous" => {
                r = serde_json::from_slice(REQUEST).unwrap();
                for i in [1, 2] {
                    let mut t = r["triples"][i].clone();
                    t[0] = json!(format!("y{i}"));
                    t[if i == 1 { 1 } else { 3 }] = json!("urn:y");
                    r["triples"].as_array_mut().unwrap().push(t);
                }
                let mut domain = r["host"]["domains"][0].clone();
                domain[0] = json!("dy");
                domain[1] = json!("urn:y");
                r["host"]["domains"].as_array_mut().unwrap().push(domain);
            }
            _ => (),
        }
        let b = serde_json::to_vec(&r).unwrap();
        let result = oce_bind::bind(
            &b,
            include_bytes!("../../oce-bind/tests/gain.cxf.json"),
            include_bytes!("../../oce-bind/tests/equipment.json"),
        )
        .unwrap();
        let run = oce(ARGS, &b);
        assert_eq!(run.code, i32::from(d != "determinate"));
        let obj = run.report();
        assert_eq!(obj["result"], json!(result));
        assert_eq!(obj["result"]["rows"][0]["decision"], d);
        assert_eq!(run.stdout, oce_bind::encode(&obj).unwrap());
        assert_eq!(obj["input"], "-");
        if !result.eligible() {
            assert_eq!(
                obj["findings"],
                json!([{"code":"binding-refused","detail":d,"origin":"engine","severity":"error","span":null,"subject":"urn:gain.u"}])
            )
        }
    }
}
#[test]
fn an_input_that_the_host_provides_is_no_finding_and_its_payload_matches_embedded() {
    const SUBJECT: &str = "../oce-bind/tests/requests/terminal-box.cxf.json";
    let subject = include_bytes!("../../oce-bind/tests/requests/terminal-box.cxf.json");
    let index = include_bytes!("../../oce-bind/tests/equipment.json");
    let args = [
        "bind",
        "-",
        "--subject",
        SUBJECT,
        "--index",
        INDEX,
        "--json",
    ];
    let flag = json!({"provided": "continuity"});
    let refusal = |code: &str, input: &str| json!([{"code":"binding-refused","detail":code,"origin":"engine","severity":"error","span":null,"subject":input}]);
    let whole = include_bytes!("../../oce-bind/tests/requests/terminal-box.json");
    let no_recipe = include_bytes!("../../oce-bind/tests/requests/terminal-box-no-recipe.json");
    let mut undeclared: Value = serde_json::from_slice(whole).unwrap();
    undeclared["host"]["provided"] = json!([]);
    let undeclared = serde_json::to_vec(&undeclared).unwrap();
    for (request, findings, decision, selected) in [
        (&whole[..], json!([]), "provided", &flag),
        (
            &no_recipe[..],
            refusal("insufficient", "urn:box.design_airflow"),
            "provided",
            &flag,
        ),
        // Without its row the same input has no place, and it is a finding.
        (
            &undeclared[..],
            refusal("insufficient", "urn:box.frame_continuity"),
            "insufficient",
            &Value::Null,
        ),
    ] {
        let result = oce_bind::bind(request, subject, index).unwrap();
        let run = oce(&args, request);
        let report = run.report();
        assert_eq!(run.code, i32::from(!result.eligible()));
        assert_eq!(report["findings"], findings);
        assert_eq!(report["result"], json!(result));
        assert_eq!(run.stdout, oce_bind::encode(&report).unwrap());
        let row = &report["result"]["rows"][1];
        assert_eq!(row["input"], "urn:box.frame_continuity");
        assert_eq!(
            (&row["decision"], &row["selected"]),
            (&json!(decision), selected)
        );
    }
}
#[test]
fn invalid_and_oversize_have_no_result() {
    let duplicate =
        String::from_utf8_lossy(REQUEST).replacen('{', "{\"schema\":\"oce/bind/v1\",", 1);
    // The earlier source row, [id, commit, path, digest], is a shape error.
    let mut earlier: Value = serde_json::from_slice(REQUEST).unwrap();
    for row in earlier["sources"].as_array_mut().unwrap() {
        let row = row.as_array_mut().unwrap();
        row.insert(1, json!("0123456789abcdef0123456789abcdef01234567"));
    }
    let earlier = serde_json::to_vec(&earlier).unwrap();
    // So is the request of 0.13.0, which has no table of provided inputs.
    let mut tables: Value = serde_json::from_slice(REQUEST).unwrap();
    tables["host"].as_object_mut().unwrap().remove("provided");
    let tables = serde_json::to_vec(&tables).unwrap();
    for (b, code, d) in [
        (duplicate.as_bytes(), "invalid-request", "duplicate"),
        (&earlier[..], "invalid-request", "malformed"),
        (&tables[..], "invalid-request", "malformed"),
        (
            &vec![b' '; oce_bind::MAX_BYTES + 1][..],
            "binding-limit",
            "request-bytes",
        ),
    ] {
        let run = oce(ARGS, b);
        assert_eq!(run.code, 2);
        let obj = run.report();
        assert!(obj.get("result").is_none());
        assert_eq!(obj["findings"], json!([]));
        assert_eq!(obj["errors"], json!([{"code":code,"detail":d,"span":null}]));
    }
    let usage = oce(&["bind", "x", "--json"], b"");
    assert_eq!(usage.code, 2);
    assert!(usage.stdout.is_empty());
    assert!(!usage.stderr.is_empty());
}

// Independent gain instances make an arbitrary number of real required inputs.
fn gains(n: usize) -> (Value, Vec<u8>, Vec<String>) {
    let mut r: Value = serde_json::from_slice(REQUEST).unwrap();
    let template: Value =
        serde_json::from_slice(include_bytes!("../../oce-bind/tests/gain.cxf.json")).unwrap();
    let mut subject = template.clone();
    let mut paths = vec!["urn:gain.u".to_string()];
    for i in 1..n {
        let copy: Value = serde_json::from_str(
            &template
                .to_string()
                .replace("urn:gain.", &format!("urn:gain.z{i}.")),
        )
        .unwrap();
        for k in ["S231:hasInput", "S231:hasOutput", "S231:containsBlock"] {
            subject["@graph"][0][k]
                .as_array_mut()
                .unwrap()
                .push(copy["@graph"][0][k][0].clone());
        }
        subject["@graph"]
            .as_array_mut()
            .unwrap()
            .extend_from_slice(&copy["@graph"].as_array().unwrap()[1..]);
        let mut u = r["host"]["uses"][0].clone();
        u[0] = json!(format!("use{i}"));
        paths.push(format!("urn:gain.z{i}.u"));
        u[1] = json!(paths[i]);
        r["host"]["uses"].as_array_mut().unwrap().push(u);
    }
    let b = cite_subject(&mut r, &subject);
    (r, b, paths)
}
fn cite_subject(r: &mut Value, subject: &Value) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let b = serde_json::to_vec(subject).unwrap();
    let hash = format!("{:x}", Sha256::digest(&b));
    r["cxf_sha256"] = json!(hash);
    r["sources"][0][2] = json!(hash);
    b
}
#[test]
fn semantic_conflict_dissent_and_absence_agree_across_both_entries() {
    let key = "urn:oce:semantic-records";
    for (case, flag, decision, leads, reasons) in [
        (
            "conflict",
            Some(false),
            "insufficient",
            json!(["urn:x"]),
            json!([["claim-conflict", null]]),
        ),
        (
            "dissent",
            Some(true),
            "determinate",
            json!([]),
            json!([["tentative-dissent", null], ["unique", "urn:x"]]),
        ),
        (
            "missing",
            None,
            "insufficient",
            json!([]),
            json!([["no-confirmed-mapping", null]]),
        ),
    ] {
        let mut subject: Value =
            serde_json::from_slice(include_bytes!("../../oce-bind/tests/gain.cxf.json")).unwrap();
        let input = &mut subject["@graph"][5];
        if let Some(provisional) = flag {
            let mut records: Vec<Value> =
                serde_json::from_str(input[key].as_str().unwrap()).unwrap();
            let mut other = records[0].clone();
            other["payload"] =
                json!(json!({"class":"urn:other","provisional":provisional}).to_string());
            records.push(other);
            input[key] = json!(serde_json::to_string(&records).unwrap());
        } else {
            input.as_object_mut().unwrap().remove(key);
        }
        let mut r: Value = serde_json::from_slice(REQUEST).unwrap();
        let g = cite_subject(&mut r, &subject);
        let result = oce_bind::bind(
            &serde_json::to_vec(&r).unwrap(),
            &g,
            include_bytes!("../../oce-bind/tests/equipment.json"),
        )
        .unwrap();
        let eligible = decision == "determinate";
        assert_eq!(result.eligible(), eligible, "{case}");
        let run = exercise(case, &r, &g);
        assert_eq!(run.code, i32::from(!eligible), "{case}");
        assert!(run.stderr.is_empty());
        let obj = run.report();
        assert_eq!(obj["result"], json!(result), "{case}");
        assert_eq!(obj["ok"], eligible);
        assert_eq!(obj["errors"], json!([]));
        let findings = if eligible {
            json!([])
        } else {
            json!([{"code":"binding-refused","detail":"insufficient","origin":"engine","severity":"error","span":null,"subject":"urn:gain.u"}])
        };
        assert_eq!(obj["findings"], findings);
        let row = &obj["result"]["rows"][0];
        assert_eq!(row["decision"], decision);
        assert_eq!(row["leads"], leads);
        assert_eq!(row["reasons"], reasons);
        assert_eq!(
            row["candidates"],
            if eligible {
                json!(["urn:x"])
            } else {
                json!([])
            }
        );
        assert_eq!(
            row["selected"],
            if eligible {
                json!({"point":"urn:x"})
            } else {
                Value::Null
            }
        );
    }
}
fn exercise(name: &str, r: &Value, g: &[u8]) -> support::Run {
    let dir = support::ProcessScratch::new(name, support::scratch);
    let path = dir.join("subject.jsonld");
    std::fs::write(&path, g).unwrap();
    oce(
        &[
            "bind",
            "-",
            "--subject",
            path.to_str().unwrap(),
            "--index",
            INDEX,
            "--json",
        ],
        &serde_json::to_vec(r).unwrap(),
    )
}
#[test]
fn absolute_iris_are_checked_without_rewriting_identity() {
    let subject = include_bytes!("../../oce-bind/tests/gain.cxf.json");
    let index = include_bytes!("../../oce-bind/tests/equipment.json");
    for point in [
        "urn:bad%ZZ",
        "urn:%",
        "urn:x%1",
        "x",
        "0:x",
        "urn:x#y#z",
        "urn:x[y]",
        "https://[bad]/x",
        "https://host:abc/x",
        "urn:x\u{ffff}",
        "urn:space x",
        "urn:λ%2f",
        "urn:λ%2F",
        "https://例子.test/点?x=%ff#é",
        "https://[::1]:8080/β",
    ] {
        let mut r: Value = serde_json::from_slice(REQUEST).unwrap();
        r["triples"][1][1] = json!(point);
        r["triples"][2][3] = json!(point);
        r["host"]["domains"][0][1] = json!(point);
        let b = serde_json::to_vec(&r).unwrap();
        let api = oce_bind::bind(&b, subject, index);
        let cli = oce(ARGS, &b);
        if matches!(
            point,
            "urn:λ%2f" | "urn:λ%2F" | "https://例子.test/点?x=%ff#é" | "https://[::1]:8080/β"
        ) {
            assert_eq!(cli.code, 0, "{point}");
            assert_eq!(cli.report()["result"], json!(api.unwrap()));
            assert_eq!(
                cli.report()["result"]["rows"][0]["selected"]["point"],
                point
            );
        } else {
            assert_eq!(api.unwrap_err().detail, "malformed", "{point}");
            assert_eq!(cli.code, 2);
            assert_eq!(cli.report()["errors"][0]["detail"], "malformed");
        }
    }
}

#[test]
fn mixed_errors_have_the_same_priority_in_both_orders() {
    let (mut r, g, paths) = gains(2);
    let index = include_bytes!("../../oce-bind/tests/equipment.json");
    r["host"]["constraints"] = json!([
        ["A", "pair", "D", [paths[0]], ["c"]],
        ["A", "pair", "D", paths, ["c"]]
    ]);
    r["host"]["pairings"] = json!([["vote", "A", ["urn:x"], true]]);
    r["host"]["uses"][0][7] = json!(["c"]);
    r["host"]["uses"][1][2] = json!("absent");
    r["extra"] = json!(true);
    let check = |r: &Value, subject: &[u8], expected: &str| {
        let b = serde_json::to_vec(r).unwrap();
        assert_eq!(
            oce_bind::bind(&b, subject, index).unwrap_err().detail,
            expected
        );
        let cli = exercise("binding-precedence", r, subject);
        assert_eq!(cli.code, 2);
        assert_eq!(cli.report()["errors"][0]["detail"], expected);
    };
    for _ in 0..2 {
        check(&r, &g, "malformed");
        let mut q = r.clone();
        q["host"]["pairings"] = json!([]);
        check(&q, b"{", "malformed");
        check(&q, &g, "duplicate");
        q["host"]["constraints"] = json!([]);
        check(&q, &g, "unknown");
        q.as_object_mut().unwrap().remove("extra");
        check(&q, &g, "dangling");
        q["host"]["uses"][1][2] = json!("D");
        check(&q, &g, "mismatch");
        r["host"]["constraints"].as_array_mut().unwrap().reverse();
    }
}
#[test]
fn final_envelope_including_lf_at_limit_and_one_beyond() {
    let (mut r, g, paths) = gains(10);
    r["host"]["constraints"] = json!([["pair", "pair", "D", paths, ["c"]]]);
    r["scenario"] = json!("\\");
    let small = exercise("binding-report", &r, &g);
    assert_eq!(small.code, 1, "{}", small.stdout_text());
    let remaining = oce_bind::MAX_REPORT - small.stdout.len();
    r["triples"][1][0] = json!(format!("tx{}", "a".repeat(remaining / 10)));
    let scenario = format!("\\{}", "x".repeat(remaining % 10));
    r["scenario"] = json!(scenario);
    let exact = exercise("binding-report", &r, &g);
    assert_eq!(exact.code, 1);
    assert_eq!(exact.stdout.len(), oce_bind::MAX_REPORT);
    assert_eq!(exact.stdout.last(), Some(&b'\n'));
    drop(exact);
    r["scenario"] = json!(format!("{scenario}!"));
    let over = exercise("binding-report", &r, &g);
    assert_eq!(over.code, 2);
    let err = over.report();
    assert_eq!(err["errors"][0]["code"], "report-too-large");
    assert!(err.get("result").is_none());
    assert_eq!(err["findings"], json!([]));
}
fn many_points(r: &mut Value) -> Vec<String> {
    let mut points = vec![];
    for i in 0..1024 {
        let x = format!("urn:p{i}");
        points.push(x.clone());
        for j in [1, 2] {
            let mut t = r["triples"][j].clone();
            t[0] = json!(format!("t{j}-{i}"));
            t[if j == 1 { 1 } else { 3 }] = json!(x);
            r["triples"].as_array_mut().unwrap().push(t);
        }
    }
    points
}

#[test]
fn assignment_limit_precedes_an_earlier_oversized_component() {
    let (mut r, g, mut paths) = gains(14);
    paths.sort();
    let points = many_points(&mut r);
    r["host"]["constraints"] = json!([
        ["w".repeat(3 << 20), "pair", "D", &paths[..12], ["c"]],
        ["later", "pair", "D", &paths[12..], ["c"]]
    ]);
    let mut proposals: Vec<_> = paths[..12]
        .iter()
        .map(|path| json!([path, ["urn:x"]]))
        .collect();
    proposals.extend([json!([paths[12], points]), json!([paths[13], points])]);
    r["proposals"] = Value::Array(proposals);
    let check = |r: &Value, code: &str, detail: &str| {
        let bytes = serde_json::to_vec(r).unwrap();
        assert!(bytes.len() < oce_bind::MAX_BYTES);
        let err = oce_bind::bind(
            &bytes,
            &g,
            include_bytes!("../../oce-bind/tests/equipment.json"),
        )
        .unwrap_err();
        assert_eq!((err.code, err.detail), (code, detail));
        let cli = exercise("binding-priority", r, &g);
        assert_eq!(cli.code, 2);
        let obj = cli.report();
        assert_eq!(obj["errors"][0]["code"], code);
        assert_eq!(obj["errors"][0]["detail"], detail);
        assert!(obj.get("result").is_none());
        assert_eq!(obj["findings"], json!([]));
    };
    check(&r, "binding-limit", "assignments");
    // One rejected prefix still costs an attempt. 1024 + 1023*1024
    // fits exactly, but the first twelve singleton extensions do not.
    r["proposals"][12][1][0] = json!("urn:d");
    check(&r, "binding-limit", "assignments");
    r["proposals"][0][1] = json!([]);
    check(&r, "report-too-large", "report-bytes");
    // Even an enormous prefix costs zero when a later member is blocked.
    r["proposals"][12][1][0] = json!("urn:p0");
    r["proposals"][13][1] = json!([]);
    check(&r, "report-too-large", "report-bytes");
}

#[test]
fn discarded_partial_component_is_charged_only_if_unblocked() {
    let (mut r, g, mut paths) = gains(40);
    paths.sort();
    // Discovery repeats the same wide IRIs on each use. The lower bound
    // on candidates alone overflows before the last member is visited.
    let padding = "x".repeat(900);
    for i in 0..1024 {
        let mut t = r["triples"][1].clone();
        t[0] = json!(format!("wide{i}"));
        t[1] = json!(format!("urn:{i}:{padding}"));
        r["triples"].as_array_mut().unwrap().push(t);
    }
    r["host"]["constraints"] = json!([["all", "pair", "D", paths, ["c"]]]);
    let check = |r: &Value, code: &str| {
        let b = serde_json::to_vec(r).unwrap();
        assert!(b.len() < oce_bind::MAX_BYTES);
        let err = oce_bind::bind(
            &b,
            &g,
            include_bytes!("../../oce-bind/tests/equipment.json"),
        )
        .unwrap_err();
        assert_eq!(err.code, code);
        if code == "binding-limit" {
            assert_eq!(err.detail, "assignments");
        }
    };
    check(&r, "binding-limit");
    r["proposals"] = json!([[paths.last().unwrap(), []]]);
    check(&r, "report-too-large");
    // The first use has only a locally rejected attempt, so no later
    // prefix exists even though every other use discovers 1,025 hits.
    r["proposals"] = json!([[paths[0], ["urn:d"]]]);
    check(&r, "report-too-large");
}

#[test]
fn extension_budget_counts_every_surviving_prefix() {
    let (mut r, g, paths) = gains(3);
    let points = many_points(&mut r);
    // Unknown local deliveries survive. 1024 + 1024*1023 = 1048576;
    // an independent empty proposal costs nothing. One choice adds exactly one.
    r["host"]["constraints"] = json!([["distinct", "distinct", "D", &paths[..2], ["c"]]]);
    // Same projection, independent obligations. A per-leaf scan would do
    // more than ten billion lookups, even though only two tuples have votes.
    let rules = r["host"]["constraints"].as_array_mut().unwrap();
    for i in 0..10_000 {
        rules.push(json!([format!("q{i}"), "pair", "D", &paths[..2], ["c"]]));
    }
    r["host"]["pairings"] = json!([
        ["yes", "q0", ["urn:p1", "urn:p0"], true],
        ["oppose", "q0", ["urn:p1", "urn:p0"], false],
        ["deny", "q1", ["urn:p1", "urn:p0"], false],
        ["last", "q9999", ["urn:p999", "urn:p998"], false],
        ["outside", "q1", ["urn:p1", "urn:p1023"], true]
    ]);
    r["proposals"] = json!([
        [paths[0], points],
        [paths[1], &points[..1023]],
        [paths[2], []]
    ]);
    let exact = exercise("binding-extensions", &r, &g);
    assert_eq!(exact.code, 1, "{}", exact.stdout_text());
    let report = exact.report();
    for (i, p) in ["urn:p1", "urn:p0"].into_iter().enumerate() {
        let row = &report["result"]["rows"][i];
        let facts = row["facts"].as_array().unwrap();
        for id in ["q0", "q9999", "yes", "oppose", "deny", "last"] {
            assert!(facts.contains(&json!(id)));
        }
        assert!(!facts.contains(&json!("outside")));
        for code in [
            "wrong-distinct",
            "missing-pair",
            "wrong-pair",
            "fact-conflict",
        ] {
            assert!(
                row["reasons"]
                    .as_array()
                    .unwrap()
                    .contains(&json!([code, p]))
            );
        }
    }
    assert_eq!(
        exact.report()["result"]["rows"][0]["candidates"]
            .as_array()
            .unwrap()
            .len(),
        1024
    );
    r["proposals"][2][1] = json!(["urn:x"]);
    let over = exercise("binding-extensions", &r, &g);
    assert_eq!(over.code, 2);
    let err = over.report();
    assert_eq!(err["errors"][0]["detail"], "assignments");
    assert!(err.get("result").is_none());
}
