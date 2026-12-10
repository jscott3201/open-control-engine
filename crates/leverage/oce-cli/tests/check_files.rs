//! `oce check` against the facade, against `oce id` and against its byte bound (check note
//! `docs/design/check.md`, "Test plan"; GitHub issue #574).
//!
//! - **Oracle.** Over every tracked CXF document under `crates/`, each key of the report equals
//!   the facade accessor it is read from in a fresh engine, each printed value decoded back (a
//!   Real to its bits, a member to its ordinal) rather than the facade's value spelled again, and
//!   the `inputs` table's paths, types and bounds equal `Engine::input_definitions()`'s. A document the engine refuses is `not-loadable` with the
//!   engine's codes. Over every tracked authored fixture, `check` and `id` agree on the exit and
//!   `content_id` is the id `id` prints.
//! - **Edge cases.** More than 64 load warnings; a document whose parameter rows would spell one
//!   path; hostile CXF; the report at `MAX_CHECK_REPORT_BYTES` and one byte over, built from a
//!   long IRI under a `@context` prefix.
//! - **Determinism.** A second run, stdin and a file, two namespaces and a reversed authored
//!   order.

mod support;

use std::fs;

use oce_api::{Engine, ExecutionMode, Value as EngineValue, ValueType};
use oce_cli::MAX_CHECK_REPORT_BYTES;
use serde_json::{Value, json};
use support::{
    CHECK_LOAD_KEYS as LOAD_KEYS, Run, author_fixture, authored_fixtures, crate_dir, oce, oce_in,
    scratch, tracked_cxf_documents,
};

/// The repository root as seen from the crate directory every run starts in.
const REPO: &str = "../../..";

fn bytes_of(relative: &str) -> Vec<u8> {
    fs::read(crate_dir().join(relative)).unwrap_or_else(|_| panic!("fixture {relative}"))
}

/// A run's report, after checking that it is one, that `command` is `check`, and that the load
/// keys are present exactly when the exit is 0.
fn report(run: &Run) -> Value {
    let report = run.report();
    assert_eq!(report["command"], "check", "{}", run.transcript());
    for key in LOAD_KEYS {
        assert_eq!(
            report.get(key).is_some(),
            run.code == 0,
            "{key}\n{}",
            run.transcript()
        );
    }
    report
}

// --- the second spelling, from the facade ---

fn type_of(value_type: ValueType) -> &'static str {
    match value_type {
        ValueType::Real => "Real",
        ValueType::Integer => "Integer",
        ValueType::Boolean => "Boolean",
        ValueType::String => "String",
        ValueType::Enum(_) => "Enum",
    }
}

fn enumeration_of(value_type: ValueType) -> Value {
    match value_type {
        ValueType::Enum(id) => json!(oce_api::enumeration_class_path(id).expect("known")),
        _ => Value::Null,
    }
}

/// A facade value as the oracle compares it, never through the report's spelling: a Real by its
/// 64 bits, an enumeration member by its class path and ordinal.
fn raw(value: &EngineValue) -> Value {
    match value {
        EngineValue::Real(x) => json!({ "real": format!("{:016x}", x.to_bits()) }),
        EngineValue::Integer(i) => json!({ "integer": i }),
        EngineValue::Boolean(b) => json!({ "boolean": b }),
        EngineValue::String(s) => json!({ "string": &**s }),
        EngineValue::Enum { class, ordinal } => {
            json!({ "member": [oce_api::enumeration_class_path(*class), ordinal] })
        }
    }
}

fn optional(value: Option<&EngineValue>) -> Value {
    value.map_or(Value::Null, raw)
}

