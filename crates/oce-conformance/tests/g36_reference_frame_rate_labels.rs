//! Frame-rate-dependence labels on the G36 Tier-A sequence references, derived from the fixtures.
//!
//! golden-gen takes the exact response of every CDL `PID`/`PIDWithReset` integrator to the error
//! each frame holds until the next one, as the engine does (`docs/design/pid-held-input-step.md`).
//! Splitting a frame under unchanged inputs therefore leaves the output where it was, whatever
//! `k*dt/Ti`. What remains is the hold: where the error comes through a block whose output moves
//! between frames, such as a `MovingAverage`, the loop sees that error only at frames. An error
//! that moves by `d` over a frame of length `dt` is integrated as if it had stayed, which misses
//! up to `(k/Ti)*d*dt/2`. At `k*dt/Ti >= 2` that is the whole move or more, and the signals the PI
//! reaches must carry a `frame_rate_dependence` note. No current loop with a moving error lies in
//! `[0.2, 2)`. `g36_frame_period_independence` runs the engine at finer frames and finds the same
//! set.
//!
//! A golden scenario is surveyed against the fixture of the same name, or, for an additional
//! scenario of an existing fixture (such as a finer frame step), against the fixture named in
//! `SCENARIO_FIXTURES`; every golden scenario must resolve to a fixture.
//!
//! This suite reads each fixture's PI blocks, resolves `controllerType`, `k` and `Ti` through the
//! fixture's parameter bindings (falling back to the vendored CDL defaults only where the fixture
//! leaves a parameter unset), takes the largest step of the golden's time grid, and follows the
//! fixture's connections back to the blocks each error comes from and on to the root outputs each
//! PI reaches. A PI scenario that is not in the documented table, an unresolvable parameter, or a
//! reached output without a known golden signal fails the suite rather than passing silently.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

mod fixture;
use fixture::{Fixture, IntegratingPi};

/// `k*dt/Ti` at or above which an error that moves between frames, held over one, misses the whole
/// move or more.
const FRAME_RATE_THRESHOLD: f64 = 2.0;
const FIXTURE_DIR: &str = "crates/oce-cxf/tests/fixtures/g36";
const GOLDEN_DIR: &str = "tools/golden-gen/goldens/G36";
const CDL_REALS: &str = "third_party/modelica-buildings-cdl/Buildings/Controls/OBC/CDL/Reals";

/// Golden scenarios that reuse another scenario's fixture: `(golden scenario, fixture name)`.
const SCENARIO_FIXTURES: [(&str, &str); 1] = [(
    "multizone_vav_freeze_protection_fine_step",
    "multizone_vav_freeze_protection",
)];

/// The largest `k*dt/Ti` of every G36 golden scenario with an integrating PI, and the classes in
/// it that move the error of such a PI between frames, as documented in
/// `docs/verification-evidence.md` and the `frame_rate_dependence` field docs.
const DOCUMENTED_LOOPS: [(&str, f64, &[&str]); 12] = [
    ("cooling_only_controller", 0.1, &["PIDWithReset"]),
    ("cooling_only_dampers", 0.2, &[]),
    (
        "multizone_vav_economizer_controller_single_damper_relief_damper_fixed_21",
        120.0,
        &[],
    ),
    ("multizone_vav_economizer_limits_common", 0.05 / 120.0, &[]),
    ("multizone_vav_freeze_protection", 120.0, &[]),
    ("multizone_vav_freeze_protection_fine_step", 0.125, &[]),
    ("multizone_vav_return_fan_airflow_tracking", 2.0, &[]),
    (
        "multizone_vav_return_fan_direct_pressure",
        2.0,
        &["MovingAverage"],
    ),
    ("multizone_vav_supply_fan", 0.1 / 60.0, &["FirstOrderHold"]),
    ("multizone_vav_supply_signals", 0.05 / 600.0, &[]),
    ("thermal_zones_control_loops", 0.1 * 60.0 / 900.0, &[]),
    ("vav_single_zone", 0.25 / 20.0, &[]),
];

/// `(scenario, fixture root output, golden signal)` for outputs that need a note.
const OUTPUT_SIGNALS: [(&str, &str, &str); 3] = [
    (
        "multizone_vav_return_fan_direct_pressure",
        "dpDisSet",
        "discharge_pressure_setpoint",
    ),
    (
        "multizone_vav_return_fan_direct_pressure",
        "yRelDam",
        "relief_damper_command",
    ),
    (
        "multizone_vav_return_fan_direct_pressure",
        "yRetFan",
        "return_fan_speed",
    ),
];

