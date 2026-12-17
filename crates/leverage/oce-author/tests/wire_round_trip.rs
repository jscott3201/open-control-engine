//! Wire → model → wire byte equality: the reference bundles, every checked-in bundle and the
//! authoring note's worked example (issue #463 acceptance).

use crate::support;

use oce_author::{from_wire_str, to_wire_string, validate};

use support::{compare_or_bless, econ_enable, every_element, fixture};

/// The JSON block of the note's "Wire form" section, copied verbatim into
/// `tests/fixtures/note/wire_example.json` (a test that read the note itself would put a docs file
/// on the determinism lane's trigger list).
fn note_wire_example() -> String {
    std::fs::read_to_string(fixture("note/wire_example.json")).expect("read the note's example")
}

#[test]
fn wire_preserves_declared_names_for_validation_at_and_beyond_the_limit() {
    for length in [128, 129] {
        let mut sequence = econ_enable();
        sequence.name = oce_author::Identifier::unchecked("x".repeat(length));
        let read =
            from_wire_str(&to_wire_string(&sequence).unwrap()).expect("wire accepts both names");
        assert_eq!(read, sequence);
        let findings = validate(&read);
        if length == 128 {
            assert!(findings.is_empty(), "{findings:?}");
        } else {
            assert_eq!(
                support::codes(&findings),
                [("invalid-name", "sequence".into())]
            );
        }
    }
}

#[test]
fn reference_bundles_match_their_checked_in_wire_bytes() {
    for (file, sequence) in [
        ("wire/econ_enable.json", econ_enable()),
        ("wire/every_element.json", every_element()),
    ] {
        let written = to_wire_string(&sequence).unwrap();
        compare_or_bless(&fixture(file), &written);
        let read = from_wire_str(&written).expect("canonical bundle reads back");
        assert_eq!(read, sequence, "{file}: wire → model loses nothing");
    }
}

#[test]
fn reference_bundles_validate_clean() {
    for sequence in [econ_enable(), every_element()] {
        let findings = validate(&sequence);
        assert!(findings.is_empty(), "{}: {findings:#?}", sequence.name);
    }
}

#[test]
fn every_checked_in_bundle_round_trips_byte_for_byte() {
    let dir = fixture("wire");
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .expect("read fixtures/wire")
        .map(|entry| entry.expect("dir entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    entries.sort();
    assert!(
        entries.len() >= 3,
        "the bundle corpus is present: {entries:?}"
    );
    for path in entries {
        let text = std::fs::read_to_string(&path).expect("read bundle");
        let model =
            from_wire_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert_eq!(to_wire_string(&model).unwrap(), text, "{}", path.display());
        assert_eq!(
            from_wire_str(&to_wire_string(&model).unwrap()).as_ref(),
            Ok(&model)
        );
    }
}

#[test]
fn the_notes_worked_wire_example_parses_and_canonicalizes_stably() {
    let example = note_wire_example();
    let model = from_wire_str(&example).expect("the note's example parses");
    assert_eq!(model.name.as_str(), "econ_enable");
    assert_eq!(model.params.len(), 1);
    assert_eq!(model.connections.len(), 1);
    let canonical = to_wire_string(&model).unwrap();
    compare_or_bless(&fixture("wire/note_example.json"), &canonical);
    let again = from_wire_str(&canonical).expect("canonical form reads back");
    assert_eq!(again, model);
    assert_eq!(to_wire_string(&again).unwrap(), canonical);
}

#[test]
fn the_notes_abridged_example_reports_its_missing_block() {
    // The note abridges the document: `sub` is connected but not declared.
    let model = from_wire_str(&note_wire_example()).expect("parses");
    let codes: Vec<_> = validate(&model)
        .into_iter()
        .map(|f| (f.code, f.subject))
        .collect();
    assert_eq!(
        codes,
        vec![("unknown-source", "connection[0]".to_owned())],
        "only the abridgement is wrong"
    );
}

#[test]
fn writing_twice_yields_identical_bytes() {
    let sequence = every_element();
    assert_eq!(
        to_wire_string(&sequence).unwrap(),
        to_wire_string(&sequence.clone()).unwrap()
    );
}

#[test]
fn non_canonical_spacing_reads_to_the_same_model() {
    let canonical = to_wire_string(&econ_enable()).unwrap();
    let squeezed: String = canonical
        .lines()
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("")
        .replace(" -> ", "->");
    let model = from_wire_str(&squeezed).expect("compact JSON reads");
    assert_eq!(model, econ_enable());
    assert_eq!(to_wire_string(&model).unwrap(), canonical);
}
