//! Compiled-schedule blob goldens (GitHub #400): every G36 catalog fixture's blob is checked in
//! under `tests/fixtures/blob/` and re-encoded byte for byte, decoded and re-encoded byte for byte,
//! and the per-class signature-hash table is pinned. Bless with `OCE_BLESS_BLOB=1`.
//!
//! The named Stage fixture lives in the workspace's `tests/fixtures/determinism/` and joins only the blob
//! comparison. With `OCE_BLOB_OUT` set, all 47 concatenated blobs are written there for the
//! determinism matrix's cross-architecture and cross-codegen byte comparison in `pr-gate.yml`.

#[path = "support/blob_corpus.rs"]
mod blob_corpus;

use std::fmt::Write as _;
use std::path::PathBuf;

use blob_corpus::{FIXTURES, compile, fixture_names_on_disk};
use oce_graph::blob::{decode, encode};

/// The canonical content id of the worked example the blob notes dump.
const WORKED_EXAMPLE_CONTENT_ID: &str =
    "oce:canon1:921dbec783dbd3dd3e8d9a1000928cd751b526b0bf0ca2928bc57169e388488c";

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/blob")
}

fn bless() -> bool {
    oce_bless::enabled("OCE_BLESS_BLOB")
}

#[test]
fn the_corpus_is_every_g36_catalog_fixture_and_not_the_resolver_contract_document() {
    let on_disk = fixture_names_on_disk();
    assert_eq!(
        on_disk.len(),
        47,
        "46 catalog fixtures plus member_list_interface"
    );
    let mut expected: Vec<&str> = FIXTURES.to_vec();
    expected.push("member_list_interface");
    expected.sort_unstable();
    assert_eq!(on_disk, expected);
    assert_eq!(FIXTURES.len(), 46);
}

#[test]
fn every_fixture_blob_matches_its_checked_in_golden_byte_for_byte() {
    let mut matrix = Vec::new();
    let mut mismatches = Vec::new();
    for name in blob_corpus::determinism_fixtures() {
        let compiled = compile(name);
        let first = compile(name);
        assert_eq!(compiled.bytes, first.bytes, "{name}: two encodings differ");
        matrix.extend_from_slice(&compiled.bytes);
        let path = blob_corpus::blob_path(name);
        if bless() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &compiled.bytes).unwrap();
            continue;
        }
        let golden = std::fs::read(&path)
            .unwrap_or_else(|err| panic!("{name}: read {}: {err}", path.display()));
        if golden != compiled.bytes {
            let first = golden
                .iter()
                .zip(&compiled.bytes)
                .position(|(a, b)| a != b)
                .unwrap_or(golden.len().min(compiled.bytes.len()));
            mismatches.push(format!(
                "{name}: first difference at byte {first:#x}; golden {} bytes, encoded {} bytes",
                golden.len(),
                compiled.bytes.len()
            ));
        }
    }
    if let Some(out) = std::env::var_os("OCE_BLOB_OUT").filter(|out| !out.is_empty()) {
        // A relative path is relative to the workspace root, as the CI cells pass it; nextest
        // runs this binary from the package directory.
        let out = PathBuf::from(out);
        let out = if out.is_absolute() {
            out
        } else {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(out)
        };
        std::fs::write(&out, &matrix)
            .unwrap_or_else(|err| panic!("write {}: {err}", out.display()));
    }
    assert!(
        mismatches.is_empty(),
        "blob bytes differ from the goldens:\n{}\nbless deliberately with OCE_BLESS_BLOB=1",
        mismatches.join("\n")
    );
}

#[test]
fn decoding_and_re_encoding_reproduces_every_golden() {
    for name in FIXTURES {
        let bytes = std::fs::read(golden_dir().join(format!("{name}.oceb"))).unwrap();
        let decoded = decode(&bytes).unwrap_or_else(|err| panic!("{name}: {err}"));
        let again = encode(&decoded.source()).unwrap_or_else(|err| panic!("{name}: {err}"));
        assert!(
            again == bytes,
            "{name}: decode then encode is not byte-identical"
        );
        assert!(
            !decoded.target_bound,
            "{name}: no catalog fixture is target-bound"
        );
    }
}

#[test]
fn the_content_id_field_is_the_canonical_digest_for_every_fixture_refused_export_or_not() {
    let mut refused = Vec::new();
    for name in FIXTURES {
        let compiled = compile(name);
        let decoded = decode(&compiled.bytes).unwrap();
        let id = &compiled.content_id;
        // The 32 header bytes are the SHA-256 digest in output order, with no padding, and the
        // id's hex digits spell exactly those bytes.
        assert_eq!(decoded.content_id, Some(*id.digest()), "{name}");
        assert_eq!(&compiled.bytes[20..52], id.digest(), "{name}");
        let hex: String = compiled.bytes[20..52]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(id.as_str(), format!("oce:canon1:{hex}"), "{name}");
        let mut engine = oce_api::Engine::new();
        let _ = engine.load_cxf(&blob_corpus::fixture_bytes(name)).unwrap();
        assert_eq!(engine.content_id().unwrap(), *id, "{name}");
        if let Err(error) = engine.export_cxf() {
            assert_eq!(
                error.diagnostics()[0].code,
                oce_diag::DiagCode::IoIdentityLoss
            );
            refused.push(*name);
        }
    }
    assert_eq!(refused.len(), 13, "the 13 refused exports: {refused:?}");
}

