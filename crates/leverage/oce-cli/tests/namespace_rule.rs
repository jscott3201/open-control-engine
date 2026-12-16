//! The emitter's namespace rule through the binary (issue #677): all emitting verbs refuse
//! a namespace with no scheme, or with the scheme `S231`, as `invalid-namespace` before anything
//! is emitted, and every document `emit` writes with exit 0 loads in a fresh engine.
//!
//! Until issue #677 `oce emit --namespace '#'` exited 0 with a document whose every IRI the
//! engine refused as `relative-iri`: the rule asked for no scheme, and stage 2 loaded the
//! document emitted under the default namespace instead of the bytes written. `oce-author`'s
//! `emit_namespaces.rs` holds the rule to the engine character by character.

mod support;

use std::fs;

use oce_api::MAX_CXF_BYTES;
use oce_author::{EmitError, EmitOptions, parse_text};
use serde_json::json;
use support::{author_fixture, crate_dir, engine_id, gain_chain, oce, oce_in, scratch};

/// The namespaces the issue names, the `S231` scheme the emitted context binds, and two more
/// without a scheme.
const REFUSED: [&str; 9] = [
    "#", "/", ":", "_:", "S231#", "a#b/", "S231:", "plant", "1a:",
];

#[test]
fn a_namespace_without_a_scheme_is_refused_by_every_verb_that_emits() {
    for file in [
        author_fixture("text/econ_enable.oce"),
        author_fixture("wire/econ_enable.json"),
    ] {
        for namespace in REFUSED {
            for verb in ["emit", "id", "check", "points", "doc"] {
                let run = oce(&[verb, &file, "--namespace", namespace], b"");
                assert_eq!(run.code, 2, "{verb} {namespace}\n{}", run.transcript());
                assert!(run.stderr.is_empty(), "{verb} {namespace}");
                let report = run.report();
                assert_eq!(report["command"], verb);
                let errors = report["errors"].as_array().expect("errors");
                assert_eq!(errors.len(), 1, "{verb} {namespace}");
                assert_eq!(errors[0]["code"], "invalid-namespace", "{verb} {namespace}");
                let detail = errors[0]["detail"].as_str().expect("a detail");
                assert!(
                    detail.starts_with(&format!("namespace `{namespace}` ")),
                    "{detail}"
                );
                // Nothing was emitted, so no stage ran and nothing was loaded.
                assert_eq!(report["findings"], json!([]), "{verb} {namespace}");
                assert!(report.get("content_id").is_none(), "{verb} {namespace}");
                let stages = report.get("stages");
                assert!(
                    stages.is_none() || stages == Some(&json!([])),
                    "{verb} {namespace}: {stages:?}"
                );
            }
        }
    }
}

#[test]
fn a_refused_namespace_writes_no_output_file() {
    let dir = scratch("namespace_rule_output");
    let text = fs::read(crate_dir().join(author_fixture("text/econ_enable.oce"))).expect("fixture");
    fs::write(dir.join("econ.oce"), text).expect("write");
    for namespace in REFUSED {
        let args = [
            "emit",
            "econ.oce",
            "--namespace",
            namespace,
            "-o",
            "econ.cxf.json",
        ];
        let run = oce_in(&dir, &args, b"");
        assert_eq!(run.code, 2, "{namespace}\n{}", run.transcript());
        assert_eq!(run.report()["errors"][0]["code"], "invalid-namespace");
        let mut names: Vec<String> = fs::read_dir(&dir)
            .expect("the scratch directory")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        assert_eq!(names, ["econ.oce"], "{namespace}: something was written");
    }
}

/// The size of `text`'s emission under `namespace`, whether or not it is over the engine's limit.
fn emitted_size(text: &str, namespace: &str) -> usize {
    let sequence = parse_text(text).expect("the chain parses");
    match oce_author::emit(&sequence, &EmitOptions::new().with_namespace(namespace)) {
        Ok(bytes) => bytes.len(),
        Err(EmitError::TooLarge { bytes, .. }) => bytes,
        Err(other) => panic!("the chain emits: {other}"),
    }
}

