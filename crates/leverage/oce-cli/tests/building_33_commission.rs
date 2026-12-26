//! The Building 33 worked example through the built `oce` binary (issue #755): one day of the
//! six vendored LBNL Building 33 trends against `CoolingCoilValve` **authored from the vendored
//! model, not vendored** (`oce-verify`'s `tests/fixtures/commissioning/building33/`). The
//! verdict is about that transcription, not about upstream's translation, which does not load
//! (issue #760).
//!
//! - **Provenance**: the checked-in CXF is what `oce emit` writes for the authored text, byte for
//!   byte, and the text is already in `oce fmt`'s canonical form.
//! - **Oracle**: stdout of `oce verify --commission spec.json --data trended` is `oce-verify`'s
//!   golden receipt byte for byte; with `--out --bounds`, the five curve files the verb writes are
//!   the library's curves byte for byte, which `oce-verify` holds to its port of pyfunnel. The
//!   trend's file is the one the pinned pyfunnel wrote for the Building 33 day of the funnel
//!   differential; the engine's was recorded there before issue #1214.
//! - **Transcript**: the run's exit status, stdout and stderr, regenerated with `OCE_BLESS_CLI=1`.

mod support;

use std::fs;

use oce_verify::{CommissionOptions, CommissioningSpec, SpecInputs, SpecLimits};
use support::building33::{TREND_FILES, building_33_layout, example_file, trend, verify_fixture};
use support::{case_in, oce_in, scratch};

const DAY: [&str; 5] = ["verify", "--commission", "spec.json", "--data", "trended"];

#[test]
fn the_checked_in_cxf_is_what_oce_emit_writes_for_the_authored_text() {
    let dir = scratch("building_33_emit");
    fs::write(
        dir.join("cooling_coil_valve.oce"),
        example_file("cooling_coil_valve.oce"),
    )
    .expect("the authored text");
    let emitted = oce_in(&dir, &["emit", "cooling_coil_valve.oce"], b"");
    assert_eq!(emitted.code, 0, "{}", emitted.transcript());
    assert!(
        emitted.stdout == example_file("cooling_coil_valve.cxf.json"),
        "the checked-in CXF is not `oce emit`'s output; re-emit it from the .oce"
    );
    let formatted = oce_in(&dir, &["fmt", "cooling_coil_valve.oce"], b"");
    assert_eq!(formatted.code, 0, "{}", formatted.transcript());
    assert!(
        formatted.stdout == example_file("cooling_coil_valve.oce"),
        "the authored text is in canonical form"
    );
}

#[test]
fn the_day_prints_the_librarys_golden_receipt_and_exits_1_for_its_fail() {
    let dir = building_33_layout("building_33_day");
    case_in(&dir, "verify_commission_building_33_day", 1, &DAY);
    let run = oce_in(&dir, &DAY, b"");
    assert!(
        run.stdout == verify_fixture("commissioning/building33/receipts/day.receipt.json"),
        "stdout is not the library's golden receipt\n{}",
        run.stdout_text()
    );
    assert!(run.stderr.is_empty(), "{}", run.transcript());
}

#[test]
fn the_curve_files_of_the_day_are_the_library_s_curves_byte_for_byte() {
    let dir = building_33_layout("building_33_out");
    fs::create_dir(dir.join("out")).expect("out/");
    let mut args = DAY.to_vec();
    args.extend(["--out", "out", "--bounds"]);
    let run = oce_in(&dir, &args, b"");
    assert_eq!(run.code, 1, "{}", run.transcript());
    assert!(
        fs::read(dir.join("out/receipt.json")).expect("the receipt")
            == verify_fixture("commissioning/building33/receipts/day.receipt.json")
    );

    let spec =
        CommissioningSpec::from_json_bytes(&example_file("spec.json"), &SpecLimits::default())
            .expect("the spec loads");
    let mut files = vec![(
        "b33-points.json".to_owned(),
        example_file("b33-points.json"),
    )];
    files.extend(TREND_FILES.map(|name| (format!("data/{name}"), trend(name))));
    let inputs = SpecInputs {
        cxf: example_file("cooling_coil_valve.cxf.json"),
        files,
    };
    let mut options = CommissionOptions::default();
    options.bounds = true;
    let library = oce_verify::run_commissioning(&spec, 0, &inputs, &options).expect("the day runs");
    let curves = &library.curves[0];
    let bounds = curves.bounds.as_ref().expect("an envelope was built");
    let written = |file: &str| {
        fs::read_to_string(dir.join("out/outputs/0").join(file)).expect("a curve file")
    };
    for (file, curve) in [
        ("reference.csv", &bounds.reference),
        ("test.csv", &bounds.test),
        ("lowerBound.csv", &bounds.lower),
        ("upperBound.csv", &bounds.upper),
        ("errors.csv", &curves.errors),
    ] {
        assert!(written(file) == curve.to_csv(), "{file}: not the library's");
    }
    let recorded = verify_fixture("funnel/expected/building_33_day/test.csv");
    assert!(
        written("test.csv").into_bytes() == recorded,
        "test.csv: not pyfunnel's bytes"
    );
}
