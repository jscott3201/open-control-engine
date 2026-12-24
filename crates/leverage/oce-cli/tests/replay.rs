//! The built binary against replay's four unchanged byte oracles and a JSON consumer.

#[path = "../../oce-replay/tests/support/controller.rs"]
mod controller;
#[path = "../../oce-replay/tests/support/fixtures.rs"]
mod fixtures;
#[path = "../../oce-replay/tests/support/scenarios.rs"]
mod scenarios;
mod support;

use std::fmt::Write;
use std::fs;

use serde_json::json;
use support::{case, oce, scratch};

const SUBJECT: &str = "../../oce-cxf/tests/fixtures/g36/generic_time_suppression.jsonld";
const CSV: &[u8] = b"time,TZon,TSet\n0,293,295\n5,294,295\n";

#[test]
fn a_maximum_length_input_keeps_its_full_path_in_the_replay_trace() {
    let dir = scratch(&format!("long-input-{}", std::process::id()));
    let file = dir.join("sensor.oce");
    let name = format!("{}Z", "a".repeat(127));
    let path = format!("urn:oce:author:sensor.{name}");
    let text = format!(
        "sequence sensor\nderived_from none\nin {name} : Real\nout y : Real\n\
         block magnitude = CDL.Reals.Abs\n{name} -> magnitude.u\nmagnitude.y -> y\n"
    );
    fs::write(&file, &text).unwrap();
    let subject = file.to_str().unwrap();
    let formatted = oce(&["fmt", "--check", subject], b"");
    assert_eq!(formatted.code, 0, "{}", formatted.transcript());
    let validation = oce(&["validate", subject], b"");
    assert_eq!(validation.code, 0, "{}", validation.transcript());
    let csv = format!("time,{name}\n0,-3\n5,2\n");
    let run = oce(&["replay", subject, "-"], csv.as_bytes());
    assert_eq!(run.code, 0, "{}", run.transcript());
    let trace = &run.report()["trace"];
    assert_eq!(trace["input_definitions"][0]["path"], path);
    assert_eq!(trace["outputs"][0]["values"], json!([3.0, 2.0]));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn authored_forms_and_library_fault_samples_are_consumable_by_tick() {
    let mut outputs = Vec::new();
    for subject in [
        "../oce-author/tests/fixtures/text/econ_enable.oce",
        "../oce-author/tests/fixtures/wire/econ_enable.json",
    ] {
        let run = oce(
            &["replay", subject, "-"],
            b"time,TOut,TOutCut\n0,285,290\n5,295,290\n",
        );
        assert_eq!(run.code, 0, "{}", run.transcript());
        outputs.push(run.report()["trace"]["outputs"].clone());
    }
    assert_eq!(outputs[0], outputs[1]);
    assert_eq!(outputs[0][0]["values"], json!([true, false]));
    let rule = "../../oce-api/tests/fixtures/library_rules/AHU-0016/graph.cxf.jsonld";
    let run = oce(
        &["replay", rule, "-"],
        b"time,Valve_Position_Command__Cooling_Valve,Valve_Position_Command__Heating_Valve\n0,0,0\n60,0,0\n",
    );
    assert_eq!(run.code, 0, "{}", run.transcript());
    let report = run.report();
    assert_eq!(
        report["content_id"],
        support::engine_id(&fs::read(rule).unwrap())
    );
    let trace = &report["trace"];
    assert_eq!(trace["times"], json!([0.0, 60.0]));
    assert_eq!(trace["status"], json!([0, 0]));
    let fault = &trace["outputs"][0];
    assert!(fault["path"].as_str().unwrap().ends_with(".yFault"));
    assert_eq!(fault["values"], json!([false, false]));
}

#[test]
fn a_closed_pipe_cannot_report_success_in_either_format() {
    for format in ["canonical", "json"] {
        let mut output = &mut [0u8; 5][..];
        let mut streams = oce_cli::Streams {
            stdin: &mut &CSV[..],
            stdout: &mut output,
            stderr: &mut Vec::new(),
            stderr_is_terminal: false,
        };
        assert_eq!(
            oce_cli::run(
                ["oce", "replay", SUBJECT, "-", "--format", format],
                &mut streams
            ),
            oce_cli::Exit::Error
        );
        assert!(output.is_empty());
    }
}

#[test]
fn reports_and_exit_status_are_pinned() {
    let args = ["replay", SUBJECT, "-", "--render", "always"];
    case("replay_success", 0, &args, CSV);
    case(
        "replay_refused",
        1,
        &args,
        b"time,TZon,TSet\n0,,295\n5,294,295\n",
    );
    case("replay_malformed", 2, &args, b"time,TZon,TSet\n0,bad,295\n");
}

fn golden(name: &str, subject: &str, options: &[&str], csv: &str, exit: i32) {
    let file = format!("../../oce-cxf/tests/fixtures/g36/{subject}.jsonld");
    let mut args = vec!["replay", &file, "-", "--format", "canonical"];
    args.extend_from_slice(options);
    let expected = fs::read(format!("../oce-replay/tests/fixtures/{name}.trace")).unwrap();
    for _ in 0..2 {
        let run = oce(&args, csv.as_bytes());
        assert_eq!(
            run.code,
            exit,
            "{name}: {}",
            String::from_utf8_lossy(&run.stdout)
        );
        assert!(run.stderr.is_empty());
        let first = run.stdout.iter().zip(&expected).position(|(a, b)| a != b);
        assert_eq!(first, None, "{name}: first differing byte");
        assert_eq!(run.stdout.len(), expected.len(), "{name}");
    }
}

#[test]
fn recorded_day_and_held_grid_match_the_columnar_controller() {
    let table = controller::reference();
    let mut csv = table.names.join(",");
    csv.push('\n');
    let flags: Vec<_> = controller::MAPPING
        .iter()
        .map(|(column, input, _)| format!("--map={input}={column}"))
        .collect();
    let options: Vec<_> = flags.iter().map(String::as_str).collect();
    for (i, row) in table.rows.iter().enumerate() {
        csv.push_str(
            &row.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(","),
        );
        csv.push('\n');
        if i == 120 {
            let mut grid = options.clone();
            grid.extend(["--grid-step", "5", "--missing", "hold:60"]);
            golden("controller_grid_hold", controller::FIXTURE, &grid, &csv, 0);
        }
    }
    golden(
        "controller_minute_day",
        controller::FIXTURE,
        &options,
        &csv,
        0,
    );
    let mut args = vec![
        "replay",
        "../../oce-cxf/tests/fixtures/g36/cooling_only_controller.jsonld",
        "-",
    ];
    args.extend(options);
    let trace = &oce(&args, csv.as_bytes()).report()["trace"];
    assert_eq!(trace["times"].as_array().unwrap().len(), 1441);
    assert!(!trace["diagnostics"].as_array().unwrap().is_empty());
}

#[test]
fn missing_samples_and_engine_refusals_match_every_status() {
    let mut csv = String::from("time,uOutDam_max,uOutDam_min,uRetDam_max,uRetDam_min,uTSup\n");
    for (row, (time, cells)) in scenarios::every_status_frames().iter().enumerate() {
        write!(csv, "{time}").unwrap();
        for (slot, value) in cells.iter().enumerate() {
            csv.push(',');
            if !scenarios::EVERY_STATUS_MISSING.contains(&(row, slot)) {
                write!(csv, "{}", value.as_real().unwrap()).unwrap();
            }
        }
        csv.push('\n');
    }
    let options = [
        "--retain-inputs",
        "--on-refusal",
        "continue",
        "--missing-for",
        "uOutDam_max=hold:30",
        "--missing-for",
        "uOutDam_min=skip",
        "--missing-for",
        "uTSup=fallback:0.5",
    ];
    golden(
        "every_status",
        scenarios::EVERY_STATUS_FIXTURE,
        &options,
        &csv,
        1,
    );
    let mut args = vec![
        "replay",
        "../../oce-cxf/tests/fixtures/g36/multizone_vav_economizer_modulations_reliefs.jsonld",
        "-",
    ];
    args.extend(options);
    let trace = &oce(&args, csv.as_bytes()).report()["trace"];
    let (_, oracle) = scenarios::every_status(|_| {}).run().unwrap();
    assert_eq!(trace["status"], json!(oracle.status()));
    assert_eq!(
        trace["substitution_mask"],
        json!(oracle.substitution_mask())
    );
    assert_eq!(
        trace["refusals"].as_array().unwrap().len(),
        oracle.refusals().len()
    );
    assert_eq!(trace["refusals"][1]["cause"], "engine");
}

#[test]
fn offset_instants_match_the_csv_oracle() {
    golden(
        "csv_instants",
        "generic_time_suppression",
        &[
            "--origin",
            "2026-11-08T00:00:00Z",
            "--time-column",
            "stamp",
            "--missing",
            "hold:10",
            "--retain-inputs",
        ],
        "stamp,TZon,TSet,comment\n\
2026-11-08T00:00:00Z,293.15,295.15,start\n\
2026-11-08T00:00:05Z,293.65,295.15,\n\
2026-11-07T19:00:10-05:00,,295.15,blank TZon is held\n\
2026-11-08T05:30:15+05:30,294.5,NA,NA TSet is held\n\
2026-11-08T00:00:20.5Z,295.25,295.15,fraction\n",
        0,
    );
}

#[test]
fn file_and_stdin_modes_snapshots_and_tick_identity() {
    let dir = scratch("replay");
    let path = dir.join("observations with spaces.csv");
    fs::write(&path, CSV).unwrap();
    let csv = path.to_str().unwrap();
    let subject = fs::read(SUBJECT).unwrap();
    let run = oce(
        &[
            "replay",
            "-",
            csv,
            "--from",
            "cxf",
            "--mode",
            "reference",
            "--snapshot-every",
            "2",
            "--snapshot-at",
            "0",
        ],
        &subject,
    );
    assert_eq!(run.code, 0, "{}", run.transcript());
    let report = run.report();
    assert_eq!(report["content_id"], support::engine_id(&subject));
    let t = &report["trace"];
    assert_eq!(t["execution_mode"], "reference");
    assert_eq!(t["times"], json!([0.0, 5.0]));
    assert_eq!(t["status"], json!([0, 0]));
    assert_eq!(t["snapshots"][0]["frame"], 0);
    assert_eq!(t["snapshots"][1]["frame"], 1);
    let checked = oce(&["replay", SUBJECT, csv], b"").report();
    assert_eq!(checked["trace"]["execution_mode"], "checked");
    assert_eq!(checked["trace"]["outputs"], t["outputs"]);
    assert!(!t["outputs"].as_array().unwrap().is_empty());
    for col in t["outputs"].as_array().unwrap() {
        assert_eq!(col["values"].as_array().unwrap().len(), 2);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn only_checked_execution_refuses_a_live_divide_by_zero() {
    let subject = "../../../tests/fixtures/checked_execution/divide_stage.jsonld";
    let csv = b"time,urn:seq#denominator,urn:seq#healthy,urn:seq#numerator\n0,0,true,1\n";
    let run = |mode: &str| oce(&["replay", subject, "-", "--mode", mode], csv);
    let checked = run("checked");
    assert_eq!(checked.code, 1);
    let trace = &checked.report()["trace"];
    assert_eq!(trace["status"], json!([4]));
    assert_eq!(
        trace["refusals"],
        json!([{"cause":"engine","frame":0,"tag":9}])
    );

    let reference = run("reference");
    assert_eq!(reference.code, 0);
    let trace = &reference.report()["trace"];
    assert_eq!(trace["status"], json!([0]));
    assert_eq!(trace["refusals"], json!([]));
    assert_eq!(trace["outputs"][0]["values"], json!([0]));
}

#[test]
fn a_negative_grid_start_is_a_tick_and_requires_a_step() {
    let csv = b"time,TZon,TSet\n-5,293,295\n0,294,295\n";
    let args = [
        "replay",
        SUBJECT,
        "-",
        "--grid-start",
        "-5",
        "--grid-step",
        "5",
    ];
    let run = oce(&args, csv);
    assert_eq!(run.code, 0);
    assert_eq!(run.report()["trace"]["times"], json!([-5.0, 0.0]));
    let missing_step = oce(&args[..5], csv);
    assert_eq!(missing_step.code, 2);
    assert!(missing_step.stdout.is_empty());
    assert!(String::from_utf8_lossy(&missing_step.stderr).contains("--grid-step"));
}

#[test]
fn invalid_run_options_precede_subject_and_csv_reads() {
    let dir = scratch("replay_unread");
    let path = dir.join("oversized.csv");
    fs::write(&path, CSV).unwrap();
    let oversized = path.to_str().unwrap();
    error(
        &["replay", SUBJECT, oversized, "--max-source-bytes", "1"],
        b"",
        "input-too-large",
    );
    for flags in [
        &["--grid-step", "0"][..],
        &["--grid-step", "-1"],
        &["--grid-step", "inf"],
        &["--grid-step", "NaN"],
        &["--grid-step", "5", "--grid-start", "inf"],
        &["--grid-step", "5", "--grid-start", "NaN"],
        &["--snapshot-every", "0"],
        &["--origin", "bad"],
    ] {
        for (subject, csv) in [
            (SUBJECT, oversized),
            (SUBJECT, "missing.csv"),
            ("missing.oce", oversized),
        ] {
            let mut args = vec!["replay", subject, csv, "--max-source-bytes", "1"];
            args.extend_from_slice(flags);
            let run = oce(&args, b"");
            assert_eq!(run.code, 2, "{args:?}");
            let report = run.report();
            assert_eq!(report.get("form"), Some(&serde_json::Value::Null));
            let refusal = &report["errors"][0];
            assert_eq!(refusal["code"], "replay-refused", "{args:?}: {report}");
            assert!(refusal.get("at").is_none());
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn no_data_is_not_a_success_and_nan_is_missing_even_when_infinity_is_admitted() {
    let run = oce(&["replay", SUBJECT, "-"], b"time,TZon,TSet\n");
    assert_eq!(run.code, 1);
    assert_eq!(run.report()["trace"]["times"], json!([]));
    for policy in ["refuse", "admit"] {
        let args = [
            "replay",
            SUBJECT,
            "-",
            "--mode",
            "reference",
            "--non-finite",
            policy,
            "--retain-inputs",
        ];
        let nan = oce(&args, b"time,TZon,TSet\n0,NaN,295\n");
        assert_eq!(nan.code, 1);
        assert_eq!(nan.report()["trace"]["status"], json!([3]));
        let inf = oce(&args, b"time,TZon,TSet\n0,inf,295\n");
        assert_eq!(inf.code, if policy == "refuse" { 1 } else { 0 });
        let t = &inf.report()["trace"];
        assert_eq!(t["non_finite"], policy);
        assert_eq!(
            t["status"],
            if policy == "refuse" {
                json!([4])
            } else {
                json!([0])
            }
        );
        if policy == "admit" {
            assert_eq!(t["inputs"][1]["values"][0], "0x7ff0000000000000");
        }
    }
}

fn error(args: &[&str], bytes: &[u8], code: &str) {
    let run = oce(args, bytes);
    assert_eq!(run.code, 2, "{}", run.transcript());
    assert_eq!(
        run.report()["errors"][0]["code"],
        code,
        "{}",
        run.transcript()
    );
    assert!(run.report().get("trace").is_none());
}

#[test]
fn a_snapshot_heavy_json_report_is_rejected_before_stdout() {
    let mut csv = String::from("time,TZon,TSet\n");
    for i in 0..6000 {
        writeln!(csv, "{i},293,295").unwrap();
    }
    error(
        &["replay", SUBJECT, "-", "--snapshot-every", "1"],
        csv.as_bytes(),
        "report-too-large",
    );
}

#[cfg(unix)]
#[test]
fn direct_csv_paths_follow_links_but_never_read_a_fifo() {
    use std::os::unix::fs::symlink;
    let dir = scratch("replay_paths");
    fs::write(dir.join("input.csv"), CSV).unwrap();
    let link = dir.join("link.csv");
    symlink("input.csv", &link).unwrap();
    let args = ["replay", SUBJECT, link.to_str().unwrap()];
    assert_eq!(oce(&args, b"").code, 0);
    fs::remove_file(dir.join("input.csv")).unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(dir.join("input.csv"))
            .status()
            .unwrap()
            .success()
    );
    error(&args, b"", "not-a-file");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn malformed_sources_options_and_limits_never_print_a_partial_trace() {
    error(&["replay", "-", "-"], b"", "stdin-twice");
    error(&["replay", "-", "input.csv"], b"", "missing-from");
    error(&["replay", "model.other", "-"], b"", "unknown-form");
    error(
        &["replay", "-", "input.csv", "--from", "cxf"],
        b"{}",
        "not-loadable",
    );
    error(
        &["replay", "tests/fixtures/inputs/stage_one.oce", "-"],
        b"",
        "not-loadable",
    );
    error(&["replay", SUBJECT, "-"], b"", "replay-refused");
    error(&["replay", SUBJECT, "."], b"", "not-a-file");
    error(&["replay", SUBJECT, "missing.csv"], b"", "not-found");
    let size = CSV.len().to_string();
    let exact = ["replay", SUBJECT, "-", "--max-source-bytes", &size];
    assert_eq!(oce(&exact, CSV).code, 0);
    error(&exact, &[CSV, b"x"].concat(), "input-too-large");
    for (flag, value) in [
        ("--max-rows", "1"),
        ("--max-frames", "1"),
        ("--max-cell-bytes", "3"),
        ("--max-columns", "2"),
        ("--max-trace-bytes", "1"),
        ("--max-source-bytes", "1073741825"),
        ("--snapshot-every", "0"),
        ("--grid-step", "0"),
        ("--origin", "bad"),
        ("--map", "unknown=X"),
        ("--map", "TZon=time"),
        ("--missing", "hold:NaN"),
        ("--missing-for", "TZon=fallback:bad"),
    ] {
        error(
            &["replay", SUBJECT, "-", "--format", "canonical", flag, value],
            CSV,
            "replay-refused",
        );
    }
    let dup = b"time,TZon,TSet\n0,293,295\n0,294,295\n";
    error(&["replay", SUBJECT, "-"], dup, "replay-refused");
    assert_eq!(
        oce(&["replay", SUBJECT, "-", "--duplicate-time", "allow"], dup).code,
        0
    );
    let dir = scratch("replay_limit");
    let path = dir.join("large.csv");
    fs::File::create(&path)
        .unwrap()
        .set_len((1 << 30) + 1)
        .unwrap();
    error(
        &["replay", SUBJECT, path.to_str().unwrap()],
        b"",
        "input-too-large",
    );
    fs::remove_dir_all(dir).unwrap();
}