#[test]
fn emit_and_id_judge_the_bytes_written_under_the_namespace_given() {
    // A chain whose emission under the default namespace (`urn:oce:author:`) is just over the
    // 8 MiB an engine loads, and under `a:`, 13 bytes shorter at every IRI, is under it. Until
    // issue #677 stage 2 judged the default emission whatever `--namespace` said, so `emit` and
    // `id` refused the `a:` document as `document-too-large` though it fits.
    // Sized from two smaller chains to about 64 KiB over the limit; the window is about 0.7 MB.
    let default_size = |blocks| emitted_size(&gain_chain(blocks), "urn:oce:author:");
    let (thousand, two_thousand) = (default_size(1_000), default_size(2_000));
    let blocks = 1_000 + (MAX_CXF_BYTES + 64 * 1024 - thousand) * 1_000 / (two_thousand - thousand);
    let text = gain_chain(blocks);
    let (default, short) = (
        emitted_size(&text, "urn:oce:author:"),
        emitted_size(&text, "a:"),
    );
    assert!(
        default > MAX_CXF_BYTES,
        "{blocks} blocks: {default} bytes by default"
    );
    assert!(
        short <= MAX_CXF_BYTES,
        "{blocks} blocks: {short} bytes under `a:`"
    );
    let dir = scratch("namespace_rule_size");
    fs::write(dir.join("big.oce"), &text).expect("write");
    // The default namespace: the emitter's own refusal, as before.
    let over = oce_in(&dir, &["emit", "big.oce"], b"");
    assert_eq!(over.code, 1, "{}", over.transcript());
    let report = over.report();
    assert_eq!(report["findings"][0]["code"], "document-too-large");
    assert_eq!(report["stages"], json!(["author"]));
    // `a:`: written, and the bytes written load and name the id `id` gives the source.
    let args = ["emit", "big.oce", "--namespace", "a:", "-o", "big.cxf.json"];
    let under = oce_in(&dir, &args, b"");
    assert_eq!(under.code, 0, "{}", under.transcript());
    assert_eq!(under.report()["bytes"], short);
    let written = oce_in(&dir, &["id", "big.cxf.json"], b"");
    assert_eq!(written.code, 0, "{}", written.transcript());
    let source = oce_in(&dir, &["id", "big.oce", "--namespace", "a:"], b"");
    assert_eq!(source.code, 0, "{}", source.transcript());
    assert_eq!(written.stdout, source.stdout);
}

#[test]
fn every_document_emit_writes_loads_and_has_the_id_id_prints() {
    let text = author_fixture("text/econ_enable.oce");
    let plain = oce(&["id", &text], b"").stdout_text().to_owned();
    for namespace in [
        "urn:oce:author:",
        "urn:plant:ahu1#",
        "https://example.org/site/",
        "a:",
        "a+b.c-d:",
        "s231:",
        "urn:#",
        "http:",
    ] {
        let emitted = oce(&["emit", &text, "--namespace", namespace], b"");
        assert_eq!(emitted.code, 0, "{namespace}\n{}", emitted.transcript());
        // The bytes written load, and name the id `id` prints under the same namespace.
        assert_eq!(
            format!("{}\n", engine_id(&emitted.stdout)),
            plain,
            "{namespace}"
        );
        let id = oce(&["id", &text, "--namespace", namespace], b"");
        assert_eq!(id.stdout_text(), plain, "{namespace}");
        // Every IRI the document names starts with the namespace.
        let document: serde_json::Value =
            serde_json::from_slice(&emitted.stdout).expect("CXF is JSON");
        for node in document["@graph"].as_array().expect("a graph") {
            let iri = node["@id"].as_str().expect("an @id");
            assert!(iri.starts_with(namespace), "{namespace}: {iri}");
        }
    }
}
