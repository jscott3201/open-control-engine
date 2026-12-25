//! What the README shows of the terminal box is what the fixtures say and the binder answers.
use super::*;

const AIRFLOW: &str = "urn:box.design_airflow";
const CONTINUITY: &str = "urn:box.frame_continuity";

/// The JSON examples of the README, in order.
fn examples() -> Vec<J> {
    let guide = include_str!("../../../oce-bind/README.md");
    let blocks = guide.split("\n```json\n").skip(1);
    blocks
        .map(|block| serde_json::from_str(block.split("\n```\n").next().unwrap()).unwrap())
        .collect()
}
fn answer(request: &J) -> Vec<J> {
    let report = Bench::new("terminal-box.cxf.json").report(request.to_string().as_bytes());
    json!(report.unwrap())["rows"].as_array().unwrap().clone()
}

#[test]
fn the_examples_are_rows_of_the_fixture_and_of_its_report() {
    let request = parse("terminal-box.json");
    let rows = answer(&request);
    let [airflow, airflow_row, flag, flag_row] = examples().try_into().unwrap();
    for (tables, input) in [(airflow, AIRFLOW), (flag, CONTINUITY)] {
        let mut names_the_input = false;
        for (table, shown) in tables.as_object().unwrap() {
            let all = match table.as_str() {
                "triples" => &request["triples"],
                _ => &request["host"][table],
            };
            for row in shown.as_array().unwrap() {
                assert!(all.as_array().unwrap().contains(row), "{table}: {row}");
                names_the_input |= row[1] == input;
            }
        }
        assert!(names_the_input, "{input}");
    }
    assert_eq!(rows, [airflow_row, flag_row]);
}

#[test]
fn a_recipe_says_which_unit_a_number_belongs_to() {
    let request = parse("terminal-box.json");
    let row = answer(&request)[0].clone();
    assert_eq!(row["input"], AIRFLOW);
    assert_eq!(row["decision"], "determinate");
    assert_eq!(row["selected"], json!({"derivation": "airflow"}));
    // The claim's text, and no input classes.
    let claim = &row["claims"][5][3][0][3];
    assert_eq!(claim["computation"], request["host"]["methods"][0][2][1]);
    assert_eq!(claim["inputs"], json!([]));
    // The same recipe for another box is no answer for this one.
    let mut other = request.clone();
    let [boxed, class] = [1, 3].map(|i| request["triples"][0][i].clone());
    let kind = request["triples"][0][2].clone();
    assert_eq!(boxed, "urn:site:box");
    let triples = other["triples"].as_array_mut().unwrap();
    triples.push(json!(["other-type", "urn:site:other", kind, class]));
    let scope = other["host"]["scope"].as_array_mut().unwrap();
    scope.push(json!(["Other", "unit", "urn:site:other"]));
    other["host"]["derivations"][0][2] = json!("Other");
    let refused = &answer(&other)[0];
    assert_eq!(refused["decision"], "incompatible");
    let point = &request["host"]["derivations"][0][1];
    assert_eq!(refused["reasons"], json!([["wrong-scope", point]]));
}

#[test]
fn the_text_of_a_claim_is_read_from_a_report_without_the_row() {
    let request = parse("terminal-box.json");
    let mut unbound = request.clone();
    for table in ["methods", "derivations", "provided"] {
        unbound["host"][table] = json!([]);
    }
    let rows = answer(&unbound);
    for (i, input, at) in [
        (0, AIRFLOW, "/host/methods/0/2/1"),
        (1, CONTINUITY, "/host/provided/0/2/1"),
    ] {
        // The way that the README shows.
        assert_eq!(rows[i]["input"], input);
        assert_eq!(rows[i]["decision"], "insufficient");
        let claims = rows[i]["claims"].as_array().unwrap();
        let claim = claims
            .iter()
            .find(|claim| claim[0] == "derivation")
            .unwrap();
        let confirmed = claim[1].as_u64().unwrap() as usize;
        let copied = text(&claim[3][confirmed][3]["computation"]);
        let decides = |stated: &str| {
            let mut request = request.clone();
            *request.pointer_mut(at).unwrap() = json!(stated);
            let row = answer(&request)[i].clone();
            (row["decision"].clone(), row["reasons"][0][0].clone())
        };
        let accepted = [("determinate", "unique"), ("provided", "host-declared")][i];
        assert_eq!(decides(copied), (json!(accepted.0), json!(accepted.1)));
        // One character: another one, one less, and a space at either end.
        let less = &copied[1..];
        let other = format!("x{less}");
        for stated in [&other, less, &format!("{copied} "), &format!(" {copied}")] {
            let refused = (json!("incompatible"), json!("wrong-derivation"));
            assert_eq!(decides(stated), refused, "{stated:?}");
        }
    }
}

#[test]
fn each_source_says_what_it_is_cited_for_and_only_the_schedule_has_the_number() {
    let request = parse("terminal-box.json");
    let sources = request["sources"].as_array().unwrap();
    let source = |id: &str| {
        let row = sources.iter().find(|row| row[0] == id).unwrap();
        // The path is beside the request, and the digest is of that file.
        let file = read(text(&row[1]));
        assert_eq!(row[2], format!("{:x}", Sha256::digest(&file)), "{id}");
        String::from_utf8(file).unwrap()
    };
    assert_eq!(sources.len(), 3);
    source("cxf");
    let (schedule, signals) = (source("design-schedule"), source("host-signals"));
    let host = &request["host"];
    for table in ["methods", "derivations"] {
        assert_eq!(
            host[table][0].as_array().unwrap().last().unwrap(),
            &json!(["design-schedule"])
        );
    }
    assert_eq!(host["provided"][0][3], json!(["host-signals"]));
    let scheduled = schedule
        .lines()
        .find(|line| line.starts_with("urn:site:box "))
        .unwrap();
    let number = "0.35";
    assert!(scheduled.ends_with(&format!(" {number} m3/s")));
    assert!(signals.contains(CONTINUITY));
    let report = json!(answer(&request)).to_string();
    for document in [request.to_string(), report, signals] {
        assert!(!document.contains(number));
    }
}

#[test]
fn a_design_airflow_is_no_input_for_the_provided_table() {
    // Its class is not a software signal, so the row is refused and not taken.
    let mut request = parse("terminal-box.json");
    let method = request["host"]["methods"][0].clone();
    request["host"]["methods"] = json!([]);
    request["host"]["derivations"] = json!([]);
    let rows = request["host"]["provided"].as_array_mut().unwrap();
    rows.push(json!(["airflow", AIRFLOW, method[2], ["design-schedule"]]));
    // The node is the output of no recipe now, and its type still declares it.
    let row = &answer(&request)[0];
    assert_eq!(row["decision"], "incompatible");
    assert_eq!(row["reasons"], json!([["wrong-class", null]]));
}
