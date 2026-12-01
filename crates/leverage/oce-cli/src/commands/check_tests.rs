//! The byte bound's accounting against the bytes printed, and the value spelling.

use std::path::Path;

use oce_api::{EnumClassId, Value as EngineValue};

use super::*;

/// The repository root, from the crate directory.
fn repo() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

/// Every document of the content-id pin file (`crates/oce-api/tests/fixtures/content_id/pin.tsv`,
/// read in place): the G36 catalog fixtures and the resolver-contract document.
fn pinned_documents() -> Vec<(String, Vec<u8>)> {
    let pin =
        std::fs::read_to_string(repo().join("crates/oce-api/tests/fixtures/content_id/pin.tsv"))
            .expect("the pin file");
    pin.lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let (_, path) = line.split_once('\t').expect("<id> TAB <path>");
            let bytes = std::fs::read(repo().join(path)).expect("a pinned document");
            (path.to_owned(), bytes)
        })
        .collect()
}

/// Documents that load with warnings: the five warned fixtures of `oce-cxf` (read in place) and
/// a sequence of 70 unused boundary inputs, one warning each, so more than the 64 listed.
fn warned_documents() -> Vec<(String, Vec<u8>)> {
    let mut documents: Vec<(String, Vec<u8>)> = [
        "composite_contract/warned/analog_coerced_member.jsonld",
        "composite_contract/warned/conflicting_interface_name.jsonld",
        "composite_contract/warned/undriven_boundary_output.jsonld",
        "composite_contract/warned/unused_boundary_input.jsonld",
        "invalid/display_unit_divergence.jsonld",
    ]
    .iter()
    .map(|name| {
        let path = format!("crates/oce-cxf/tests/fixtures/{name}");
        let bytes = std::fs::read(repo().join(&path)).expect("a warned fixture");
        (path, bytes)
    })
    .collect();
    let mut text = String::from("sequence many\nderived_from none\nin u : Real\nout y : Real\n");
    for i in 0..70 {
        text.push_str(&format!("in s{i} : Real\n"));
    }
    text.push_str("block g = CDL.Reals.Abs\nu -> g.u\ng.y -> y\n");
    let sequence = oce_author::parse_text(&text).expect("the text parses");
    let cxf = oce_author::emit(&sequence, &oce_author::EmitOptions::new()).expect("emits");
    documents.push(("seventy unused inputs".to_owned(), cxf));
    documents
}

/// The report `check` builds for `cxf` under `bound`, with what `collect` answered.
fn collected(cxf: &[u8], bound: usize) -> (Report, Result<Collected, &'static str>) {
    let (engine, load) = id::load(cxf).unwrap_or_else(|_| panic!("the document loads"));
    let content_id = id::content_id(&engine).unwrap_or_else(|_| panic!("a loaded model has an id"));
    let mut report = Report::new("check", Some("doc.cxf.json".to_owned()));
    report.set("form", Value::from("cxf"));
    let loaded = Loaded {
        engine: &engine,
        load: &load,
        content_id,
    };
    let result = collect(&mut report, loaded, bound);
    (report, result)
}

/// The top-level keys of a report as printed.
fn keys_of(report: &Report, ok: bool) -> Vec<String> {
    let json: Value = serde_json::from_str(&report.to_json(ok)).expect("the report is JSON");
    json.as_object()
        .expect("an object")
        .keys()
        .cloned()
        .collect()
}

#[test]
fn the_bytes_counted_are_the_bytes_printed_for_every_pinned_and_warned_document() {
    let mut documents = pinned_documents();
    assert!(documents.len() >= 47, "{} documents", documents.len());
    documents.extend(warned_documents());
    let mut rows = [0_usize; 4];
    for (path, cxf) in &documents {
        let (report, result) = collected(cxf, usize::MAX);
        let counted = result
            .unwrap_or_else(|table| panic!("{path}: refused at {table}"))
            .bytes;
        let printed = report.to_json(true);
        assert_eq!(counted, printed.len(), "{path}");
        let json: Value = serde_json::from_str(&printed).expect("the report is JSON");
        for (count, table) in
            rows.iter_mut()
                .zip(["inputs", "outputs", "parameters", "load_warnings"])
        {
            *count += json[table].as_array().map_or(0, Vec::len);
        }
    }
    // Every table is exercised, first rows and later rows alike: the load warnings by the warned
    // documents (64 listed of the seventy, and one each of the others).
    assert!(rows.iter().all(|count| *count > 1), "{rows:?}");
    assert!(rows[3] >= 64 + 5, "{rows:?}");
}