/// A printed `{ "kind", "value" }` decoded back to [`raw`]'s form: a number, or `"0x"` and 16 hex
/// digits, back to a Real's bits (each spelling only where it belongs: the digits for a
/// non-finite Real or negative zero, a number for every other), a member's name back to its
/// ordinal through the facade's table. `null` stays `null`.
fn decoded(printed: &Value, enumeration: &Value) -> Value {
    if printed.is_null() {
        return Value::Null;
    }
    let object = printed.as_object().expect("a value is an object");
    assert_eq!(object.len(), 2, "{printed}");
    let value = &printed["value"];
    match printed["kind"].as_str().expect("a kind") {
        "real" => {
            let bits = match value {
                Value::Number(number) => {
                    let x = number.as_f64().expect("a binary64");
                    assert!(
                        x.is_finite() && x.to_bits() != (-0.0_f64).to_bits(),
                        "{printed}: spelled as a number"
                    );
                    x.to_bits()
                }
                Value::String(text) => {
                    let digits = text.strip_prefix("0x").expect("`0x` and its digits");
                    assert_eq!(digits.len(), 16, "{printed}");
                    assert!(
                        digits
                            .bytes()
                            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                    );
                    let bits = u64::from_str_radix(digits, 16).expect("hex");
                    let x = f64::from_bits(bits);
                    assert!(
                        !x.is_finite() || bits == (-0.0_f64).to_bits(),
                        "{printed}: an ordinary Real spelled as bits"
                    );
                    bits
                }
                other => panic!("a Real spelled as {other}"),
            };
            json!({ "real": format!("{bits:016x}") })
        }
        "integer" => json!({ "integer": value.as_i64().expect("an integer") }),
        "boolean" => json!({ "boolean": value.as_bool().expect("a boolean") }),
        "string" => json!({ "string": value.as_str().expect("a string") }),
        "member" => {
            let class_path = enumeration
                .as_str()
                .expect("a member names its enumeration");
            let row = oce_api::enumeration(class_path).expect("a known enumeration");
            let name = value.as_str().expect("a member name");
            let Some(oce_api::MemberValue::Ordinal(ordinal)) = row.member_value(name) else {
                panic!("`{name}` is no member of {class_path}")
            };
            json!({ "member": [class_path, ordinal] })
        }
        other => panic!("a kind outside the spelling: {other}"),
    }
}

/// A printed row with its `value`, `min` and `max` decoded ([`decoded`]).
fn decoded_row(row: &Value) -> Value {
    let mut row = row.clone();
    let enumeration = row["enumeration"].clone();
    for key in ["value", "min", "max"] {
        if let Some(value) = row.get(key).cloned() {
            row[key] = decoded(&value, &enumeration);
        }
    }
    row
}

fn label(text: Option<&str>) -> Value {
    text.map_or(Value::Null, |text| json!(text))
}

/// The load keys `check` must print for `cxf`, read from a fresh engine; `Err` with the
/// engine's diagnostic codes when it refuses the document.
fn expected(cxf: &[u8]) -> Result<Value, Vec<String>> {
    let mut engine = Engine::with_execution_mode(ExecutionMode::Reference);
    let report = match engine.load_cxf(cxf) {
        Ok((report, _)) => report,
        Err(error) => {
            return Err(error
                .all_diagnostics()
                .map(|d| d.code.as_str().to_owned())
                .collect());
        }
    };
    let topology = engine.topology();
    let definitions = engine.input_definitions().expect("a loaded engine");
    assert_eq!(definitions.len(), topology.boundary_inputs.len());
    let mut inputs = Vec::new();
    for (input, definition) in topology.boundary_inputs.iter().zip(&definitions) {
        // The input definitions are the same inputs, in the same order, with the same bounds.
        assert_eq!(&*input.path, definition.path);
        assert_eq!(input.value_type, definition.value_type);
        assert_eq!(
            optional(input.min.as_ref()),
            optional(definition.min.as_ref())
        );
        assert_eq!(
            optional(input.max.as_ref()),
            optional(definition.max.as_ref())
        );
        inputs.push(json!({
            "display_unit": label(input.display_unit.as_deref()),
            "enumeration": enumeration_of(input.value_type),
            "max": optional(definition.max.as_ref()),
            "min": optional(definition.min.as_ref()),
            "path": definition.path,
            "quantity": label(input.quantity.as_deref()),
            "type": type_of(definition.value_type),
            "unit": label(input.unit.as_deref()),
        }));
    }
    let mut outputs: Vec<_> = topology.boundary_outputs.iter().collect();
    outputs.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    let outputs: Vec<Value> = outputs
        .into_iter()
        .map(|output| {
            json!({
                "display_unit": label(output.display_unit.as_deref()),
                "driver_path": &*output.driver_path,
                "enumeration": enumeration_of(output.value_type),
                "path": &*output.path,
                "quantity": label(output.quantity.as_deref()),
                "type": type_of(output.value_type),
                "unit": label(output.unit.as_deref()),
            })
        })
        .collect();
    let mut parameters = engine.params().to_vec();
    parameters.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let bound = |bound: Option<f64>| bound.map_or(Value::Null, |b| raw(&EngineValue::Real(b)));
    let parameters: Vec<Value> = parameters
        .into_iter()
        .map(|(path, value, attrs)| {
            json!({
                "enumeration": enumeration_of(attrs.value_type),
                "max": bound(attrs.max),
                "min": bound(attrs.min),
                "path": path,
                "type": type_of(attrs.value_type),
                "value": raw(&value),
            })
        })
        .collect();
    let warnings: Vec<&str> = report.warnings.iter().map(|w| w.code.as_str()).collect();
    Ok(json!({
        "block_count": topology.blocks.len(),
        "content_id": engine.content_id().expect("an id").to_string(),
        "inputs": inputs,
        "load_warnings": warnings.iter().take(64).collect::<Vec<_>>(),
        "load_warnings_total": warnings.len(),
        "outputs": outputs,
        "parameters": parameters,
    }))
}

