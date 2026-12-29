//! The limits that a load enforces beside the catalog's rules, as `oce catalog` shows them (issue
//! #1399).
//!
//! The test goes over every row of `oce_api::parameter_limits()`, and reads each limit from what
//! the command prints. It then loads a block at that limit and one double past it, so a limit that
//! is shown wrong, shown twice, not shown or not enforced fails here. A row of a kind that the test
//! cannot read yet stops it with a message, so a new row cannot pass unseen.

mod support;

use std::collections::{BTreeMap, BTreeSet};

use oce_api::{
    CatalogDefault, CatalogPortKind, ClassMetadata, DiagCode, Engine, ParameterLimits, Value,
    ValueType, class_metadata, class_ports, enumeration_types, parameter_limits,
};
use serde_json::{Value as Json, json};
use support::{case, describe, oce};

/// How the command ends a line about a limit that the catalog tag does not cover.
const MARK: &str = " (not part of the catalog tag)";

/// The sequence of each document that the test loads.
const ROOT: &str = "urn:oce:limits:case";

/// One limit as a line of `range` gives it.
#[derive(Clone, Debug, PartialEq)]
enum Limit {
    /// `name >= bound`
    AtLeast(String, f64),
    /// `name <= bound`
    AtMost(String, f64),
    /// `name left out is checked as formula`
    WorkedOut(String, String),
    /// `dividend / divisor >= bound if mode is member or member`
    QuotientAtLeast(Quotient, f64),
}

/// A quotient of two parameters that has a limit in some modes of its block.
#[derive(Clone, Debug, PartialEq)]
struct Quotient {
    dividend: String,
    divisor: String,
    mode: String,
    members: Vec<String>,
}

impl Limit {
    /// The limit in `line`, without its mark.
    fn read(line: &str) -> Self {
        if let Some((name, formula)) = line.split_once(" left out is checked as ") {
            return Self::WorkedOut(name.to_owned(), formula.to_owned());
        }
        let words: Vec<&str> = line.split(' ').collect();
        let bound = |word: &str| word.parse().unwrap_or_else(|_| panic!("a number: {line}"));
        match words[..] {
            [name, ">=", least] => Self::AtLeast(name.to_owned(), bound(least)),
            [name, "<=", most] => Self::AtMost(name.to_owned(), bound(most)),
            [
                dividend,
                "/",
                divisor,
                ">=",
                least,
                "if",
                mode,
                "is",
                ref members @ ..,
            ] => {
                let members = members.split(|word| *word == "or").map(|member| {
                    let [member] = member else {
                        panic!("members with `or` between them: {line}");
                    };
                    (*member).to_owned()
                });
                let quotient = Quotient {
                    dividend: dividend.to_owned(),
                    divisor: divisor.to_owned(),
                    mode: mode.to_owned(),
                    members: members.collect(),
                };
                Self::QuotientAtLeast(quotient, bound(least))
            }
            _ => panic!("say in this test what a load does at the limit `{line}`"),
        }
    }
}

fn metadata(class: &str) -> &'static ClassMetadata {
    class_metadata()
        .iter()
        .find(|meta| meta.class_path == class)
        .unwrap_or_else(|| panic!("{class} is a registered class"))
}

/// The marked lines of each parameter in a class object of the report, without the mark.
fn marked_lines(class: &Json) -> BTreeMap<String, Vec<String>> {
    let mut lines = BTreeMap::new();
    for parameter in class["parameters"].as_array().expect("parameters") {
        let marked: Vec<String> = parameter["range"]
            .as_array()
            .expect("a list")
            .iter()
            .filter_map(|line| line.as_str().expect("a string").strip_suffix(MARK))
            .map(str::to_owned)
            .collect();
        if !marked.is_empty() {
            let name = parameter["name"].as_str().expect("a name");
            lines.insert(name.to_owned(), marked);
        }
    }
    lines
}

/// A connector of the document: its data type, its side and what it is wired to.
fn connector(id: &str, kind: CatalogPortKind, side: &str, target: Option<&str>) -> Json {
    let kind = match kind {
        CatalogPortKind::Real => "Real",
        CatalogPortKind::Integer => "Integer",
        CatalogPortKind::Boolean => "Boolean",
    };
    let mut node = json!({
        "@id": id,
        "@type": format!("S231:{kind}{side}"),
        "S231:isOfDataType": {"@id": format!("S231:{kind}")},
    });
    if let Some(target) = target {
        node["S231:isConnectedTo"] = json!([{"@id": target}]);
    }
    node
}

