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
fn a_design_airflow_is_no_input_for_the_provided_table() {
    // Its class is not a software signal, so the row is refused and not taken.
    let mut request = parse("terminal-box.json");
    let method = request["host"]["methods"][0].clone();
    request["host"]["methods"] = json!([]);
    request["host"]["derivations"] = json!([]);
    let rows = request["host"]["provided"].as_array_mut().unwrap();
    rows.push(json!(["airflow", AIRFLOW, method[2], ["commissioning"]]));
    // The node is the output of no recipe now, and its type still declares it.
    let row = &answer(&request)[0];
    assert_eq!(row["decision"], "incompatible");
    assert_eq!(row["reasons"], json!([["wrong-class", null]]));
}
