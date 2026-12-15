//! The blob round trip (issue #403): for the 46 G36 fixtures and `stage_holds`, load the CXF on
//! this target through the facade, encode the compiled-schedule blob, decode it with the `no_std`
//! execution entry (`oce_graph::blob::Executable`), run the same frames through both, and compare
//! bit for bit: every boundary output by its raw bits after every frame, the warnings each frame
//! emitted (class, block index, code, message, time bits and level, in emission order), and the
//! raw state words after load and after every frame (private facade witness against
//! `Executable::state_words`, the executable's own layout; the portable snapshot is not compared
//! here). The encoded blob must equal the checked-in golden, and the entry's run must reproduce
//! the pinned run digest.
//!
//! **Frames.** The suite drives `oce-graph`'s shared schedule (`tests/support/frame_schedule.rs`,
//! included by path): 160 frames per fixture spanning about 3.3 hours, each input's value a
//! function of its slot's type and acceptance domain. It is the convention the blob goldens, the
//! run digests, the facade's dual-path test and the firmware image already use, and it is defined
//! for all 46 G36 fixtures; the conformance driver's Tier-2 reference schedules cover only the
//! fixtures with reference traces, so reusing them would leave fixtures out. `stage_holds` instead
//! uses nine summed 0.1 s frames to exercise nominal 0.3 s and off-grid 0.35 s holds.
//!
//! # Modes
//!
//! Every mode compares the entry's `stage_holds` trace with the checked-in trace.
//!
//! * Neither variable set: the facade against the entry on this target, plus the golden and
//!   digest checks.
//! * `OCE_ROUND_TRIP_OUT=<dir>`: also write the recorded artifact (below) into `<dir>`, created
//!   if absent. Every determinism cell does this in CI; the x86_64 debug cell's recording is the
//!   artifact the other legs replay.
//! * `OCE_ROUND_TRIP_EXPECT=<dir>`: also read the recorded artifact from `<dir>`, require its blob
//!   bytes to equal this target's encoding, decode and run the *recorded* blob (encoded on the
//!   recording host), and compare this target's run with the recorded one. The aarch64 and
//!   `wasm32-wasip1` legs do this in CI. The facade is available on every target the suite runs
//!   on, so the facade-against-entry comparison runs in this mode too.
//!
//! Setting both is refused. A relative directory resolves against the workspace root, as the CI
//! cells pass it: nextest runs this binary from the package directory (GitHub #438).
//!
//! # The recorded artifact, format version 1
//!
//! One directory, two files per fixture and nothing else (the reader refuses any other name):
//!
//! * `<fixture>.oceb` — the blob bytes the recording target encoded.
//! * `<fixture>.trace.tsv` — UTF-8 text, one record per line, fields separated by one tab, every
//!   line ending in `\n`, in this order:
//!
//! ```text
//! oce-blob-round-trip<TAB>1
//! fixture<TAB><name>
//! blob<TAB><byte length><TAB><FNV-1a-64 of the blob file, 16 hex digits>
//! outputs<TAB><n>
//! output<TAB><slot><TAB><path>              n lines, slots 0 to n-1
//! words<TAB><w>                             state words per snapshot
//! load<TAB><word>...                        w words after load
//! frame<TAB><k><TAB><time bits><TAB><sequence>  per frame, k from 0
//! out<TAB><value>...                        n boundary outputs, slot order
//! warn<TAB><source><TAB><message><TAB><block index><TAB><code><TAB>warning<TAB><time bits>
//! state<TAB><word>...                       w words after the frame
//! end<TAB><frames>
//! ```
//!
//! Words and time bits are sixteen lowercase hex digits. A value is `r:<16 hex>` (a Real's IEEE-754
//! bits), `i:<decimal>`, `b:0` or `b:1`, `s:<text>` or `e:<class>:<ordinal>`. Text escapes `\`,
//! tab, newline and carriage return as `\\`, `\t`, `\n`, `\r`, and other control characters as
//! `\xHH`. Counts are canonical unsigned decimals. The reader bounds every file (32 MiB per trace,
//! 1 MiB per blob) before reading it, every declared count, and refuses anything off-grammar with a
//! typed error naming the file and line; it never panics.