/// The codes of the refusal of a CXF document with one block of `class` and `values`, every port of
/// it on the boundary, or none if it loads. The document is written here because `oce_author::emit`
/// refuses a value outside a limit before the engine sees it.
fn load(class: &str, values: &BTreeMap<String, f64>) -> Vec<DiagCode> {
    load_in_mode(class, values, None)
}

/// The same with an enumeration parameter: its name and the path of one of its members.
fn load_in_mode(
    class: &str,
    values: &BTreeMap<String, f64>,
    mode: Option<(&str, &str)>,
) -> Vec<DiagCode> {
    let ports = class_ports(class, &[]).or_else(|_| {
        // A class with a required parameter has no ports at the default table.
        let required: Vec<(&str, Value)> = metadata(class)
            .parameters
            .iter()
            .filter(|parameter| parameter.default == CatalogDefault::Required)
            .map(|parameter| (parameter.name, Value::Real(1.0)))
            .collect();
        class_ports(class, &required)
    });
    let ports = ports.unwrap_or_else(|error| panic!("{class}: {error}"));
    let reference = |id: &String| json!({ "@id": id });
    let (mut graph, mut parameters) = (Vec::new(), Vec::new());
    let (mut block_inputs, mut block_outputs) = (Vec::new(), Vec::new());
    let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
    for port in &ports.inputs {
        let (outer, inner) = (
            format!("{ROOT}.{}In", port.name),
            format!("{ROOT}.blk.{}", port.name),
        );
        graph.push(connector(&outer, port.kind, "Input", Some(&inner)));
        graph.push(connector(&inner, port.kind, "Input", None));
        inputs.push(reference(&outer));
        block_inputs.push(reference(&inner));
    }
    for port in &ports.outputs {
        let (outer, inner) = (
            format!("{ROOT}.{}Out", port.name),
            format!("{ROOT}.blk.{}", port.name),
        );
        graph.push(connector(&inner, port.kind, "Output", Some(&outer)));
        graph.push(connector(&outer, port.kind, "Output", None));
        outputs.push(reference(&outer));
        block_outputs.push(reference(&inner));
    }
    for (name, value) in values {
        let id = format!("{ROOT}.blk.{name}");
        parameters.push(reference(&id));
        graph.push(json!({
            "@id": id,
            "@type": "S231:Parameter",
            "S231:isOfDataType": {"@id": "S231:Real"},
            "S231:value": {
                "@value": format!("{value:?}"),
                "@type": "http://www.w3.org/2001/XMLSchema#double",
            },
        }));
    }
    if let Some((name, member)) = mode {
        let id = format!("{ROOT}.blk.{name}");
        parameters.push(reference(&id));
        graph.push(json!({"@id": id, "S231:value": member}));
    }
    graph.push(json!({
        "@id": format!("{ROOT}.blk"),
        "@type": format!("http://example.org#Buildings.Controls.OBC.{class}"),
        "S231:hasParameter": parameters,
        "S231:hasInput": block_inputs,
        "S231:hasOutput": block_outputs,
    }));
    graph.push(json!({
        "@id": ROOT,
        "@type": "S231:Block",
        "S231:hasInput": inputs,
        "S231:hasOutput": outputs,
        "S231:containsBlock": [{"@id": format!("{ROOT}.blk")}],
    }));
    let document = json!({
        "@context": {"S231": "http://data.ashrae.org/S231#"},
        "@graph": graph,
    });
    let document = serde_json::to_vec(&document).expect("serializes");
    match Engine::new().load_cxf(&document) {
        Ok(_) => Vec::new(),
        Err(error) => error.diagnostics().iter().map(|found| found.code).collect(),
    }
}

