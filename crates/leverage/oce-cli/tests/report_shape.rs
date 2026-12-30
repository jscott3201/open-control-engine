//! The report contract over every golden run: one JSON object with the fixed common keys, keys
//! sorted at every depth, LF line endings and one final line feed, `ok` true exactly when the
//! exit is 0, `errors` non-empty exactly when it is 2, and no absolute path anywhere. Every error
//! is `code`, `detail` and `span`, plus the optional keys a `verify` refusal carries, each only
//! with a value (owner rulings of 2026-11-11: the place is `at`, never `subject`, which in a
//! `verify` report is the subject file). A `verify` receipt on stdout is a document, not a
//! report, and is skipped like CXF.

mod support;

use serde_json::Value;
use support::crate_dir;

/// Parse a golden transcript into (exit, stdout, stderr).
fn transcript(text: &str) -> (i32, &str, &str) {
    let rest = text.strip_prefix("exit: ").expect("exit line");
    let (exit, rest) = rest.split_once("\n--- stdout\n").expect("stdout marker");
    let (stdout, stderr) = rest.split_once("--- stderr\n").expect("stderr marker");
    (exit.parse().expect("exit"), stdout, stderr)
}

fn keys_sorted(value: &Value) {
    // serde_json's map is ordered by key; `written_key_order` checks the bytes as written.
    if let Value::Object(map) = value {
        let keys: Vec<&String> = map.keys().collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted);
        map.values().for_each(keys_sorted);
    }
    if let Value::Array(items) = value {
        items.iter().for_each(keys_sorted);
    }
}

/// The top-level keys of an object in the order the text writes them.
fn written_key_order(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter_map(|line| line.strip_prefix("  \""))
        .filter_map(|line| line.split_once("\": ").or_else(|| line.split_once("\":")))
        .map(|(key, _)| key.to_owned())
        .collect()
}

#[test]
fn every_golden_report_keeps_the_contract() {
    let dir = crate_dir().join("tests/fixtures/runs");
    let mut reports = 0;
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .expect("runs")
        .map(|e| e.expect("e").path())
        .collect();
    entries.sort();
    assert!(entries.len() >= 50);
    for path in entries {
        let text = std::fs::read_to_string(&path).expect("golden");
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert!(!text.contains('\r'), "{name}: CR in a transcript");
        for needle in ["/Users/", "/home/", "C:\\", "/tmp/", "/private/"] {
            assert!(!text.contains(needle), "{name}: an absolute path");
        }
        let (exit, stdout, stderr) = transcript(&text);
        assert!(
            stdout.is_empty() || stdout.ends_with('\n'),
            "{name}: no final line feed"
        );
        assert!(stderr.is_empty() || stderr.ends_with('\n'), "{name}");
        let Ok(report) = serde_json::from_str::<Value>(stdout) else {
            continue; // a document (CXF is JSON too, but it has no `tool`), help or usage text
        };
        if report.get("tool") != Some(&Value::from("oce")) {
            continue;
        }
        reports += 1;
        for key in [
            "command", "errors", "findings", "input", "ok", "schema", "tool",
        ] {
            assert!(report.get(key).is_some(), "{name}: missing {key}");
        }
        assert_eq!(report["schema"], oce_cli::REPORT_SCHEMA, "{name}");
        keys_sorted(&report);
        let order = written_key_order(stdout);
        let mut sorted = order.clone();
        sorted.sort();
        assert_eq!(order, sorted, "{name}: keys not written sorted");
        if matches!(report["command"].as_str(), Some("points" | "doc")) {
            // These transcripts have no invisible scalars; comparison also catches
            // nested key order, accidental duplicate fields and indentation drift.
            assert_eq!(
                stdout,
                format!("{}\n", serde_json::to_string_pretty(&report).unwrap()),
                "{name}"
            );
            let mut fields = vec![
                "command", "errors", "findings", "form", "input", "ok", "schema", "tool",
            ];
            if report.get("stages").is_some() {
                fields.push("stages");
            }
            if exit == 0 {
                fields.extend([
                    "content_id",
                    "controlled_device",
                    "counts",
                    "discovery",
                    "enabled_empty",
                    "list_request",
                    "load_warnings",
                    "load_warnings_total",
                    "root",
                ]);
                if report["command"] == "points" && report.get("points").is_some() {
                    fields.push("points");
                } else {
                    fields.extend(["connectors", "declarations", "keys"]);
                }
            }
            fields.sort_unstable();
            assert_eq!(order, fields, "{name}");
        }
        assert_eq!(report["ok"] == true, exit == 0, "{name}: ok vs exit");
        let errors = report["errors"].as_array().expect("errors").len();
        assert_eq!(errors > 0, exit == 2, "{name}: errors vs exit");
        for error in report["errors"].as_array().expect("errors") {
            error_shape(&name, error);
        }
        if exit == 1 {
            assert!(
                report["findings"]
                    .as_array()
                    .expect("findings")
                    .iter()
                    .any(|f| f["severity"] == "error")
                    || report.get("canonical") == Some(&Value::Bool(false))
                    || (report["command"] == "verify" && report.get("passed").is_some())
                    || (report["command"] == "replay" && report["trace"].is_object())
                    || (report["command"] == "diff" && report["diff"]["summary"]["equal"] == false),
                "{name}: exit 1 without an error finding, a non-canonical file, a verdict or a difference"
            );
        }
    }
    assert!(reports >= 35, "only {reports} reports");
}