// --- the oracle ---

#[test]
fn every_key_is_its_facade_accessor_over_every_tracked_cxf_document() {
    let (mut loaded, mut refused, mut elided_with_unit) = (0, 0, 0);
    for path in tracked_cxf_documents() {
        let relative = format!("{REPO}/{path}");
        let run = oce(&["check", &relative, "--from", "cxf"], b"");
        let report = report(&run);
        assert_eq!(report["form"], "cxf", "{path}");
        assert!(
            report.get("stages").is_none(),
            "{path}: a CXF document has no stage"
        );
        match expected(&bytes_of(&relative)) {
            Ok(keys) => {
                assert_eq!(run.code, 0, "{path}\n{}", run.transcript());
                for key in LOAD_KEYS {
                    let printed = match &report[key] {
                        Value::Array(rows) if key != "load_warnings" => {
                            Value::Array(rows.iter().map(decoded_row).collect())
                        }
                        other => other.clone(),
                    };
                    assert_eq!(printed, keys[key], "{path}: {key}");
                }
                elided_with_unit += report["outputs"]
                    .as_array()
                    .expect("outputs")
                    .iter()
                    .filter(|o| o["path"] != o["driver_path"] && !o["unit"].is_null())
                    .count();
                loaded += 1;
            }
            Err(codes) => {
                assert_eq!(run.code, 2, "{path}\n{}", run.transcript());
                let errors = report["errors"].as_array().expect("errors");
                assert_eq!(errors.len(), 1, "{path}");
                assert_eq!(errors[0]["code"], "not-loadable", "{path}");
                assert_eq!(errors[0]["at"], "input", "{path}");
                // The key is written only when the refusal carries a code (a refusal without
                // a diagnostic, such as a schedule refusal, has none).
                let written = errors[0].get("diagnostic_codes").cloned();
                assert_eq!(written, (!codes.is_empty()).then(|| json!(codes)), "{path}");
                refused += 1;
            }
        }
    }
    // Floors, not pins (138 load and 77 are refused today): a CXF fixture added in any crate is
    // checked here without an edit, as `import_corpus.rs` classifies it, and the floors keep the
    // comparison from passing over an emptied corpus. An elided root output carries its declared
    // unit, read from the topology, in many of them.
    assert!(
        loaded >= 130 && refused >= 70,
        "{loaded} load, {refused} refused"
    );
    assert!(elided_with_unit > 50, "{elided_with_unit}");
}