#[test]
fn the_worked_example_has_the_design_note_layout() {
    let compiled = compile("generic_air_economizer_high_limits_ashrae_differential");
    let bytes = &compiled.bytes;
    assert_eq!(bytes.len(), 418);
    assert_eq!(&bytes[..4], b"OCEB");
    assert_eq!(&bytes[4..8], [1, 0, 1, 0]);
    assert_eq!(&bytes[8..14], [0, 0, 14, 0, 0, 0]);
    assert_eq!(&bytes[14..20], [0, 0, 0xa2, 0x01, 0, 0]);
    assert_eq!(compiled.content_id.as_str(), WORKED_EXAMPLE_CONTENT_ID);
    // Section frames at the offsets the note's dump shows.
    for (offset, id, length) in [
        (0x34, 1u32, 0x26u32),
        (0x62, 2, 0x37),
        (0xa1, 3, 8),
        (0xb1, 4, 4),
        (0xbd, 5, 0xd9),
    ] {
        let frame: [u8; 8] = bytes[offset..offset + 8].try_into().unwrap();
        assert_eq!(frame[..4], id.to_le_bytes(), "section {id} id");
        assert_eq!(frame[4..], length.to_le_bytes(), "section {id} length");
    }
    let hash = oce_blocks::class_signature_hash("CDL.Reals.AddParameter").unwrap();
    assert_eq!(bytes[0x5a..0x62], hash.to_le_bytes());
}

/// The per-class signature hashes, one `<16 hex digits>\t<class path>` line per registered class
/// in catalog order: any change to a class's record shows up here in review.
#[test]
fn the_per_class_signature_hash_table_matches_its_golden() {
    let mut table = String::new();
    for entry in oce_blocks::catalog() {
        writeln!(table, "{:016x}\t{}", entry.signature_hash, entry.class_path).unwrap();
    }
    let path = golden_dir().join("class_signatures.tsv");
    if bless() {
        std::fs::create_dir_all(golden_dir()).unwrap();
        std::fs::write(&path, &table).unwrap();
        return;
    }
    let golden = std::fs::read_to_string(&path).unwrap();
    assert!(
        golden == table,
        "class signature hashes changed; review the diff and bless with OCE_BLESS_BLOB=1"
    );
}

// Blob summaries (issue #448). The helpers are declared here, after every test above, so that
// the line anchors `docs/product-contract.md` holds for those tests do not move.
#[path = "support/blob_image.rs"]
mod blob_image;
#[path = "support/blob_summary_facts.rs"]
mod blob_summary_facts;

/// The checked-frame warning reservation of each golden, summed as `Candidate::build` sums it:
/// one record for each instance `oce_blocks::warning_message_bytes` names, holding the class path
/// and that many message bytes. The "Checked execution" row of `docs/host-responsibilities.md`
/// quotes the corpus maxima and the supply-fan blob's figure; this keeps them true.
#[test]
fn the_checked_warning_reservations_are_the_documented_ones() {
    let mut reservations = Vec::new();
    for name in FIXTURES {
        let bytes = std::fs::read(golden_dir().join(format!("{name}.oceb"))).unwrap();
        let decoded = decode(&bytes).unwrap();
        let (mut records, mut text) = (0_usize, 0_usize);
        for (instance, block) in decoded.model.blocks.iter().zip(&decoded.blocks) {
            let class = block.signature().class_path;
            if let Some(message) = oce_blocks::warning_message_bytes(class, &instance.params) {
                records += 1;
                text += class.len() + message;
            }
        }
        reservations.push((*name, records, text));
    }
    let most = |pick: fn(&(&str, usize, usize)) -> usize| {
        let max = reservations.iter().map(pick).max().unwrap();
        let names: Vec<&str> = reservations
            .iter()
            .filter(|reservation| pick(reservation) == max)
            .map(|reservation| reservation.0)
            .collect();
        (max, names)
    };
    // Four Asserts and four Lines with a limit on; 4 records and 256 bytes before issue #767.
    let controller = vec!["cooling_only_controller"];
    assert_eq!(
        most(|r| r.1),
        (8, controller.clone()),
        "most records: {reservations:?}"
    );
    assert_eq!(
        most(|r| r.2),
        (412, controller),
        "most bytes: {reservations:?}"
    );
    let fan = reservations
        .iter()
        .find(|reservation| reservation.0 == "multizone_vav_supply_fan")
        .unwrap();
    assert_eq!(
        (fan.1, fan.2),
        (3, 368),
        "the supply-fan blob the firmware image embeds"
    );
}