#![allow(
    clippy::print_stdout,
    reason = "the per-fixture lines are the evidence a CI log shows"
)]

#[path = "blob_round_trip/artifact.rs"]
mod artifact;
#[path = "../../oce-api/tests/support/blob_corpus.rs"]
mod blob_corpus;
#[path = "blob_round_trip/controls.rs"]
mod controls;
#[path = "../../oce-graph/tests/support/frame_schedule.rs"]
mod frame_schedule;
#[path = "blob_round_trip/schedule.rs"]
mod schedule;
#[path = "blob_round_trip/trace.rs"]
mod trace;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use artifact::Recorded;
use blob_corpus::{STAGE_HOLDS, determinism_dir, fixture_bytes};
use frame_schedule::{DIGEST_TABLE, parse_digests};
use schedule::Schedule;
use trace::{GOLDEN_VS_ENCODED, RECORDED_VS_CURRENT};

/// The variable that selects record mode.
const OUT_VAR: &str = "OCE_ROUND_TRIP_OUT";
/// The variable that selects expect mode.
const EXPECT_VAR: &str = "OCE_ROUND_TRIP_EXPECT";

const STAGE_BLESS_HINT: &str = "For an intentional change, regenerate the Stage trace and digest with \
    `RUSTFLAGS='--cfg oce_state_verification' OCE_BLESS_FRAME_DIGESTS=1 cargo test -p oce-conformance --locked --test blob_round_trip \
    the_recorded_firings_cover_both_sides_of_the_summed_clock_boundary`.";

/// The workspace root, which every relative path resolves against.
fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// What a run of the suite does beyond the facade-against-entry comparison.
#[derive(Debug, PartialEq, Eq)]
enum Mode {
    /// Compare on this target only.
    Local,
    /// Also write the recorded artifact into the directory.
    Record(PathBuf),
    /// Also compare with the recorded artifact in the directory.
    Expect(PathBuf),
}

/// The mode the two variables select, resolving a relative directory against the workspace root.
/// An empty value counts as unset.
///
/// # Errors
/// Both variables set.
fn mode_from(out: Option<OsString>, expect: Option<OsString>) -> Result<Mode, String> {
    let resolve = |value: OsString| {
        let path = PathBuf::from(value);
        if path.is_absolute() {
            path
        } else {
            workspace_root().join(path)
        }
    };
    match (
        out.filter(|v| !v.is_empty()),
        expect.filter(|v| !v.is_empty()),
    ) {
        (None, None) => Ok(Mode::Local),
        (Some(out), None) => Ok(Mode::Record(resolve(out))),
        (None, Some(expect)) => Ok(Mode::Expect(resolve(expect))),
        (Some(_), Some(_)) => Err(format!(
            "set {OUT_VAR} or {EXPECT_VAR}, not both: a run records an artifact or checks one"
        )),
    }
}

/// What one fixture's round trip covered, for the evidence line.
struct Covered {
    blob_bytes: usize,
    outputs: usize,
    words: usize,
    warnings: usize,
    digest: String,
}