#[test]
fn a_zero_input_maximum_validates_and_has_the_same_id_in_check_and_id() {
    let text = b"sequence empty_max\nderived_from none\nout y : Real\n\
                 block maximum = CDL.Reals.MultiMax(nin = 0)\nmaximum.y -> y\n";
    let validated = oce(&["validate", "-", "--from", "text"], text);
    assert_eq!(validated.code, 0, "{}", validated.transcript());
    assert_eq!(validated.report()["stages"], json!(["author", "engine"]));

    let checked = oce(&["check", "-", "--from", "text"], text);
    assert_eq!(checked.code, 0, "{}", checked.transcript());
    let checked = report(&checked);
    assert_eq!(checked["block_count"], 1);
    assert_eq!(checked["inputs"], json!([]));
    let id = oce(&["id", "-", "--from", "text"], text);
    assert_eq!(id.code, 0, "{}", id.transcript());
    assert!(id.stdout_text().starts_with("oce:canon1:"));
    assert_eq!(checked["content_id"], id.stdout_text().trim_end());
}

#[test]
fn check_and_id_agree_over_every_tracked_authored_fixture() {
    let fixtures = authored_fixtures();
    let (mut loads, mut answered_no, mut refused) = (0, 0, 0);
    for path in &fixtures {
        let check = oce(&["check", path], b"");
        let id = oce(&["id", path, "--json"], b"");
        let (check_report, id_report) = (report(&check), id.report());
        assert_eq!(check_report["form"], id_report["form"], "{path}");
        assert_eq!(
            check_report.get("stages"),
            id_report.get("stages"),
            "{path}"
        );
        assert_eq!(check_report["findings"], id_report["findings"], "{path}");
        match (check.code, id.code) {
            (0, 0) => {
                assert_eq!(
                    check_report["content_id"], id_report["content_id"],
                    "{path}"
                );
                loads += 1;
            }
            (1, 2) => {
                // `id` adds the one error that says why it has no id; `check` answers no.
                assert_eq!(check_report["errors"], json!([]), "{path}");
                assert_eq!(id_report["errors"][0]["code"], "not-loadable", "{path}");
                answered_no += 1;
            }
            (2, 2) => {
                assert_eq!(check_report["errors"], id_report["errors"], "{path}");
                refused += 1;
            }
            other => panic!("{path}: check and id disagree: {other:?}"),
        }
    }
    // Pinned, so that a fixture added later is classified here.
    assert_eq!(
        (loads, answered_no, refused, fixtures.len()),
        (13, 16, 14, 43)
    );
}

// --- edge cases ---

#[test]
fn more_than_sixty_four_load_warnings_are_capped_beside_their_total() {
    // Seventy unused boundary inputs: stage 1 knows nothing of them, so the emitter writes the
    // document, and the engine loads it with one warning each.
    let mut text = String::from("sequence many\nderived_from none\nin u : Real\nout y : Real\n");
    for i in 0..70 {
        text.push_str(&format!("in s{i} : Real\n"));
    }
    text.push_str("block g = CDL.Reals.Abs\nu -> g.u\ng.y -> y\n");
    let sequence = oce_author::parse_text(&text).expect("the text parses");
    let cxf = oce_author::emit(&sequence, &oce_author::EmitOptions::new()).expect("stage 1 passes");
    let dir = scratch("check_many_warnings");
    fs::write(dir.join("many.cxf.json"), &cxf).expect("write");
    let run = oce_in(&dir, &["check", "many.cxf.json"], b"");
    assert_eq!(run.code, 0, "{}", run.transcript());
    let report = report(&run);
    let keys = expected(&cxf).expect("the document loads");
    assert_eq!(report["load_warnings_total"], 70);
    assert_eq!(report["load_warnings"].as_array().map(Vec::len), Some(64));
    assert_eq!(report["load_warnings"], keys["load_warnings"]);
    assert!(
        report["load_warnings"]
            .as_array()
            .expect("warnings")
            .iter()
            .all(|code| code == "unused-boundary-input")
    );
    // The unused inputs are not executable inputs: the table lists `u` alone.
    assert_eq!(report["inputs"].as_array().map(Vec::len), Some(1));
    // The same sequence as text answers no: stage 2 makes each such warning an error finding.
    fs::write(dir.join("many.oce"), &text).expect("write");
    assert_eq!(oce_in(&dir, &["check", "many.oce"], b"").code, 1);
}