/// A table that loads: each required parameter is 1, and each parameter with a limit is at it.
fn table_at_the_limits(class: &str, limits: &[Limit]) -> BTreeMap<String, f64> {
    let required = metadata(class)
        .parameters
        .iter()
        .filter(|parameter| parameter.default == CatalogDefault::Required)
        .map(|parameter| (parameter.name.to_owned(), 1.0));
    let at = limits.iter().filter_map(|limit| match limit {
        Limit::AtLeast(name, bound) | Limit::AtMost(name, bound) => Some((name.clone(), *bound)),
        Limit::WorkedOut(..) | Limit::QuotientAtLeast(..) => None,
    });
    required.chain(at).collect()
}

/// `formula`, a product of numbers and of the one parameter `operand`, at `value`.
fn product(formula: &str, operand: &str, value: f64) -> f64 {
    let factor = |word: &str| {
        if word == operand {
            value
        } else {
            word.parse()
                .unwrap_or_else(|_| panic!("say in this test how to work out `{formula}`"))
        }
    };
    formula.split(" * ").map(factor).product()
}

/// A load refuses a value of `parameter` that is worked out from `operand` by `formula` exactly
/// where it refuses the same value written out, and it does refuse one.
fn assert_checked_when_left_out(
    class: &str,
    at_the_limits: &BTreeMap<String, f64>,
    parameter: &str,
    operand: &str,
    formula: &str,
) {
    let mut refused_only_when_left_out = 0;
    for value in [-1.0, 0.0, 1e-36, 1e-17, 1.0, 4.0] {
        let mut given = at_the_limits.clone();
        given.insert(operand.to_owned(), value);
        given.insert(parameter.to_owned(), product(formula, operand, value));
        let written_out = load(class, &given);
        given.insert(parameter.to_owned(), 1.0);
        let sound = load(class, &given);
        given.remove(parameter);
        let left_out = load(class, &given);
        let label = format!("{class}: {operand} = {value:e}: {left_out:?}, {written_out:?}");
        assert_eq!(left_out.is_empty(), written_out.is_empty(), "{label}");
        refused_only_when_left_out += usize::from(sound.is_empty() && !left_out.is_empty());
    }
    assert!(refused_only_when_left_out > 0, "{class}: {formula}");
}

/// A load refuses a quotient one double below `least` in the modes that the line names, and in no
/// other mode of the class; with the mode left out it refuses none. At `least` it refuses nothing.
fn assert_quotient_enforced(
    class: &str,
    at_the_limits: &BTreeMap<String, f64>,
    quotient: &Quotient,
    least: f64,
) {
    let Quotient {
        dividend,
        divisor,
        mode,
        members,
    } = quotient;
    let parameters = &metadata(class).parameters;
    let declared = parameters.iter().find(|parameter| parameter.name == mode);
    let ValueType::Enum(id) = declared.expect("a parameter").value_type else {
        panic!("{class}: {mode} is an enumeration");
    };
    let enumeration = enumeration_types().find(|row| row.id == Some(id));
    let enumeration = enumeration.expect("a CDL enumeration");
    let all = enumeration.members;
    assert!(members.iter().all(|member| all.contains(&member.as_str())));
    assert!(members.len() < all.len(), "{class}: {members:?}");
    for (above, below, enough) in [
        (least, 1.0, true),
        (0.1, 0.1 / least, true),
        (least, 1.0_f64.next_up(), false),
        (0.1, (0.1 / least).next_up(), false),
    ] {
        assert_eq!(above / below >= least, enough, "{above:e}/{below:e}");
        let mut table = at_the_limits.clone();
        table.insert(dividend.clone(), above);
        table.insert(divisor.clone(), below);
        for member in all {
            let judged = members.iter().any(|named| named == member);
            let expected = [DiagCode::ParameterOutOfRange];
            let expected = &expected[..usize::from(judged && !enough)];
            let path = format!("{}.{member}", enumeration.qualified_path);
            assert_eq!(
                load_in_mode(class, &table, Some((mode, &path))),
                expected,
                "{class} {member}: {above:e}/{below:e}"
            );
        }
        assert_eq!(load(class, &table), [], "{class}: {above:e}/{below:e}");
    }
}