/// One fixture's round trip in `mode`, with its recorded artifact in expect mode.
fn round_trip(
    name: &str,
    digest: &str,
    recorded: Option<&Recorded>,
    mode: &Mode,
) -> Result<Covered, String> {
    let golden = blob_corpus::golden(name);
    let schedule = Schedule::for_fixture(name);
    let (mut facade, blob, definitions) = trace::run_facade(&fixture_bytes(name), schedule)
        .map_err(|error| format!("{name}: {error}"))?;
    trace::compare_bytes(name, GOLDEN_VS_ENCODED, &golden, &blob).map_err(|m| m.to_string())?;
    // In expect mode the entry decodes the bytes the recording host encoded, not its own.
    let decoded: &[u8] = match recorded {
        Some(recorded) => {
            trace::compare_bytes(name, RECORDED_VS_CURRENT, &recorded.blob, &blob)
                .map_err(|m| m.to_string())?;
            &recorded.blob
        }
        None => &blob,
    };
    let (entry, run_digest) = trace::run_entry(&mut facade, decoded, &definitions, schedule)
        .map_err(|error| format!("{name}: {error}"))?;
    trace::compare_facade(name, &facade, &entry).map_err(|m| m.to_string())?;
    if name == STAGE_HOLDS {
        let pinned = read(&determinism_dir().join(format!("{name}.trace.tsv")));
        let golden = artifact::parse(name, "checked-in Stage trace", &pinned, blob.clone())
            .map_err(|e| format!("{e}. {STAGE_BLESS_HINT}"))?;
        trace::compare(name, ("golden", "entry"), &golden.trace, &entry)
            .map_err(|m| format!("{m}. {STAGE_BLESS_HINT}"))?;
    }
    if run_digest != digest {
        let mismatch = format!("{name}: run digest {run_digest}, but the golden pins {digest}");
        return Err(if name == STAGE_HOLDS {
            format!("{mismatch}. {STAGE_BLESS_HINT}")
        } else {
            mismatch
        });
    }
    if let Some(recorded) = recorded {
        trace::compare(name, RECORDED_VS_CURRENT, &recorded.trace, &entry)
            .map_err(|m| m.to_string())?;
    }
    if let Mode::Record(dir) = mode {
        artifact::write(dir, name, &blob, &entry)?;
    }
    Ok(Covered {
        blob_bytes: blob.len(),
        outputs: entry.outputs.len(),
        words: entry.initial_words.len(),
        warnings: entry.frames.iter().map(|f| f.warnings.len()).sum(),
        digest: run_digest,
    })
}

#[cfg(not(oce_state_verification))]
#[test]
fn every_fixture_round_trips_through_its_blob_bit_for_bit() {
    assert!(
        std::env::var_os(OUT_VAR).is_none() && std::env::var_os(EXPECT_VAR).is_none(),
        "record and expect require private state verification"
    );
    run_fixtures();
}

#[cfg(oce_state_verification)]
#[test]
fn blob_paths_match_live_state() {
    run_fixtures();
}

fn run_fixtures() {
    let mode = mode_from(std::env::var_os(OUT_VAR), std::env::var_os(EXPECT_VAR))
        .unwrap_or_else(|error| panic!("{error}"));
    let mut fixtures: Vec<String> = blob_corpus::determinism_fixtures()
        .map(str::to_owned)
        .collect();
    fixtures.sort_unstable();
    assert_eq!(
        fixtures.len(),
        47,
        "expected 46 G36 fixtures and {STAGE_HOLDS}"
    );
    let table = String::from_utf8(read(
        &workspace_root().join("crates/oce-graph").join(DIGEST_TABLE),
    ))
    .expect("the digest table is UTF-8");
    let mut digests = parse_digests(&table);
    let stage_digest =
        std::fs::read_to_string(determinism_dir().join(format!("{STAGE_HOLDS}.digest.tsv")))
            .unwrap();
    digests.extend(parse_digests(&stage_digest));
    digests.sort_unstable();
    let names: Vec<&String> = digests.iter().map(|(name, _)| name).collect();
    assert_eq!(names, fixtures.iter().collect::<Vec<_>>(), "{DIGEST_TABLE}");

    let recorded = match &mode {
        Mode::Expect(dir) => Some(
            artifact::read_dir(dir, &fixtures)
                .unwrap_or_else(|error| panic!("the recorded artifact is refused: {error}")),
        ),
        Mode::Record(dir) => {
            std::fs::create_dir_all(dir)
                .unwrap_or_else(|error| panic!("create {}: {error}", dir.display()));
            None
        }
        Mode::Local => None,
    };
    println!(
        "blob round trip: {mode:?}, {} fixtures (160 frames per G36 fixture, 9 summed-clock Stage frames)",
        fixtures.len()
    );

    let mut failures = Vec::new();
    for (index, (name, (_, digest))) in fixtures.iter().zip(&digests).enumerate() {
        let recorded = recorded.as_ref().map(|all| &all[index]);
        match round_trip(name, digest, recorded, &mode) {
            Ok(covered) => println!(
                "blob round trip {name}: blob={}B outputs={} words={} warnings={} digest={}",
                covered.blob_bytes,
                covered.outputs,
                covered.words,
                covered.warnings,
                covered.digest
            ),
            Err(error) => failures.push(error),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} fixtures failed the blob round trip:\n{}",
        failures.len(),
        fixtures.len(),
        failures.join("\n")
    );
}