/// The keys an error may carry beside `code`, `detail` and `span`.
const OPTIONAL_ERROR_KEYS: [&str; 5] = ["at", "candidates", "cause", "diagnostic_codes", "path"];

/// One error object: the three fixed keys, and optional keys only from the pinned set, each with
/// a value of its type (a list is never empty, a string never empty).
fn error_shape(name: &str, error: &Value) {
    let map = error.as_object().expect("an error is an object");
    for key in ["code", "detail", "span"] {
        assert!(map.contains_key(key), "{name}: an error without {key}");
    }
    for (key, value) in map {
        match key.as_str() {
            "code" | "detail" => assert!(value.is_string(), "{name}: {key}"),
            "span" => assert!(value.is_null() || value.is_object(), "{name}: span"),
            "at" | "path" | "cause" => assert!(
                value.as_str().is_some_and(|text| !text.is_empty()),
                "{name}: {key} is a non-empty string"
            ),
            "candidates" | "diagnostic_codes" => assert!(
                value
                    .as_array()
                    .is_some_and(|items| !items.is_empty() && items.iter().all(Value::is_string)),
                "{name}: {key} is a non-empty list of strings"
            ),
            other => panic!("{name}: an error key outside the pinned set: {other}"),
        }
    }
}

#[test]
fn each_optional_error_key_is_written_when_its_refusal_has_a_value() {
    let error = |run: &str| -> Value {
        let path = crate_dir().join(format!("tests/fixtures/runs/{run}.txt"));
        let text = std::fs::read_to_string(&path).expect("golden");
        let (_, stdout, _) = transcript(&text);
        let report: Value = serde_json::from_str(stdout).expect("a report");
        report["errors"][0].clone()
    };
    let keys = |value: &Value| -> Vec<String> {
        let mut keys: Vec<String> = value
            .as_object()
            .expect("object")
            .keys()
            .filter(|key| OPTIONAL_ERROR_KEYS.contains(&key.as_str()))
            .cloned()
            .collect();
        keys.sort();
        keys
    };
    // `at` alone: an unresolved input name names its place and nothing else.
    let unknown = error("verify_unknown_input");
    assert_eq!(keys(&unknown), ["at"]);
    assert_eq!(unknown["at"], "scenarios[0].inputs.v");
    // `candidates`, in their order.
    let ambiguous = error("verify_ambiguous_input");
    assert_eq!(keys(&ambiguous), ["at", "candidates"]);
    assert_eq!(
        ambiguous["candidates"],
        serde_json::json!([
            "urn:verify:signals#top.ahu.T",
            "urn:verify:signals#top.zone.T"
        ])
    );
    // `path` and `cause`.
    let refused = error("verify_param_refused");
    assert_eq!(keys(&refused), ["at", "cause", "path"]);
    assert_eq!(refused["cause"], "param-range");
    assert_eq!(refused["path"], "urn:verify:hysteresis#top.hys.uHigh");
    // `diagnostic_codes`.
    let not_loading = error("verify_subject_not_loading");
    assert_eq!(keys(&not_loading), ["at", "diagnostic_codes"]);
    assert_eq!(
        not_loading["diagnostic_codes"],
        serde_json::json!(["class-not-found"])
    );
    // A vector file's refusal found in the text carries its place and its span.
    let malformed = error("verify_malformed_vectors");
    assert_eq!(keys(&malformed), ["at"]);
    assert!(malformed["span"].is_object(), "{malformed}");
    // Every other command's errors carry none of them.
    assert!(keys(&error("validate_missing_file")).is_empty());
}