/// The note golden-gen gives the source of every signal of a scenario with an integrating PI.
const SHARED_LISTING: &str = "docs/design/pid-held-input-step.md";

/// Vendored source declarations behind each labelled scenario's `Ti = 0.5 s`.
const LABELLED_SOURCE_DECLARATIONS: [(&str, &str, &[&str]); 1] = [(
    "multizone_vav_return_fan_direct_pressure",
    "AHUs/MultiZone/VAV/SetPoints/ReturnFanDirectPressure.mo",
    &["parameter Real Ti( final unit=\"s\", final quantity=\"Time\")=0.5"],
)];

/// Whether a PI needs a note on the signals it reaches.
fn depends_on_the_frame_period(pi: &IntegratingPi) -> bool {
    !pi.moving_error.is_empty() && pi.ratio >= FRAME_RATE_THRESHOLD
}

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root resolves")
}

fn read_text(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|err| panic!("read {} failed: {err}", path.display()))
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&read_text(path))
        .unwrap_or_else(|err| panic!("parse JSON {} failed: {err}", path.display()))
}

fn normalized(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Largest step of a golden's time grid; zero for a single-row golden.
fn frame_step(scenario_dir: &Path) -> f64 {
    let csv = read_text(&scenario_dir.join("reference.csv"));
    let times = csv
        .lines()
        .filter(|line| !line.starts_with('#') && !line.starts_with("double"))
        .map(|line| {
            line.split_whitespace()
                .next()
                .and_then(|cell| cell.parse::<f64>().ok())
                .unwrap_or_else(|| panic!("unparseable row {line} in {}", scenario_dir.display()))
        })
        .collect::<Vec<_>>();
    times
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .fold(0.0, f64::max)
}

/// Largest `k*dt/Ti` of a scenario and the classes that move an error of its PIs between frames.
#[derive(Debug, PartialEq)]
struct Loops {
    ratio: f64,
    moving_error: BTreeSet<String>,
}

struct Survey {
    loops: BTreeMap<String, Loops>,
    required_labels: BTreeSet<(String, String)>,
}

fn survey() -> Survey {
    let root = repository_root();
    let mut goldens = std::fs::read_dir(root.join(GOLDEN_DIR))
        .expect("enumerate G36 goldens")
        .map(|entry| entry.expect("golden entry").path())
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    goldens.sort();
    let mut loops = BTreeMap::new();
    let mut required_labels = BTreeSet::new();
    let mut surveyed = 0;
    for golden in goldens {
        let scenario = golden
            .file_name()
            .and_then(|name| name.to_str())
            .expect("golden scenario name")
            .to_string();
        let fixture_name = SCENARIO_FIXTURES
            .iter()
            .find(|(golden_scenario, _)| *golden_scenario == scenario)
            .map_or(scenario.as_str(), |(_, fixture)| fixture);
        let path = root
            .join(FIXTURE_DIR)
            .join(format!("{fixture_name}.jsonld"));
        assert!(
            path.is_file(),
            "golden scenario {scenario} has no fixture {}; add it to SCENARIO_FIXTURES",
            path.display()
        );
        let mut fixture = Fixture::load(&path);
        fixture.scenario = scenario;
        surveyed += 1;
        let pis = fixture.integrating_pis(frame_step(&golden));
        if let Some(max) = pis.iter().map(|pi| pi.ratio).reduce(f64::max) {
            let moving_error = pis.iter().flat_map(|pi| pi.moving_error.clone()).collect();
            loops.insert(
                fixture.scenario.clone(),
                Loops {
                    ratio: max,
                    moving_error,
                },
            );
        }
        for pi in pis.iter().filter(|pi| depends_on_the_frame_period(pi)) {
            assert!(
                !pi.reached_outputs.is_empty(),
                "{} reaches no root output",
                pi.block
            );
            for output in &pi.reached_outputs {
                let signal = OUTPUT_SIGNALS
                    .iter()
                    .find(|(scenario, name, _)| *scenario == fixture.scenario && name == output)
                    .map(|(_, _, signal)| *signal)
                    .unwrap_or_else(|| {
                        panic!(
                            "{} (k*dt/Ti={}) reaches root output {output} with no known golden \
                             signal; add it to OUTPUT_SIGNALS and label it",
                            pi.block, pi.ratio
                        )
                    });
                required_labels.insert((fixture.scenario.clone(), signal.to_string()));
            }
        }
    }
    assert!(
        surveyed >= 40,
        "expected the full G36 fixture set, surveyed {surveyed}"
    );
    Survey {
        loops,
        required_labels,
    }
}

fn frame_rate_notes() -> BTreeMap<(String, String), (String, String)> {
    let root = repository_root().join(GOLDEN_DIR);
    let mut notes = BTreeMap::new();
    let mut dirs = std::fs::read_dir(&root)
        .expect("enumerate G36 goldens")
        .map(|entry| entry.expect("golden entry").path())
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    dirs.sort();
    for dir in dirs {
        for entry in std::fs::read_dir(&dir).expect("enumerate golden dir") {
            let path = entry.expect("golden file").path();
            let Some(signal) = path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_suffix(".prov.json"))
                .map(str::to_string)
            else {
                continue;
            };
            let record = read_json(&path);
            if let Some(note) = record["frame_rate_dependence"].as_str() {
                let scenario = record["scenario"].as_str().expect("scenario").to_string();
                let source = record["source"].as_str().expect("source").to_string();
                notes.insert((scenario, signal), (note.to_string(), source));
            }
        }
    }
    notes
}