#[test]
fn block_count_leaves_out_the_block_a_pass_through_lowers_to() {
    // Check note, ruling 7: `Topology::blocks`, never `LoadReport::block_count`, which counts the
    // reserved lowering block of a boundary pass-through.
    let path = "../../oce-api/tests/fixtures/content_id/pass_through.jsonld";
    let report = report(&oce(&["check", path], b""));
    let mut engine = Engine::new();
    let (load, _) = engine.load_cxf(&bytes_of(path)).expect("the fixture loads");
    let authored = engine.topology().blocks.len();
    assert_eq!(report["block_count"], authored);
    assert_eq!(authored, 1);
    assert_eq!(load.block_count, 2, "the load counts the lowering block");
    let outputs = report["outputs"].as_array().expect("outputs");
    assert!(
        outputs.iter().any(|o| o["path"] == o["driver_path"]),
        "a pass-through"
    );
}

#[test]
fn a_document_whose_parameter_rows_would_spell_one_path_does_not_load() {
    // A scalar `k_1` beside the array `k` of a `MultiSum` names the array's first element twice.
    // The engine refuses the document, so no report lists two rows of one path; the sort that
    // would keep them in entry order is pinned by the crate's unit tests.
    let text = "sequence dup\nderived_from none\nin a : Real\nin b : Real\nout y : Real\n\
                block g = CDL.Reals.MultiSum(nin = 2, k = [1.0, 2.0])\na -> g.u_1\nb -> g.u_2\ng.y -> y\n";
    let sequence = oce_author::parse_text(text).expect("the text parses");
    let cxf = oce_author::emit(&sequence, &oce_author::EmitOptions::new()).expect("emits");
    let mut document: Value = serde_json::from_slice(&cxf).expect("JSON");
    let graph = document["@graph"].as_array_mut().expect("a graph");
    let block = graph
        .iter_mut()
        .find(|node| node["@id"] == "urn:oce:author:dup.g")
        .expect("the block");
    block["S231:hasParameter"]
        .as_array_mut()
        .expect("parameters")
        .push(json!({ "@id": "urn:oce:author:dup.g.k_1" }));
    graph.push(json!({
        "@id": "urn:oce:author:dup.g.k_1",
        "@type": "S231:Parameter",
        "S231:isOfDataType": { "@id": "S231:Real" },
        "S231:value": 5.0,
    }));
    let bytes = serde_json::to_vec(&document).expect("JSON");
    let run = oce(&["check", "-", "--from", "cxf"], &bytes);
    assert_eq!(run.code, 2, "{}", run.transcript());
    let report = report(&run);
    assert_eq!(report["errors"][0]["code"], "not-loadable");
    assert_eq!(
        report["errors"][0]["diagnostic_codes"],
        json!(["array-flatten-collision"])
    );
}

