//! The two lengths a load compares with the cap are the lengths the engine writes, and the load
//! refuses a model whose manifest would not fit: exactly at the cap loads, one byte past it is
//! refused.

use std::path::{Path, PathBuf};

use oce_diag::DiagCode;

use super::check_lengths;
use crate::program_identity::HASHED;
use crate::state::MAX_SNAPSHOT_BYTES;
use crate::{Engine, OcError, ProgramManifest};

/// Every `.jsonld` fixture under the facade's, the reader's and the conformance crate's
/// `tests/fixtures`, sorted.
fn fixtures() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "jsonld") {
                out.push(path);
            }
        }
    }
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut out = Vec::new();
    for krate in ["oce-api", "oce-cxf", "oce-conformance"] {
        walk(&crates.join(krate).join("tests").join("fixtures"), &mut out);
    }
    out.sort();
    out
}

/// The length of the manifest `engine`'s load counted.
fn counted(engine: &Engine) -> usize {
    engine.program().expect("a loaded program").export_len()
}

/// Hold the two lengths of `engine`'s program record to what the engine writes, and the exported
/// manifest to its own decoder and to the record's identity.
fn assert_counted(engine: &Engine, context: &str) {
    let program = engine.program().expect("a loaded program");
    let snapshot = engine
        .state_snapshot()
        .unwrap_or_else(|error| panic!("{context}: {error}"));
    assert_eq!(
        program.snapshot_len(),
        snapshot.as_bytes().len(),
        "{context}"
    );
    assert_eq!(program.identity, snapshot.program_identity(), "{context}");
    let manifest = engine
        .program_manifest()
        .unwrap_or_else(|error| panic!("{context}: {error}"));
    assert_eq!(counted(engine), manifest.as_bytes().len(), "{context}");
    assert_eq!(manifest.identity(), program.identity, "{context}");
    let decoded = ProgramManifest::from_bytes(manifest.as_bytes()).expect("its own bytes");
    assert_eq!(decoded.identity(), program.identity, "{context}");
    assert_eq!(decoded.content(), manifest.content(), "{context}");
    assert_eq!(decoded.as_bytes(), manifest.as_bytes(), "{context}");
    decoded.compare(&manifest).expect("one program");
}

const T: &str = "http://example.org#Buildings.Controls.OBC.CDL.";

fn port(id: &str, kind: &str, wired: &[String]) -> String {
    let targets = if wired.is_empty() {
        String::new()
    } else {
        let items: Vec<String> = wired
            .iter()
            .map(|target| format!("{{ \"@id\": \"{target}\" }}"))
            .collect();
        format!(", \"S231:isConnectedTo\": [ {} ]", items.join(", "))
    };
    format!(
        "{{ \"@id\": \"{id}\", \"@type\": \"S231:Real{kind}\", \"S231:isOfDataType\": \
         {{ \"@id\": \"S231:Real\" }}{targets} }}"
    )
}

