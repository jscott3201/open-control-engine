//! `oce check` through the built binary, one golden transcript per outcome class (check note
//! `docs/design/check.md`; GitHub issue #574): the load report for each input form (exit 0), an
//! authored file's error findings (exit 1) and every refusal (exit 2), plus the report of each of
//! the six sequences `oce-author` keeps as text beside the emitter's golden CXF. `--help` is
//! pinned here beside them. Every input is named relative to the crate directory and read in
//! place: `oce-author`'s fixtures, the in-repo library rule, and `oce-cxf`'s and `oce-api`'s CXF
//! fixtures. Regenerate with `OCE_BLESS_CLI=1`. `check_files.rs` holds each key to the facade.

mod support;

use support::{author_fixture, case, input};

const AHU_RULE: &str = "../../oce-api/tests/fixtures/library_rules/AHU-0016/graph.cxf.jsonld";

/// `oce-cxf`'s CXF fixture `name`, read in place.
fn cxf_fixture(name: &str) -> String {
    format!("../../oce-cxf/tests/fixtures/{name}")
}

fn econ_text() -> String {
    author_fixture("text/econ_enable.oce")
}

fn bytes_of(relative: &str) -> Vec<u8> {
    std::fs::read(support::crate_dir().join(relative)).expect("fixture")
}

// --- the report: exit 0 ---

#[test]
fn a_text_file_reports_its_emitted_documents_load() {
    case("check_text", 0, &["check", &econ_text()], b"");
}

#[test]
fn a_wire_file_reports_its_emitted_documents_load() {
    let wire = author_fixture("wire/econ_enable.json");
    case("check_wire", 0, &["check", &wire], b"");
}

#[test]
fn a_cxf_document_reports_its_load() {
    case("check_cxf", 0, &["check", AHU_RULE], b"");
}

#[test]
fn an_elided_root_output_carries_its_declared_labels_and_a_pass_through_its_own() {
    // Two outputs, one driven by a block (elided, `path` and `driver_path` differ) and one a
    // pass-through (`path` equals `driver_path`), each with its declared unit.
    let fixture = cxf_fixture("declared_output_attrs.jsonld");
    case("check_declared_outputs", 0, &["check", &fixture], b"");
}

#[test]
fn a_pass_through_counts_only_authored_blocks() {
    // One authored block beside a boundary pass-through, which lowers to a reserved block that
    // `block_count` leaves out (check note, ruling 7).
    let fixture = "../../oce-api/tests/fixtures/content_id/pass_through.jsonld";
    case("check_pass_through", 0, &["check", fixture], b"");
}

#[test]
fn a_cxf_document_that_loads_with_a_warning_lists_it() {
    let fixture = cxf_fixture("composite_contract/warned/unused_boundary_input.jsonld");
    case("check_cxf_warning", 0, &["check", &fixture], b"");
}