#[test]
fn hostile_cxf_is_not_loadable_and_never_a_panic() {
    let junk: Vec<u8> = (0..4096u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    let deep = [vec![b'['; 200_000], vec![b']'; 200_000]].concat();
    let cases: [(&str, &[u8]); 8] = [
        ("empty", b""),
        ("junk", &junk),
        ("bad UTF-8", b"{\"@graph\": \"\xc3\x28\"}"),
        ("a byte-order mark", b"\xef\xbb\xbf{}"),
        ("null", b"null"),
        ("an empty graph", b"{\"@graph\": []}"),
        ("deep nesting", &deep),
        (
            "a truncated document",
            b"{\"@graph\": [{\"@id\": \"urn:a#top\"",
        ),
    ];
    for (what, bytes) in cases {
        let run = oce(&["check", "-", "--from", "cxf"], bytes);
        assert_eq!(run.code, 2, "{what}");
        assert!(run.stderr.is_empty(), "{what}");
        let report = report(&run);
        assert_eq!(report["errors"][0]["code"], "not-loadable", "{what}");
        assert_eq!(report["errors"].as_array().map(Vec::len), Some(1), "{what}");
    }
}

// --- determinism ---

#[test]
fn a_second_run_and_stdin_print_the_same_bytes_as_a_file() {
    for (path, form) in [
        (author_fixture("emit/every_element.cxf.json"), "cxf"),
        (author_fixture("text/every_element.oce"), "text"),
        (author_fixture("wire/every_element.json"), "wire"),
    ] {
        let first = oce(&["check", &path], b"");
        assert_eq!(first.code, 0, "{}", first.transcript());
        assert_eq!(first.stdout, oce(&["check", &path], b"").stdout, "{form}");
        let stdin = oce(&["check", "-", "--from", form], &bytes_of(&path));
        let (mut from_file, from_stdin) = (report(&first), report(&stdin));
        from_file["input"] = json!("-");
        assert_eq!(from_file, from_stdin, "{form}");
    }
    // The three forms of one sequence report the same load, the form and the stages apart.
    let report_of = |path: String| {
        let mut report = report(&oce(&["check", &path], b""));
        for key in ["form", "input", "stages"] {
            report.as_object_mut().expect("an object").remove(key);
        }
        report
    };
    let cxf = report_of(author_fixture("emit/every_element.cxf.json"));
    assert_eq!(cxf, report_of(author_fixture("text/every_element.oce")));
    assert_eq!(cxf, report_of(author_fixture("wire/every_element.json")));
}

#[test]
fn a_namespace_moves_every_path_and_nothing_else() {
    let text = author_fixture("text/every_element.oce");
    let plain = oce(&["check", &text], b"").stdout_text().to_owned();
    for namespace in ["urn:plant:ahu1#", "https://example.org/site/", "a:"] {
        let moved = oce(&["check", &text, "--namespace", namespace], b"");
        assert_eq!(moved.code, 0, "{}", moved.transcript());
        assert_eq!(
            moved.stdout_text(),
            plain.replace("urn:oce:author:", namespace),
            "{namespace}"
        );
    }
}

#[test]
fn a_reversed_authored_order_reports_the_same_tables() {
    // Every list of the wire form reversed: blocks, boundaries, parameters and connections.
    let wire = author_fixture("wire/every_element.json");
    let mut document: Value = serde_json::from_slice(&bytes_of(&wire)).expect("JSON");
    let mut reversed = 0;
    for (_, value) in document.as_object_mut().expect("an object") {
        if let Value::Array(items) = value
            && items.len() > 1
        {
            items.reverse();
            reversed += 1;
        }
    }
    assert!(reversed >= 4, "{reversed} lists reversed");
    let dir = scratch("check_reversed");
    fs::write(
        dir.join("reversed.json"),
        serde_json::to_vec(&document).expect("JSON"),
    )
    .expect("write");
    let forward = report(&oce(&["check", &wire], b""));
    let mut backward = report(&oce_in(&dir, &["check", "reversed.json"], b""));
    backward["input"] = forward["input"].clone();
    assert_eq!(backward, forward);
    // The sorted tables are in path order, so reversing the authored order changed nothing.
    for table in ["inputs", "outputs", "parameters"] {
        let paths: Vec<&str> = forward[table]
            .as_array()
            .expect("a table")
            .iter()
            .map(|row| row["path"].as_str().expect("a path"))
            .collect();
        let mut sorted = paths.clone();
        sorted.sort_unstable();
        assert_eq!(paths, sorted, "{table}");
        assert!(paths.len() > 1, "{table}");
    }
}

// --- the byte bound ---

/// The declared outputs [`long_iri_document`] drives from one block output.
const SHARED_DRIVER_OUTPUTS: usize = 16;

/// A document whose report repeats one long IRI: an `Abs` block whose output port is named under
/// the `@context` prefix `p`, bound to an IRI of `long` bytes, and drives
/// [`SHARED_DRIVER_OUTPUTS`] declared outputs, so each output row spells that IRI as its
/// `driver_path`; and an `Assert` whose message, `message` bytes long, is the one-byte knob.
/// Every other node is named under `urn:x:`. The document spells the port's name twice (its
/// node, which carries its connections, and the block's reference to it), which the engine's
/// 8 MiB budget on what `@context` expansion adds admits. A parameter path does not amplify as
/// far: the engine holds the paths of a document's scalar parameters to 8 MiB together, and the
/// paths of its array elements under one IRI did not fill 32 MiB either.
fn long_iri_document(long: usize, message: usize) -> Vec<u8> {
    let mut text = String::from("sequence big\nderived_from none\nin u : Real\nin b : Boolean\n");
    for i in 0..SHARED_DRIVER_OUTPUTS {
        text.push_str(&format!("out y{i} : Real\n"));
    }
    text.push_str("block g = CDL.Reals.Abs\n");
    text.push_str(&format!(
        "block msg = CDL.Utilities.Assert(message = \"{}\")\n",
        "m".repeat(message)
    ));
    text.push_str("u -> g.u\nb -> msg.u\n");
    for i in 0..SHARED_DRIVER_OUTPUTS {
        text.push_str(&format!("g.y -> y{i}\n"));
    }
    let sequence = oce_author::parse_text(&text).expect("the text parses");
    let options = oce_author::EmitOptions::new().with_namespace("urn:x:");
    let cxf =
        String::from_utf8(oce_author::emit(&sequence, &options).expect("emits")).expect("UTF-8");
    let named = cxf.matches("\"urn:x:big.g.y\"").count();
    assert_eq!(
        named, 2,
        "the port's node, which carries its connections, and the block's reference"
    );
    let cxf = cxf.replace("\"urn:x:big.g.y\"", "\"p:big.g.y\"");
    let context = "\"S231\": \"http://data.ashrae.org/S231#\"";
    let prefix = format!("http://example.org/{}#", "a".repeat(long));
    cxf.replacen(context, &format!("{context},\n    \"p\": \"{prefix}\""), 1)
        .into_bytes()
}

#[test]
fn a_report_at_its_bound_is_printed_and_one_byte_over_is_refused() {
    let dir = scratch("check_report_bound");
    let run = |long: usize, message: usize| {
        let document = long_iri_document(long, message);
        assert!(document.len() < oce_api::MAX_CXF_BYTES);
        fs::write(dir.join("big.cxf.json"), document).expect("write");
        oce_in(&dir, &["check", "big.cxf.json"], b"")
    };
    let size = |long: usize, message: usize| {
        let run = run(long, message);
        assert_eq!(run.code, 0, "{}", run.transcript());
        run.stdout.len()
    };
    // The report grows by one byte a message byte, and by one byte a row for each IRI byte.
    let small = size(1_000, 1);
    assert_eq!(size(1_000, 2), small + 1);
    let per_byte = size(1_001, 1) - small;
    assert_eq!(
        per_byte, SHARED_DRIVER_OUTPUTS,
        "every output row spells the IRI once"
    );
    // The longest IRI whose report fits, and the message that fills it to the bound exactly.
    let long = 1_000 + (MAX_CHECK_REPORT_BYTES - small) / per_byte;
    let message = 1 + MAX_CHECK_REPORT_BYTES - (small + (long - 1_000) * per_byte);
    assert!(message <= per_byte);
    let at = run(long, message);
    assert_eq!(
        at.code,
        0,
        "the report at its bound is printed\n{}",
        at.transcript()
    );
    assert_eq!(at.stdout.len(), MAX_CHECK_REPORT_BYTES);
    let printed = report(&at);
    let outputs = printed["outputs"].as_array().expect("outputs");
    assert_eq!(outputs.len(), SHARED_DRIVER_OUTPUTS);
    assert!(
        outputs
            .iter()
            .all(|row| row["driver_path"] == outputs[0]["driver_path"])
    );
    // One byte more: nothing of the report, only the refusal.
    let over = run(long, message + 1);
    assert_eq!(over.code, 2);
    assert!(
        over.stdout.len() < 1_024,
        "{} bytes on stdout",
        over.stdout.len()
    );
    assert!(over.stderr.is_empty());
    let refused = report(&over);
    let errors = refused["errors"].as_array().expect("errors");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["code"], "report-too-large");
    let detail = errors[0]["detail"].as_str().expect("a detail");
    assert!(
        detail.contains(&MAX_CHECK_REPORT_BYTES.to_string()),
        "{detail}"
    );
    assert!(detail.contains("parameters"), "{detail}");
    assert_eq!(refused["form"], "cxf");
    // The amplification the bound stops: the document is under a tenth of its report.
    let document = fs::metadata(dir.join("big.cxf.json"))
        .expect("the document")
        .len();
    assert!(
        document * 10 < MAX_CHECK_REPORT_BYTES as u64,
        "{document} bytes"
    );
}