/// Hold what the command shows for the class of `row` to the row and to a load.
fn assert_shown_and_enforced(row: &ParameterLimits) {
    let class = row.class_path;
    let report = describe(metadata(class), true).report();
    let shown = marked_lines(&report["class"]);
    let distinct: BTreeSet<&String> = shown.values().flatten().collect();
    assert_eq!(
        distinct.len(),
        row.rules.len() + row.worked_out.len(),
        "{class}: one line for each limit of the row: {shown:?}"
    );
    let limits: Vec<Limit> = distinct.iter().map(|line| Limit::read(line)).collect();
    let at_the_limits = table_at_the_limits(class, &limits);
    assert_eq!(load(class, &at_the_limits), [], "{class}: {limits:?}");
    for limit in &limits {
        let (name, outside) = match limit {
            Limit::AtLeast(name, bound) => (name, bound.next_down()),
            Limit::AtMost(name, bound) => (name, bound.next_up()),
            Limit::WorkedOut(name, formula) => {
                let operand = row.worked_out.iter().find(|limit| limit.parameter == name);
                let operand = operand.expect("a worked-out value of the row").operand;
                // Listed for both, since the operand is the value to correct.
                let line = format!("{name} left out is checked as {formula}");
                for about in [name.as_str(), operand] {
                    assert!(shown[about].contains(&line), "{class} {about}");
                }
                assert_checked_when_left_out(class, &at_the_limits, name, operand, formula);
                continue;
            }
            Limit::QuotientAtLeast(quotient, least) => {
                // Listed for all three, since a change of any one of them can break it.
                for about in [&quotient.dividend, &quotient.divisor, &quotient.mode] {
                    let shown = shown[about].iter().map(|line| Limit::read(line));
                    assert!(shown.into_iter().any(|shown| shown == *limit), "{about}");
                }
                assert_quotient_enforced(class, &at_the_limits, quotient, *least);
                continue;
            }
        };
        assert!(!shown[name].is_empty(), "{class} {name}");
        let mut table = at_the_limits.clone();
        table.insert(name.clone(), outside);
        assert_eq!(
            load(class, &table),
            [DiagCode::ParameterOutOfRange],
            "{class}: {name} = {outside:e}"
        );
    }
}

#[test]
fn catalog_shows_every_limit_that_a_load_enforces_beside_the_catalogs_rules() {
    assert!(!parameter_limits().is_empty());
    for row in parameter_limits() {
        assert_shown_and_enforced(row);
    }
}

/// The list of all classes shows the same lines, and marks none in a class without a row.
#[test]
fn the_list_of_all_classes_marks_the_limits_of_the_rows_and_no_other_line() {
    let run = oce(&["catalog", "--json"], b"");
    assert_eq!(run.code, 0);
    let report = run.report();
    let mut classes = BTreeSet::new();
    for class in report["classes"].as_array().expect("classes") {
        let path = class["class_path"].as_str().expect("a path");
        let alone = describe(metadata(path), true).report();
        assert_eq!(marked_lines(class), marked_lines(&alone["class"]), "{path}");
        if !marked_lines(class).is_empty() {
            classes.insert(path.to_owned());
        }
    }
    let rows: BTreeSet<String> = parameter_limits()
        .iter()
        .map(|row| row.class_path.to_owned())
        .collect();
    assert_eq!(classes, rows);
}

#[test]
fn a_formula_is_worked_out_as_a_product() {
    let bits = |formula, operand, value| product(formula, operand, value).to_bits();
    assert_eq!(
        bits("0.01 * period", "period", 35.0),
        (0.01 * 35.0_f64).to_bits()
    );
    assert_eq!(bits("k * 10.0", "k", 0.3), (0.3 * 10.0_f64).to_bits());
}

#[test]
fn catalog_describes_the_limits_as_text_and_json() {
    let threshold = ["catalog", "CDL.Reals.GreaterThreshold"];
    case("catalog_greater_threshold", 0, &threshold, b"");
    let json = [&threshold[..], &["--json"]].concat();
    case("catalog_greater_threshold_json", 0, &json, b"");
    let slew = [
        "catalog",
        "CDL.Reals.LimitSlewRate",
        "--param",
        "raisingSlewRate=1",
    ];
    case("catalog_limit_slew_rate", 0, &slew, b"");
    // A value that the shown limit does not allow is refused by the command too.
    let refused = [&threshold[..], &["--param", "h=-1"]].concat();
    case("catalog_limit_refusal", 1, &refused, b"");
}