/// The keys of a `check` report's rows (check note `docs/design/check.md`, "The report").
const CHECK_INPUT_KEYS: [&str; 8] = [
    "display_unit",
    "enumeration",
    "max",
    "min",
    "path",
    "quantity",
    "type",
    "unit",
];
const CHECK_OUTPUT_KEYS: [&str; 7] = [
    "display_unit",
    "driver_path",
    "enumeration",
    "path",
    "quantity",
    "type",
    "unit",
];
const CHECK_PARAMETER_KEYS: [&str; 6] = ["enumeration", "max", "min", "path", "type", "value"];

/// One `check` row: exactly `keys`, a known type, an enumeration only for an `Enum`, every
/// label a string or `null`, every value `{kind, value}` with a value that is never `null`.
fn check_row(name: &str, row: &Value, keys: &[&str]) {
    let map = row.as_object().expect("a row is an object");
    let mut found: Vec<&str> = map.keys().map(String::as_str).collect();
    found.sort_unstable();
    assert_eq!(found, keys, "{name}");
    let kind = row["type"].as_str().expect("a type");
    assert!(
        ["Real", "Integer", "Boolean", "String", "Enum"].contains(&kind),
        "{name}: {kind}"
    );
    assert_eq!(row["enumeration"].is_string(), kind == "Enum", "{name}");
    for key in ["path", "driver_path"]
        .iter()
        .filter(|key| map.contains_key(**key))
    {
        assert!(
            row[key].as_str().is_some_and(|path| !path.is_empty()),
            "{name}"
        );
    }
    for label in ["unit", "quantity", "display_unit"] {
        assert!(!map.contains_key(label) || row[label].is_null() || row[label].is_string());
    }
    for key in ["value", "min", "max"]
        .iter()
        .filter(|key| map.contains_key(**key))
    {
        let value = &row[key];
        if value.is_null() {
            assert_ne!(*key, "value", "{name}: a parameter always has a value");
            continue;
        }
        let spelled = value.as_object().expect("a value is an object");
        assert_eq!(spelled.len(), 2, "{name}");
        assert!(
            ["real", "integer", "boolean", "string", "member"]
                .contains(&spelled["kind"].as_str().expect("a kind")),
            "{name}"
        );
        assert!(!spelled["value"].is_null(), "{name}: a null value");
    }
}

#[test]
fn every_check_report_keeps_the_notes_tables() {
    let dir = crate_dir().join("tests/fixtures/runs");
    let mut checked = [0_usize; 3];
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .expect("runs")
        .map(|e| e.expect("e").path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("check_"))
        })
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).expect("golden");
        let (exit, stdout, _) = transcript(&text);
        let Ok(report) = serde_json::from_str::<Value>(stdout) else {
            continue; // a usage error
        };
        assert_eq!(report["command"], "check", "{name}");
        let form = &report["form"];
        assert!(form.is_null() || ["cxf", "text", "wire"].contains(&form.as_str().unwrap()));
        for key in support::CHECK_LOAD_KEYS {
            assert_eq!(report.get(key).is_some(), exit == 0, "{name}: {key}");
        }
        // `stages` once a stage of a text or wire file ran, never for a CXF document.
        if form == "cxf" {
            assert!(report.get("stages").is_none(), "{name}");
        }
        if exit == 1 {
            assert!(report.get("stages").is_some(), "{name}");
        }
        if exit == 0 {
            for (table, keys) in [
                ("inputs", &CHECK_INPUT_KEYS[..]),
                ("outputs", &CHECK_OUTPUT_KEYS[..]),
                ("parameters", &CHECK_PARAMETER_KEYS[..]),
            ] {
                let rows = report[table].as_array().expect("a table");
                for row in rows {
                    check_row(&name, row, keys);
                }
                // Every table is in path byte order: the topology's for inputs, sorted for the
                // other two.
                let paths: Vec<&[u8]> = rows
                    .iter()
                    .map(|row| row["path"].as_str().unwrap().as_bytes())
                    .collect();
                assert!(
                    paths.windows(2).all(|pair| pair[0] <= pair[1]),
                    "{name}: {table}"
                );
            }
            let warnings = report["load_warnings"].as_array().expect("warnings");
            assert!(warnings.len() <= 64 && warnings.iter().all(Value::is_string));
            let total = report["load_warnings_total"].as_u64().expect("a count");
            assert!(total >= warnings.len() as u64, "{name}");
            assert!(report["block_count"].is_u64(), "{name}");
            let id = report["content_id"].as_str().expect("an id");
            assert!(id.starts_with("oce:canon1:") && id.len() == 75, "{name}");
        }
        checked[usize::try_from(exit).expect("an exit")] += 1;
    }
    // At least one report of each answer.
    assert!(checked.iter().all(|count| *count > 0), "{checked:?}");
}