#[test]
fn the_load_keys_are_exactly_what_collect_adds_and_a_refused_report_has_none() {
    // Derived from the builder, so a key `fill` sets and `LOAD_KEYS` forgets cannot survive a
    // refusal unseen.
    for (path, cxf) in pinned_documents().iter().take(3).chain(&warned_documents()) {
        let mut before = Report::new("check", Some("doc.cxf.json".to_owned()));
        before.set("form", Value::from("cxf"));
        let base = keys_of(&before, true);
        let (after, result) = collected(cxf, usize::MAX);
        assert!(result.is_ok(), "{path}");
        let added: Vec<String> = keys_of(&after, true)
            .into_iter()
            .filter(|key| !base.contains(key))
            .collect();
        assert_eq!(added, LOAD_KEYS, "{path}");
        let (refused, result) = collected(cxf, 100);
        assert!(result.is_err(), "{path}");
        assert_eq!(keys_of(&refused, false), base, "{path}");
    }
}

#[test]
fn a_report_at_its_bound_is_kept_and_one_byte_over_drops_every_load_key() {
    for (path, cxf) in pinned_documents().iter().take(8) {
        let (_, exact) = collected(cxf, usize::MAX);
        let bytes = exact.expect("unbounded").bytes;
        let (at, kept) = collected(cxf, bytes);
        assert_eq!(kept.map(|c| c.bytes), Ok(bytes), "{path}");
        assert_eq!(at.to_json(true).len(), bytes, "{path}");
        let (over, refused) = collected(cxf, bytes - 1);
        assert!(refused.is_err(), "{path}");
        let json: Value = serde_json::from_str(&over.to_json(false)).expect("JSON");
        for key in LOAD_KEYS {
            assert!(json.get(key).is_none(), "{path}: {key} left behind");
        }
        assert_eq!(json["form"], "cxf");
    }
}

#[test]
fn the_table_whose_row_passes_the_bound_is_named() {
    let (path, cxf) = pinned_documents()
        .into_iter()
        .find(|(path, _)| path.ends_with("cooling_only_controller.jsonld"))
        .expect("the largest G36 document");
    let (report, result) = collected(&cxf, usize::MAX);
    let bytes = result.expect("unbounded").bytes;
    let json: Value = serde_json::from_str(&report.to_json(true)).expect("JSON");
    let count = |table: &str| json[table].as_array().map_or(0, Vec::len);
    assert!(
        count("inputs") > 0 && count("outputs") > 0 && count("parameters") > 0,
        "{path}"
    );
    // A bound under the report with every table empty, then one byte short of the whole: the
    // last table collected that has a row is the one named.
    let (_, base) = collected(&cxf, 100);
    assert_eq!(base.err(), Some("the report's own keys"));
    let last = ["inputs", "outputs", "parameters", "load_warnings"]
        .into_iter()
        .rfind(|table| count(table) > 0);
    let (_, short) = collected(&cxf, bytes - 1);
    assert_eq!(short.err(), last);
}