fn summary_golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/blob_summary")
}

/// One `<fixture>.json` per blob golden: everything `oce_api::inspect_blob` reports the
/// fixture's blob to record, in the fixed spelling of `blob_summary_facts::Facts::to_json`; its
/// verdict on each (`decode_refusal`) is asserted here to be acceptance. Every
/// determinism cell (x86_64 and aarch64, debug and release codegen) and both platform cells
/// compare against these same bytes, so a summary that differed on one of them fails there.
#[test]
fn every_fixture_blob_summary_matches_its_checked_in_json_byte_for_byte() {
    use blob_summary_facts::Facts;

    let mut mismatches = Vec::new();
    for name in FIXTURES {
        let compiled = compile(name);
        let summary = oce_api::inspect_blob(&compiled.bytes)
            .unwrap_or_else(|err| panic!("{name}: inspect: {err}"));
        let again = oce_api::inspect_blob(&compiled.bytes).unwrap();
        assert_eq!(summary, again, "{name}: two summaries of one blob differ");
        // The verdict is not in the JSON, which spells what a blob records about itself: every
        // golden is of a blob this build's decoder accepts (issue #680).
        assert_eq!(
            summary.decode_refusal, None,
            "{name}: the build that encoded the blob refuses it"
        );
        let json = Facts::of_summary(&summary).to_json();
        assert_eq!(
            json,
            Facts::of_summary(&again).to_json(),
            "{name}: two renderings differ"
        );
        let path = summary_golden_dir().join(format!("{name}.json"));
        if bless() {
            std::fs::create_dir_all(summary_golden_dir()).unwrap();
            std::fs::write(&path, &json).unwrap();
            continue;
        }
        let golden = std::fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("{name}: read {}: {err}", path.display()));
        if golden != json {
            let line = golden
                .lines()
                .zip(json.lines())
                .position(|(a, b)| a != b)
                .unwrap_or(golden.lines().count().min(json.lines().count()));
            mismatches.push(format!("{name}: first difference at line {}", line + 1));
            continue;
        }
        // The checked-in blob golden summarises to the same bytes as the fresh encoding.
        let checked_in = oce_api::inspect_blob(&blob_corpus::golden(name))
            .unwrap_or_else(|err| panic!("{name}: inspect the golden: {err}"));
        assert_eq!(checked_in, summary, "{name}: the golden blob's summary");
        assert_eq!(
            checked_in.decode_refusal, None,
            "{name}: this build refuses the checked-in blob"
        );
        // An independent JSON reader finds every fact the summary holds in the golden text.
        assert_eq!(
            Facts::from_json(&golden),
            Facts::of_summary(&summary),
            "{name}: the golden read back"
        );
    }
    assert!(
        mismatches.is_empty(),
        "blob summaries differ from the goldens:\n{}\nbless deliberately with OCE_BLESS_BLOB=1",
        mismatches.join("\n")
    );
}

#[test]
fn the_summary_goldens_are_exactly_one_per_fixture() {
    if bless() {
        // The test above is writing the directory; the run without the switch checks it.
        return;
    }
    let mut on_disk: Vec<String> = std::fs::read_dir(summary_golden_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    on_disk.sort_unstable();
    let mut expected: Vec<String> = FIXTURES.iter().map(|name| format!("{name}.json")).collect();
    expected.sort_unstable();
    assert_eq!(on_disk, expected);
}

#[path = "support/blob_declared.rs"]
mod blob_declared;

/// The one checked-in blob that records a declared frame period (issue #1313): a catalog fixture
/// compiled for 10 s. It is outside the 46 goldens and the determinism matrix, because no host can
/// declare a period yet. Every determinism cell and both platform cells compare it here.
#[test]
fn the_declared_period_blob_matches_its_checked_in_golden_byte_for_byte() {
    let period = blob_declared::period(blob_declared::GOLDEN_SECONDS);
    let undeclared = compile(blob_declared::GOLDEN_FIXTURE).bytes;
    let bytes = blob_declared::compiled_for(&undeclared, Some(period));
    let path = blob_declared::golden_path();
    if bless() {
        std::fs::write(&path, &bytes).unwrap();
        return;
    }
    let golden = std::fs::read(&path).unwrap();
    assert!(
        golden == bytes,
        "the declared-period blob changed; bless deliberately with OCE_BLESS_BLOB=1"
    );
    let decoded = decode(&golden).unwrap();
    assert_eq!(decoded.frame_period, Some(period));
    assert!(encode(&decoded.source()).unwrap() == golden, "re-encoded");
    let image = blob_image::Image::from_decoded(&decoded);
    assert!(image.to_bytes() == golden, "the test-side writer");
}