/// The CXF form of `tests/fixtures/inputs/stage_zero_hold.oce`, written here rather than
/// tracked: `cooSta` (`n = 4`) and `heaSta` (`n = 1`) at a zero hold and `fanSta` at 60 s, each
/// on the root input `u` and driving a root output of its own.
fn stage_zero_hold_cxf() -> Vec<u8> {
    use serde_json::{Value, json};
    const ROOT: &str = "urn:oce:check:stage_zero_hold";
    let id = |local: &str| format!("{ROOT}.{local}");
    let port = |local: &str, kind: &str, to: &[String]| {
        let mut node = json!({
            "@id": id(local),
            "@type": format!("S231:{kind}"),
            "S231:isOfDataType": { "@id": if kind.starts_with("Real") { "S231:Real" } else { "S231:Integer" } }
        });
        if !to.is_empty() {
            node["S231:isConnectedTo"] = to.iter().map(|to| json!({ "@id": to })).collect();
        }
        node
    };
    let stages = [
        ("cooSta", 4, json!(0.0), "yCoo"),
        ("heaSta", 1, json!(0.0), "yHea"),
        ("fanSta", 2, json!(60.0), "yFan"),
    ];
    let inputs: Vec<String> = stages
        .iter()
        .map(|(name, ..)| id(&format!("{name}.u")))
        .collect();
    let mut graph: Vec<Value> = vec![
        json!({
            "@id": ROOT,
            "@type": "S231:Block",
            "S231:containsBlock": stages.iter().map(|(name, ..)| json!({ "@id": id(name) })).collect::<Value>(),
            "S231:hasInput": { "@id": id("u") },
            "S231:hasOutput": stages.iter().map(|(.., out)| json!({ "@id": id(out) })).collect::<Value>()
        }),
        port("u", "RealInput", &inputs),
    ];
    for (name, n, hold, out) in stages {
        graph.push(json!({
            "@id": id(name),
            "@type": "http://example.org#Buildings.Controls.OBC.CDL.Integers.Stage",
            "S231:hasParameter": [
                { "@id": id(&format!("{name}.n")) },
                { "@id": id(&format!("{name}.holdDuration")) }
            ],
            "S231:hasInput": { "@id": id(&format!("{name}.u")) },
            "S231:hasOutput": { "@id": id(&format!("{name}.y")) }
        }));
        graph.push(json!({ "@id": id(&format!("{name}.n")), "S231:value": n }));
        graph.push(json!({ "@id": id(&format!("{name}.holdDuration")), "S231:value": hold }));
        graph.push(port(&format!("{name}.u"), "RealInput", &[]));
        graph.push(port(&format!("{name}.y"), "IntegerOutput", &[id(out)]));
        graph.push(port(out, "IntegerOutput", &[]));
    }
    let doc = json!({ "@context": { "S231": "http://data.ashrae.org/S231#" }, "@graph": graph });
    serde_json::to_vec_pretty(&doc).expect("serialize")
}

#[test]
fn a_cxf_document_with_zero_hold_stages_loads_and_lists_one_warning_for_each() {
    // CDL admits the value, so the load succeeds (exit 0) and reports the warning (issue #879).
    case(
        "check_cxf_stage_zero_hold",
        0,
        &["check", "-", "--from", "cxf"],
        &stage_zero_hold_cxf(),
    );
}

#[test]
fn a_text_file_with_zero_hold_stages_loads_with_one_warning_finding_for_each() {
    // Authoring decision 14 as amended (issue #879): the `stage-zero-hold` warning is advice, so
    // the two zero holds are two warning findings at their assignments (`fanSta` has none), the
    // emitted document loads, and its load report lists both warnings.
    case(
        "check_text_stage_zero_hold",
        0,
        &["check", &input("stage_zero_hold.oce")],
        b"",
    );
}

#[test]
fn an_undriven_declared_output_is_absent_and_warned() {
    let fixture = cxf_fixture("composite_contract/warned/undriven_boundary_output.jsonld");
    case("check_undriven_output", 0, &["check", &fixture], b"");
}

#[test]
fn a_cxf_document_on_stdin_reports_its_load() {
    let cxf = author_fixture("emit/econ_enable.cxf.json");
    case(
        "check_stdin_cxf",
        0,
        &["check", "-", "--from", "cxf"],
        &bytes_of(&cxf),
    );
}

#[test]
fn a_text_file_on_stdin_reports_its_load() {
    case(
        "check_stdin_text",
        0,
        &["check", "-", "--from", "text"],
        &bytes_of(&econ_text()),
    );
}

#[test]
fn a_namespace_moves_the_paths_and_never_the_id() {
    case(
        "check_text_namespace",
        0,
        &["check", &econ_text(), "--namespace", "urn:plant:ahu1#"],
        b"",
    );
}

#[test]
fn render_always_writes_the_verdict_on_stderr() {
    case(
        "check_render_always",
        0,
        &["check", AHU_RULE, "--render", "always"],
        b"",
    );
}

#[test]
fn the_six_emitted_sequences_report_their_loads() {
    // `every_element` among them sets two enumeration parameters (`member` values) and
    // `yMin = -0.0`, spelled `0x8000000000000000`.
    for name in [
        "cooling_only_system_requests",
        "econ_enable",
        "every_element",
        "generic_time_suppression",
        "multizone_vav_relief_fan_group",
        "reheat_overrides",
    ] {
        let text = author_fixture(&format!("text/{name}.oce"));
        case(&format!("check_emitted_{name}"), 0, &["check", &text], b"");
    }
}