#[test]
fn a_value_is_kind_and_value_and_never_null() {
    let spelled = |value: EngineValue| value_json(&value);
    assert_eq!(
        spelled(EngineValue::Real(1.5)),
        json!({ "kind": "real", "value": 1.5 })
    );
    assert_eq!(
        spelled(EngineValue::Real(0.0)),
        json!({ "kind": "real", "value": 0.0 })
    );
    for (real, bits) in [
        (-0.0, "0x8000000000000000"),
        (f64::INFINITY, "0x7ff0000000000000"),
        (f64::NEG_INFINITY, "0xfff0000000000000"),
        (f64::NAN, "0x7ff8000000000000"),
        (f64::from_bits(0x7ff8_0000_0000_0001), "0x7ff8000000000001"),
    ] {
        assert_eq!(
            spelled(EngineValue::Real(real)),
            json!({ "kind": "real", "value": bits }),
            "{bits}"
        );
    }
    assert_eq!(
        spelled(EngineValue::Real(f64::MIN_POSITIVE)),
        json!({ "kind": "real", "value": f64::MIN_POSITIVE })
    );
    assert_eq!(
        spelled(EngineValue::Integer(i64::MIN)),
        json!({ "kind": "integer", "value": i64::MIN })
    );
    assert_eq!(
        spelled(EngineValue::Boolean(false)),
        json!({ "kind": "boolean", "value": false })
    );
    assert_eq!(
        spelled(EngineValue::String("a \"b\"\n".into())),
        json!({ "kind": "string", "value": "a \"b\"\n" })
    );
    let row = oce_api::enumeration("CDL.Types.SimpleController").expect("an enumeration");
    let class: EnumClassId = row.id.expect("an enumeration has an id");
    for (index, member) in row.members.iter().enumerate() {
        let ordinal = u32::try_from(index + 1).expect("small");
        assert_eq!(
            spelled(EngineValue::Enum { class, ordinal }),
            json!({ "kind": "member", "value": member })
        );
    }
    // An ordinal the table does not name (never expected of a loaded model) is its digits.
    for ordinal in [
        0,
        u32::try_from(row.members.len() + 1).expect("small"),
        u32::MAX,
    ] {
        assert_eq!(
            spelled(EngineValue::Enum { class, ordinal }),
            json!({ "kind": "member", "value": ordinal.to_string() })
        );
    }
}

#[test]
fn an_element_costs_its_nested_spelling() {
    // A string has one line; an object's later lines are each indented four more spaces.
    assert_eq!(element_bytes(&json!("unused-boundary-input")), 23);
    let row = json!({ "kind": "real", "value": 1.0 });
    let standalone = serde_json::to_string_pretty(&row).expect("JSON");
    assert_eq!(standalone.matches('\n').count(), 3);
    assert_eq!(element_bytes(&row), standalone.len() + 12);
    // The array around one element and around two, inside a report-shaped object.
    for items in [vec![row.clone()], vec![row.clone(), row]] {
        let empty = serde_json::to_string_pretty(&json!({ "a": [] }))
            .expect("JSON")
            .len();
        let full = serde_json::to_string_pretty(&json!({ "a": items.clone() }))
            .expect("JSON")
            .len();
        let charged: usize = items
            .iter()
            .enumerate()
            .map(|(i, item)| element_bytes(item) + separator_bytes(i == 0))
            .sum();
        assert_eq!(full, empty + charged);
    }
}

#[test]
fn rows_of_one_path_keep_their_entry_order_and_the_rest_sort_by_bytes() {
    // No loadable document lists two parameter rows of one path (the engine refuses one as
    // `array-flatten-collision`; `check_files.rs`), so the stable sort is pinned here.
    let row = |path: &str, entry: u32| json!({ "path": path, "entry": entry });
    let mut rows = [
        row("urn:a.b", 0),
        row("urn:a.B", 1),
        row("urn:a.b", 2),
        row("urn:a.a\u{e9}", 3),
        row("urn:a.ab", 4),
        row("urn:a.b", 5),
    ];
    rows.sort_by(by_path);
    let order: Vec<u64> = rows
        .iter()
        .map(|row| row["entry"].as_u64().expect("an entry"))
        .collect();
    // `B` (0x42) first, `ab` before `a\u{e9}` (0xC3 0xA9), then the three `b` rows in entry
    // order.
    assert_eq!(order, [1, 4, 3, 0, 2, 5]);
}