/// A root `root` whose input `p:u` (a path `path_bytes` longer than written) drives `targets`
/// `Abs` blocks, and, when `constant`, a `Constant` that drives one more. With a `message`, a
/// Boolean input `urn:ok` drives an `Assert` that reports it.
fn boundary_fan_out(
    root: &str,
    path_bytes: usize,
    targets: usize,
    constant: bool,
    message: Option<&str>,
) -> Vec<u8> {
    let mut nodes = Vec::new();
    let mut blocks = Vec::new();
    let fed: Vec<String> = (0..targets).map(|i| format!("urn:a{i}.u")).collect();
    nodes.push(port("p:u", "Input", &fed));
    for i in 0..=targets {
        if i == targets && !constant {
            break;
        }
        let id = format!("urn:a{i}");
        nodes.push(format!(
            "{{ \"@id\": \"{id}\", \"@type\": \"{T}Reals.Abs\", \"S231:hasInput\": \
             {{ \"@id\": \"{id}.u\" }}, \"S231:hasOutput\": {{ \"@id\": \"{id}.y\" }} }}"
        ));
        nodes.push(port(&format!("{id}.u"), "Input", &[]));
        nodes.push(port(&format!("{id}.y"), "Output", &[]));
        blocks.push(id);
    }
    if constant {
        nodes.push(format!(
            "{{ \"@id\": \"urn:c\", \"@type\": \"{T}Reals.Sources.Constant\", \
             \"S231:hasParameter\": {{ \"@id\": \"urn:c.k\" }}, \"S231:hasOutput\": \
             {{ \"@id\": \"urn:c.y\" }} }}"
        ));
        nodes.push("{ \"@id\": \"urn:c.k\", \"S231:value\": 1.0 }".to_owned());
        nodes.push(port("urn:c.y", "Output", &[format!("urn:a{targets}.u")]));
        blocks.push("urn:c".to_owned());
    }
    let mut inputs = vec!["p:u".to_owned()];
    if let Some(message) = message {
        let boolean = "\"@type\": \"S231:BooleanInput\", \"S231:isOfDataType\": \
                       { \"@id\": \"S231:Boolean\" }";
        nodes.push(format!(
            "{{ \"@id\": \"urn:s\", \"@type\": \"{T}Utilities.Assert\", \"S231:hasInput\": \
             {{ \"@id\": \"urn:s.u\" }}, \"S231:hasParameter\": {{ \"@id\": \"urn:s.message\" }} }}"
        ));
        nodes.push(format!(
            "{{ \"@id\": \"urn:s.message\", \"@type\": \"S231:Parameter\", \"S231:isOfDataType\": {{ \"@id\": \"S231:String\" }}, \"S231:value\": \"\\\"{message}\\\"\" }}"
        ));
        nodes.push(format!("{{ \"@id\": \"urn:s.u\", {boolean} }}"));
        nodes.push(format!(
            "{{ \"@id\": \"urn:ok\", {boolean}, \"S231:isConnectedTo\": {{ \"@id\": \"urn:s.u\" }} }}"
        ));
        blocks.push("urn:s".to_owned());
        inputs.push("urn:ok".to_owned());
    }
    let list = |ids: &[String]| {
        ids.iter()
            .map(|id| format!("{{ \"@id\": \"{id}\" }}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "{{ \"@context\": {{ \"S231\": \"http://data.ashrae.org/S231#\", \"p\": \"urn:x:{}\" }}, \
         \"@graph\": [ {{ \"@id\": \"{root}\", \"@type\": \"S231:Block\", \
         \"S231:containsBlock\": [ {} ], \"S231:hasInput\": [ {} ] }},\n{} ] }}",
        "k".repeat(path_bytes),
        list(&blocks),
        list(&inputs),
        nodes.join(",\n")
    )
    .into_bytes()
}

#[test]
fn the_counted_lengths_are_the_lengths_the_engine_writes_before_and_after_a_frame() {
    let mut loaded = 0;
    for path in fixtures() {
        let context = path.display().to_string();
        let document = std::fs::read(&path).expect("readable");
        let mut engine = Engine::new();
        if engine.load_cxf(&document).is_err() {
            continue;
        }
        // A model that loads has a content id and a durable snapshot (issue #817).
        engine
            .content_id()
            .unwrap_or_else(|error| panic!("{context}: {error}"));
        assert_counted(&engine, &context);
        // A frame writes state and no more: the lengths and the manifest stay.
        let exported = engine.program_manifest().expect("a manifest");
        for time in [0.0, 1.0] {
            if crate::tests::common::advance_synthetic(&mut engine, time).is_ok() {
                assert_counted(&engine, &context);
                assert_eq!(
                    engine.program_manifest().expect("a manifest").as_bytes(),
                    exported.as_bytes(),
                    "{context}"
                );
            }
        }
        loaded += 1;
    }
    assert!(loaded >= 100, "only {loaded} fixtures snapshot");
    for (path_bytes, targets) in [(1, 1), (8, 3), (300, 17), (5_000, 40)] {
        let mut engine = Engine::new();
        let document = boundary_fan_out("urn:top", path_bytes, targets, true, Some("m"));
        let _ = engine.load_cxf(&document).expect("loads");
        assert_counted(&engine, "a fan-out");
    }
}

/// What a longer name costs: the manifest carries it, the snapshot does not.
#[test]
fn a_snapshot_of_longer_names_has_the_same_length() {
    let lengths = |path_bytes: usize| {
        let mut engine = Engine::new();
        let document = boundary_fan_out("urn:top", path_bytes, 17, true, None);
        let _ = engine.load_cxf(&document).expect("loads");
        let program = engine.program().expect("a loaded program");
        (program.snapshot_len(), program.export_len())
    };
    let ((short, brief), (long, verbose)) = (lengths(1), lengths(5_000));
    assert_eq!(short, long);
    assert!(verbose > brief + 17 * 4_999, "{brief} {verbose}");
}

#[test]
fn a_manifest_at_the_cap_loads_and_one_byte_more_is_refused_with_the_engine_unchanged() {
    // A 1 MiB boundary path fanned out to 62 inputs: the manifest spells it once per input, about
    // 62 MiB, and the message of an `Assert` (written once in it) makes up the rest a byte at a
    // time. The manifest is counted, never written: written, it would peak at several times the
    // cap.
    let cap = usize::try_from(MAX_SNAPSHOT_BYTES).expect("fits");
    let document =
        |pad: usize| boundary_fan_out("urn:top", 1 << 20, 62, false, Some(&"z".repeat(pad)));
    let mut engine = Engine::new();
    let _ = engine.load_cxf(&document(1)).expect("under the cap");
    let short = counted(&engine);
    let snapshot = engine.state_snapshot_len().expect("a loaded program");
    assert!(snapshot < 2_000, "{snapshot} bytes for a 62 MiB manifest");
    let pad = 1 + cap - short;
    let mut engine = Engine::new();
    HASHED.set(0);
    let _ = engine.load_cxf(&document(pad)).expect("exactly at the cap");
    assert_eq!(HASHED.get(), 1);
    assert_eq!(counted(&engine), cap);
    assert_eq!(engine.state_snapshot_len().expect("loaded"), snapshot);

    let before = engine.state_snapshot().expect("a snapshot");
    let error = engine
        .load_cxf(&document(pad + 1))
        .map(drop)
        .expect_err("one byte past the cap");
    assert_past(&error, "program manifest", cap + 1);
    // Hashing reads a long name again for every key that spells it, so a program that the count
    // refuses is not hashed: a document of a few MiB could ask for a manifest of many GB.
    assert_eq!(HASHED.get(), 1, "the refused manifest was hashed");
    let after = engine.state_snapshot().expect("the program it held");
    assert_eq!(after.as_bytes(), before.as_bytes());
}

/// `error` is one resource refusal of `what`, of `length` bytes.
fn assert_past(error: &OcError, what: &str, length: usize) {
    let refusals: Vec<_> = error
        .diagnostics()
        .iter()
        .filter(|d| d.is_error())
        .collect();
    assert_eq!(refusals.len(), 1, "{error:?}");
    assert_eq!(refusals[0].code, DiagCode::ResourceLimitExceeded);
    let message = &refusals[0].message;
    assert!(message.contains(what), "{message}");
    assert!(
        message.contains(&format!("would take {length} bytes")),
        "{message}"
    );
    assert!(matches!(
        error,
        OcError::Validate { .. } | OcError::LoadContext { .. }
    ));
}

/// With the real cap no program reaches the second comparison with a snapshot past it, so a
/// smaller cap shows that it is made, that it names the snapshot, and that the manifest is first.
#[test]
fn each_length_is_compared_with_the_cap_and_named() {
    check_lengths(100, 100, 100).expect("both at the cap");
    assert_past(
        &check_lengths(101, 100, 100).expect_err("the manifest"),
        "program manifest",
        101,
    );
    assert_past(
        &check_lengths(100, 101, 100).expect_err("the snapshot"),
        "state snapshot",
        101,
    );
    assert_past(
        &check_lengths(102, 103, 100).expect_err("both"),
        "program manifest",
        102,
    );
    check_lengths(usize::MAX, 0, MAX_SNAPSHOT_BYTES).expect_err("a saturated length");
    check_lengths(0, usize::MAX, MAX_SNAPSHOT_BYTES).expect_err("a saturated length");
}
