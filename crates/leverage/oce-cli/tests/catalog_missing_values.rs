//! `oce catalog` of a class whose required values are missing (issue #534): the ports it shows, the
//! values it names, and the refusals that keep the report.

mod support;

use oce_api::{class_metadata, class_ports};
use support::{TIMETABLES, case, describe, describe_timetable, oce};

/// The classes whose ports depend on a required value, in catalog order.
const PORTS_DEPEND_ON_A_VALUE: [&str; 8] = [
    "CDL.Reals.Sources.TimeTable",
    "CDL.Reals.MatrixMax",
    "CDL.Reals.MatrixMin",
    "CDL.Logical.Sources.TimeTable",
    "CDL.Integers.Sources.TimeTable",
    "CDL.Routing.BooleanVectorFilter",
    "CDL.Routing.IntegerVectorFilter",
    "CDL.Routing.RealVectorFilter",
];

#[test]
fn a_class_without_its_values_is_listed_with_what_is_missing() {
    case(
        "catalog_missing_values",
        1,
        &["catalog", "CDL.Reals.Limiter"],
        b"",
    );
    // One of two values given, and ports that depend on the other.
    let filter = ["catalog", "CDL.Routing.RealVectorFilter"];
    let args = [&filter[..], &["--param", "nin=3"]].concat();
    case("catalog_missing_values_ports_unknown", 1, &args, b"");
}

#[test]
fn a_given_value_is_not_named_as_missing() {
    let limiter = |params: &[&str]| {
        let run = oce(&[&["catalog", "CDL.Reals.Limiter"], params].concat(), b"");
        let named: Vec<String> = run
            .stdout_text()
            .lines()
            .filter(|line| line.starts_with("  --param "))
            .map(str::to_owned)
            .collect();
        (run.code, named)
    };
    let (lower, upper) = ("  --param uMin=VALUE (Real)", "  --param uMax=VALUE (Real)");
    assert_eq!(limiter(&[]), (1, vec![lower.into(), upper.into()]));
    assert_eq!(limiter(&["--param", "uMin=0"]), (1, vec![upper.into()]));
    assert_eq!(limiter(&["--param", "uMax=0"]), (1, vec![lower.into()]));
    let both = ["--param", "uMin=0", "--param", "uMax=1"];
    assert_eq!(limiter(&both), (0, vec![]));
    // An element given is its array given: the listing names the period alone.
    let cells = ["--param", "table_1_1=0", "--param", "table_1_2=1"];
    let run = oce(&[&["catalog", TIMETABLES[1]], &cells[..]].concat(), b"");
    assert_eq!(run.code, 1);
    let start =
        "\n\nmissing (required, no default):\n  --param period=VALUE (Real)\n\nparameters:\n";
    assert!(run.stdout_text().contains(start), "{}", run.stdout_text());
    // One cell counts as a table: the engine says which other cells it needs.
    let table = ["catalog", TIMETABLES[0], "--param", "table_1_1=0"];
    let run = oce(&table, b"");
    assert_eq!(run.code, 1);
    assert_eq!(
        run.report()["findings"][0]["code"],
        "parameter-out-of-range"
    );
}

#[test]
fn the_rendering_says_that_a_value_is_missing_and_not_that_one_is_refused() {
    let rendered = |params: &[&str]| {
        let args = ["catalog", "CDL.Integers.Stage", "--render", "always"];
        let run = oce(&[&args[..], params].concat(), b"");
        assert_eq!(run.code, 1);
        String::from_utf8(run.stderr).expect("UTF-8")
    };
    let missing = "a required value is missing\n";
    let refused = "ports do not resolve at this parameter table\n";
    let text = rendered(&[]);
    assert!(text.ends_with(missing), "{text}");
    let text = rendered(&["--param", "n=0"]);
    assert!(text.ends_with(refused), "{text}");
}

/// The class list has no exit status and no finding for one class, so this is how its reader tells
/// a class that needs values, whatever its ports are (the migration step of issue #534).
#[test]
fn a_class_of_the_list_needs_values_exactly_when_a_default_is_required() {
    let run = oce(&["catalog", "--json"], b"");
    assert_eq!(run.code, 0);
    let report = run.report();
    assert_eq!(report["findings"], serde_json::json!([]));
    let (mut needing, mut complete) = (0, 0);
    for class in report["classes"].as_array().expect("classes") {
        let path = class["class_path"].as_str().expect("a path");
        let needs = class["parameters"]
            .as_array()
            .expect("parameters")
            .iter()
            .any(|parameter| parameter["default"]["kind"] == "required");
        assert_eq!(needs, class_ports(path, &[]).is_err(), "{path}");
        if needs { needing += 1 } else { complete += 1 }
    }
    assert_eq!((needing, complete), (39, 97));
}

