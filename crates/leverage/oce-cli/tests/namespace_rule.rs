//! The emitter's namespace rule through the binary (issue #677): `emit`, `id` and `check` refuse
//! a namespace with no scheme, or with the scheme `S231`, as `invalid-namespace` before anything
//! is emitted, and every document `emit` writes with exit 0 loads in a fresh engine.
//!
//! Until issue #677 `oce emit --namespace '#'` exited 0 with a document whose every IRI the
//! engine refused as `relative-iri`: the rule asked for no scheme, and stage 2 loaded the
//! document emitted under the default namespace instead of the bytes written. `oce-author`'s
//! `emit_namespaces.rs` holds the rule to the engine character by character.

mod support;

use serde_json::json;
use support::{author_fixture, engine_id, oce};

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
            for verb in ["emit", "id", "check"] {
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