fn stated_ratio(ratio: f64) -> String {
    assert_eq!(ratio.fract(), 0.0, "labelled ratios are stated as integers");
    format!("k*dt/Ti={ratio:.0}")
}

/// The fixtures that hold a PID class with an integral.
pub(crate) fn fixtures_with_an_integrating_pi() -> BTreeSet<String> {
    let mut scenarios = survey().loops.into_keys().collect::<BTreeSet<_>>();
    for (scenario, _) in SCENARIO_FIXTURES {
        assert!(scenarios.remove(scenario), "{scenario} holds a PI");
    }
    scenarios
}

/// `(scenario, fixture root output)` of every signal that must carry a note.
pub(crate) fn frame_rate_dependent_outputs() -> BTreeSet<(&'static str, &'static str)> {
    OUTPUT_SIGNALS
        .iter()
        .map(|(scenario, output, _)| (*scenario, *output))
        .collect()
}

#[test]
fn every_integrating_pi_loop_is_documented() {
    let loops = survey().loops;
    let documented = DOCUMENTED_LOOPS
        .iter()
        .map(|(scenario, ratio, moving)| (scenario.to_string(), (*ratio, *moving)))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(
        loops.keys().collect::<Vec<_>>(),
        documented.keys().collect::<Vec<_>>(),
        "a G36 fixture gained or lost an integrating PI; review its frame-rate dependence and \
         update DOCUMENTED_LOOPS and the docs"
    );
    for (
        scenario,
        Loops {
            ratio,
            moving_error,
        },
    ) in &loops
    {
        let (expected, moving) = documented[scenario];
        assert!(
            (ratio - expected).abs() <= expected * 1e-12,
            "{scenario}: k*dt/Ti is {ratio}, documented {expected}"
        );
        assert!(
            moving_error.iter().eq(moving),
            "{scenario}: {moving_error:?} move the error between frames, documented {moving:?}"
        );
        assert!(
            moving.is_empty() || *ratio >= FRAME_RATE_THRESHOLD || *ratio <= 0.2,
            "{scenario}: k*dt/Ti={ratio} with a moving error lies between 0.2 and the threshold; \
             decide whether it is frame-step sensitive before relying on the threshold"
        );
    }
}

#[test]
fn every_scenario_fixture_mapping_names_a_golden_and_a_distinct_fixture() {
    let root = repository_root();
    for (scenario, fixture) in SCENARIO_FIXTURES {
        assert_ne!(scenario, fixture, "{scenario} maps to itself");
        assert!(
            root.join(GOLDEN_DIR).join(scenario).is_dir(),
            "{scenario} has no golden; drop it from SCENARIO_FIXTURES"
        );
        assert!(
            !root
                .join(FIXTURE_DIR)
                .join(format!("{scenario}.jsonld"))
                .exists(),
            "{scenario} has its own fixture; drop it from SCENARIO_FIXTURES"
        );
    }
}