#[test]
fn catalog_json_lists_every_class_in_catalog_order() {
    let run = support::oce(&["catalog", "--json"], b"");
    assert_eq!(run.code, 0);
    let report = run.report();
    let classes = report["classes"].as_array().expect("classes");
    let expected: Vec<&str> = oce_api::class_metadata()
        .iter()
        .map(|m| m.class_path)
        .collect();
    let actual: Vec<&str> = classes
        .iter()
        .map(|c| c["class_path"].as_str().unwrap())
        .collect();
    assert_eq!(actual, expected);
    for class in classes {
        let ports = oce_api::class_ports(class["class_path"].as_str().unwrap(), &[]);
        // A class that does not resolve without values can still have ports to show;
        // `catalog_missing_values.rs` holds which ones do.
        assert_eq!(class["inputs"].is_null(), class["outputs"].is_null());
        assert!(ports.is_err() || !class["inputs"].is_null());
        let reserved = oce_api::catalog()
            .iter()
            .any(|e| e.class_path == class["class_path"] && e.reserved);
        assert_eq!(class["reserved"], reserved);
    }
}

#[test]
fn vocab_tags_are_exactly_the_tags_the_text_form_reads() {
    let run = support::oce(&["vocab", "--json"], b"");
    let report = run.report();
    for tag in report["tags"].as_array().expect("tags") {
        let tag = tag.as_str().unwrap();
        let operand = match tag {
            "@io" => r#"("{\"hardwired\":false}")"#,
            "@record" => r#"("V","1","a/b","x")"#,
            "@origin" => r#"("in","urn:s.u")"#,
            _ => " x",
        };
        let text = format!(
            "sequence s\nderived_from none\norigin_root \"urn:s\"\nin u : Real {tag}{operand}\n"
        );
        assert!(oce_author::parse_text(&text).is_ok(), "{tag} is not read");
    }
    let unknown = oce_author::parse_text("sequence s\nderived_from none\nin u : Real @bogus x\n");
    assert_eq!(unknown.unwrap_err().code, "unknown-tag");
    let codes = |key: &str| -> Vec<String> {
        report[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["code"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(codes("parse_codes"), oce_author::PARSE_CODES);
    assert_eq!(codes("wire_codes"), oce_author::WIRE_CODES);
    let findings = codes("finding_codes");
    assert_eq!(
        &findings[..oce_author::STAGE_ONE_CODES.len()],
        oce_author::STAGE_ONE_CODES
    );
    assert_eq!(
        report["keywords"],
        serde_json::json!(oce_author::TEXT_FORM_KEYWORDS)
    );
    assert_eq!(
        report["base_units"],
        serde_json::json!(oce_author::BASE_UNIT_SYMBOLS)
    );
}

#[test]
fn vocab_enumerations_are_the_facade_table_in_order() {
    let report = support::oce(&["vocab", "--json"], b"").report();
    let rows = report["enumerations"].as_array().expect("enumerations");
    let table = oce_api::enumerations();
    assert_eq!(rows.len(), table.len());
    for (row, class) in rows.iter().zip(table) {
        assert_eq!(row["class_path"], class.class_path);
        let kind = match class.kind {
            oce_api::EnumerationKind::Enumeration => "enumeration",
            oce_api::EnumerationKind::ConstantPackage => "constant-package",
        };
        assert_eq!(row["kind"], kind);
        let members = row["members"].as_array().expect("members");
        let names: Vec<&str> = members
            .iter()
            .map(|m| m["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, class.members);
        for member in members {
            let expected = match class.member_value(member["name"].as_str().unwrap()) {
                Some(oce_api::MemberValue::Ordinal(v)) => serde_json::json!(v),
                Some(oce_api::MemberValue::Integer(v)) => serde_json::json!(v),
                None => serde_json::Value::Null,
            };
            assert_eq!(member["value"], expected);
        }
    }
}

#[test]
fn catalog_names_the_enumeration_of_every_enumeration_parameter() {
    let report = support::oce(&["catalog", "--json"], b"").report();
    let mut named = 0;
    for (class, meta) in report["classes"]
        .as_array()
        .unwrap()
        .iter()
        .zip(oce_api::class_metadata())
    {
        for (parameter, expected) in class["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .zip(&meta.parameters)
        {
            match expected.value_type {
                oce_api::ValueType::Enum(id) => {
                    assert_eq!(parameter["type"], "Enum");
                    assert_eq!(
                        parameter["enumeration"],
                        oce_api::enumeration_class_path(id).unwrap()
                    );
                    named += 1;
                }
                _ => assert!(parameter["enumeration"].is_null()),
            }
        }
    }
    assert!(named > 0);
}
