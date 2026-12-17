//! Producer and CLI agree on outcomes, witnesses and atomic errors.
mod support;
use serde_json::{Value, json};
use support::{case, oce};
const SUBJECT: &str = "../oce-bind/tests/gain.jsonld";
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
            include_bytes!("../../oce-bind/tests/gain.jsonld"),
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
fn invalid_and_oversize_have_no_result() {
    let duplicate =
        String::from_utf8_lossy(REQUEST).replacen('{', "{\"schema\":\"oce/bind/v1\",", 1);
    for (b, code, d) in [
        (duplicate.as_bytes(), "invalid-request", "duplicate"),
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
    use sha2::{Digest, Sha256};
    let mut r: Value = serde_json::from_slice(REQUEST).unwrap();
    let template: Value =
        serde_json::from_slice(include_bytes!("../../oce-bind/tests/gain.jsonld")).unwrap();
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
    let b = serde_json::to_vec(&subject).unwrap();
    let hash = format!("{:x}", Sha256::digest(&b));
    r["cxf_sha256"] = json!(hash);
    r["sources"][0][3] = json!(hash);
    (r, b, paths)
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
#[test]
fn extension_budget_counts_every_surviving_prefix() {
    let (mut r, g, paths) = gains(3);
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
    // Unknown local deliveries survive. 1024 + 1024*1023 = 1048576;
    // an independent empty proposal costs nothing. One choice adds exactly one.
    r["host"]["constraints"] = json!([["distinct", "distinct", "D", &paths[..2], ["c"]]]);
    r["proposals"] = json!([
        [paths[0], points],
        [paths[1], &points[..1023]],
        [paths[2], []]
    ]);
    let exact = exercise("binding-extensions", &r, &g);
    assert_eq!(exact.code, 1, "{}", exact.stdout_text());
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