#[test]
fn signals_reached_by_a_pi_with_a_moving_error_at_the_threshold_are_exactly_the_labelled_signals() {
    let required = survey().required_labels;
    let labelled = frame_rate_notes().into_keys().collect::<BTreeSet<_>>();
    assert_eq!(
        labelled, required,
        "frame_rate_dependence labels must be exactly the signals that an integrating PI with \
         an error that moves between frames and k*dt/Ti >= {FRAME_RATE_THRESHOLD} reaches"
    );
    let listed = OUTPUT_SIGNALS
        .iter()
        .map(|(scenario, _, signal)| (scenario.to_string(), signal.to_string()))
        .collect::<BTreeSet<_>>();
    assert_eq!(required, listed, "OUTPUT_SIGNALS lists no other signal");
}

#[test]
fn frame_rate_notes_state_their_ratio_and_disclaim_independence() {
    let loops = survey().loops;
    for ((scenario, signal), (note, source)) in frame_rate_notes() {
        let ratio = stated_ratio(loops[&scenario].ratio);
        assert!(
            note.contains(&ratio),
            "{scenario}/{signal} note must state {ratio}: {note}"
        );
        for class in &loops[&scenario].moving_error {
            assert!(
                note.contains(class.as_str()),
                "{scenario}/{signal} note must name {class}: {note}"
            );
        }
        assert!(
            source.contains("frame-rate dependent")
                && !source.contains("independent re-derivation"),
            "{scenario}/{signal} source must not claim an independent derivation: {source}"
        );
    }
}

#[test]
fn every_scenario_with_an_integrating_pi_says_that_the_engine_shares_its_listing() {
    let holding_a_pi = survey().loops.into_keys().collect::<BTreeSet<_>>();
    let root = repository_root().join(GOLDEN_DIR);
    let mut saying_so = BTreeSet::new();
    for entry in std::fs::read_dir(&root).expect("enumerate G36 goldens") {
        let dir = entry.expect("golden entry").path();
        if !dir.is_dir() {
            continue;
        }
        let scenario = dir.file_name().and_then(|name| name.to_str());
        let scenario = scenario.expect("scenario name").to_string();
        for entry in std::fs::read_dir(&dir).expect("enumerate golden dir") {
            let path = entry.expect("golden file").path();
            if !path.to_string_lossy().ends_with(".prov.json") {
                continue;
            }
            let record = read_json(&path);
            let source = record["source"].as_str().expect("source");
            assert_eq!(
                source.contains(SHARED_LISTING),
                holding_a_pi.contains(&scenario),
                "{}: {source}",
                path.display()
            );
            if source.contains(SHARED_LISTING) {
                assert!(source.contains("which the engine shares"), "{source}");
                saying_so.insert(scenario.clone());
            }
        }
    }
    assert_eq!(saying_so, holding_a_pi);
}

#[test]
fn labelled_integral_times_match_the_vendored_sources_and_cdl_defaults() {
    let root = repository_root();
    let g36 = root.join("third_party/modelica-buildings-cdl/Buildings/Controls/OBC/ASHRAE/G36");
    let labelled = frame_rate_notes()
        .into_keys()
        .map(|(scenario, _)| scenario)
        .collect::<BTreeSet<_>>();
    let explained = LABELLED_SOURCE_DECLARATIONS
        .iter()
        .map(|(scenario, _, _)| scenario.to_string())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        labelled, explained,
        "every labelled scenario needs its source declaration"
    );
    for (scenario, source, declarations) in LABELLED_SOURCE_DECLARATIONS {
        let text = normalized(&read_text(&g36.join(source)));
        for declaration in declarations {
            assert!(
                text.contains(declaration),
                "vendored {source} no longer contains `{declaration}`; revisit the \
                 {scenario} frame_rate_dependence notes"
            );
        }
    }

    // The fallbacks used for parameters a fixture leaves unset.
    for block in ["PID.mo", "PIDWithReset.mo"] {
        let text = normalized(&read_text(&root.join(CDL_REALS).join(block)));
        for declaration in [
            "controllerType = Buildings.Controls.OBC.CDL.Types.SimpleController.PI",
            "min=100*Constants.eps)=1 \"Gain of controller\"",
            "min=100*Constants.eps)=0.5",
        ] {
            assert!(
                text.contains(declaration),
                "vendored CDL {block} no longer declares `{declaration}`; update the defaults \
                 in this suite"
            );
        }
    }
}