/// A refused value is the answer, whatever is missing beside it: no listing, no ports.
#[test]
fn a_refused_value_keeps_the_report_when_another_is_missing() {
    // Ports that depend on a value, and ports that do not.
    for (class, param) in [
        ("CDL.Routing.RealVectorFilter", "nin=-1"),
        ("CDL.Integers.Stage", "n=0"),
    ] {
        for json in [&[][..], &["--json"][..]] {
            let args = [&["catalog", class, "--param", param][..], json].concat();
            let run = oce(&args, b"");
            assert_eq!(run.code, 1, "{class}");
            let report = run.report();
            let codes: Vec<&str> = report["findings"]
                .as_array()
                .expect("findings")
                .iter()
                .map(|finding| finding["code"].as_str().expect("a code"))
                .collect();
            assert!(codes.contains(&"missing-required-parameter"), "{codes:?}");
            assert!(codes.contains(&"parameter-out-of-range"), "{codes:?}");
            assert!(report["class"]["inputs"].is_null(), "{class}");
            assert!(report["class"]["outputs"].is_null(), "{class}");
        }
    }
}

#[test]
fn the_class_list_has_every_port_that_no_value_changes() {
    let report = oce(&["catalog", "--json"], b"").report();
    let classes = report["classes"].as_array().expect("classes");
    let (mut unknown, mut shown_without_a_value, mut ports) = (Vec::new(), 0, 0);
    for (class, meta) in classes.iter().zip(class_metadata()) {
        let path = meta.class_path;
        assert_eq!(class["class_path"], path);
        assert_eq!(class["inputs"].is_null(), class["outputs"].is_null());
        // The list and the class alone, both without a value, agree.
        let alone = oce(&["catalog", path, "--json"], b"").report()["class"].clone();
        assert_eq!(&alone, class, "{path}");
        if class["inputs"].is_null() {
            unknown.push(path);
            continue;
        }
        if class_ports(path, &[]).is_ok() {
            continue;
        }
        // The oracle: the ports the engine resolves once the values are given.
        shown_without_a_value += 1;
        let given = describe(meta, true).report()["class"].clone();
        for side in ["inputs", "outputs"] {
            assert!(given[side].is_array(), "{path}");
            assert_eq!(class[side], given[side], "{path} {side}");
            ports += class[side].as_array().map_or(0, Vec::len);
        }
    }
    assert_eq!(unknown, PORTS_DEPEND_ON_A_VALUE);
    assert_eq!(shown_without_a_value, 31);
    assert!(ports > 31, "only {ports} ports were compared");
}

/// The eight are right to stay unknown: two tables of each give two sets of ports.
#[test]
fn the_ports_left_unknown_differ_from_table_to_table() {
    let ports = |class: &str, params: &str| {
        let mut args = vec!["catalog", class, "--json"];
        for param in params.split_whitespace() {
            args.extend(["--param", param]);
        }
        let run = oce(&args, b"");
        assert_eq!(run.code, 0, "{class} {params}\n{}", run.transcript());
        let class = run.report()["class"].clone();
        (class["inputs"].clone(), class["outputs"].clone())
    };
    for path in PORTS_DEPEND_ON_A_VALUE {
        let (one, other) = if TIMETABLES.contains(&path) {
            assert_eq!(describe_timetable(path, true).code, 0);
            let period = if path == TIMETABLES[0] {
                ""
            } else {
                "period=4 "
            };
            (
                format!("{period}table_1_1=0 table_1_2=1"),
                format!("{period}table_1_1=0 table_1_2=1 table_1_3=1"),
            )
        } else if path.contains("Matrix") {
            ("nRow=1 nCol=1".into(), "nRow=2 nCol=2".into())
        } else {
            ("nin=1 nout=1".into(), "nin=2 nout=2".into())
        };
        assert_ne!(ports(path, &one), ports(path, &other), "{path}");
    }
}