// --- an authored file's error findings: exit 1, validate's report ---

#[test]
fn a_text_file_with_stage_one_findings_answers_no() {
    case(
        "check_text_stage_one_findings",
        1,
        &["check", &input("stage_one.oce")],
        b"",
    );
}

#[test]
fn a_text_file_the_engine_stage_refuses_answers_no() {
    case(
        "check_text_engine_finding",
        1,
        &["check", &input("unused_input.oce")],
        b"",
    );
}

#[test]
fn a_zero_hold_beside_an_error_finding_answers_no_and_lists_both() {
    // The unused input is an error finding; the zero hold's warning finding is listed beside it.
    case(
        "check_text_stage_zero_hold_with_error",
        1,
        &["check", &input("stage_zero_hold_unused_input.oce")],
        b"",
    );
}

#[test]
fn a_wire_file_with_stage_one_findings_answers_no() {
    let defects = author_fixture("wire/defects.json");
    case("check_wire_findings", 1, &["check", &defects], b"");
}

#[test]
fn findings_are_rendered_on_stderr_when_asked() {
    case(
        "check_render_findings",
        1,
        &["check", &input("stage_one.oce"), "--render", "always"],
        b"",
    );
}

// --- refusals: exit 2 ---

#[test]
fn a_cxf_document_the_engine_refuses_is_an_error_with_the_engines_codes() {
    case(
        "check_cxf_not_loading",
        2,
        &["check", &input("verify/unknown_class.cxf.json")],
        b"",
    );
}

#[test]
fn a_cxf_document_that_is_not_json_is_an_error() {
    case(
        "check_cxf_not_json",
        2,
        &["check", &input("malformed.oce"), "--from", "cxf"],
        b"",
    );
}

#[test]
fn malformed_text_is_an_error_at_its_span() {
    case(
        "check_malformed_text",
        2,
        &["check", &input("malformed.oce")],
        b"",
    );
}

#[test]
fn malformed_wire_is_an_error_at_its_span() {
    case(
        "check_malformed_wire",
        2,
        &["check", &input("malformed.json")],
        b"",
    );
}

#[test]
fn a_namespace_without_a_scheme_is_an_error() {
    case(
        "check_scheme_less_namespace",
        2,
        &["check", &econ_text(), "--namespace", "#"],
        b"",
    );
}

#[test]
fn a_namespace_beside_a_cxf_document_is_an_error() {
    case(
        "check_namespace_on_cxf",
        2,
        &["check", AHU_RULE, "--namespace", "urn:plant:"],
        b"",
    );
}

#[test]
fn stdin_without_from_is_an_error() {
    case("check_stdin_without_from", 2, &["check", "-"], b"{}");
}

#[test]
fn a_name_that_gives_no_form_is_an_error() {
    case(
        "check_unknown_form",
        2,
        &["check", &input("plain.txt")],
        b"",
    );
}

#[test]
fn a_missing_file_is_an_error() {
    case("check_missing_file", 2, &["check", "missing.cxf.json"], b"");
}

#[test]
fn a_directory_is_an_error() {
    case(
        "check_directory",
        2,
        &["check", "tests/fixtures", "--from", "cxf"],
        b"",
    );
}

#[test]
fn a_refusal_is_rendered_on_stderr_when_asked() {
    case(
        "check_render_refusal",
        2,
        &[
            "check",
            &input("verify/unknown_class.cxf.json"),
            "--render",
            "always",
        ],
        b"",
    );
}

#[test]
fn an_unknown_form_value_is_a_usage_error() {
    case(
        "check_usage_bad_from",
        2,
        &["check", AHU_RULE, "--from", "jsonld"],
        b"",
    );
}

#[test]
fn help_is_pinned() {
    case("help_check", 0, &["check", "--help"], b"");
}
