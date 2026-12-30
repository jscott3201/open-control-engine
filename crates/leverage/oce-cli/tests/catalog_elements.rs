//! The `elements` lines of `oce catalog` against the engine (issue #534): each line is what a load
//! does, on both sides of it.
//!
//! The lines are rendered from the catalog's rules, so a test of their text alone would hold the
//! tool to itself. Here each line has a parameter table that breaks it and nothing else, which the
//! engine refuses, and the same table put right, which resolves.

mod support;

use std::collections::BTreeSet;

use serde_json::Value;
use support::{Run, case, oce};

const REAL_TABLE: &str = "CDL.Reals.Sources.TimeTable";
const INTEGER_TABLE: &str = "CDL.Integers.Sources.TimeTable";
const BOOLEAN_TABLE: &str = "CDL.Logical.Sources.TimeTable";
const GAIN: &str = "CDL.Reals.MatrixGain";

fn catalog(class: &str, params: &str) -> Run {
    let mut args = vec!["catalog", class, "--json"];
    for param in params.split_whitespace() {
        args.extend(["--param", param]);
    }
    oce(&args, b"")
}

/// Every `(class, parameter, line)` the class list carries.
fn listed() -> Vec<(String, String, String)> {
    let report = oce(&["catalog", "--json"], b"").report();
    let mut rows = Vec::new();
    for class in report["classes"].as_array().expect("classes") {
        for parameter in class["parameters"].as_array().expect("parameters") {
            for line in parameter["elements"].as_array().expect("elements") {
                let text = |value: &Value| value.as_str().expect("a string").to_owned();
                rows.push((
                    text(&class["class_path"]),
                    text(&parameter["name"]),
                    text(line),
                ));
            }
        }
    }
    rows
}

/// One line of one class: the parameters it is listed for, a table it refuses and one it allows.
struct Proof {
    class: &'static str,
    listed_for: &'static [&'static str],
    line: &'static str,
    refused: &'static str,
    allowed: &'static str,
}

fn proofs() -> Vec<Proof> {
    const TABLE: &str = "table_<row>_<col>";
    const SHAPE: &str = "the largest <row> and <col> given set the shape of table, and every cell \
                         of it is given, in at least 2 columns, at most 1048576";
    const TIMES: &str = "table_<row>_1 is the time and never decreases from row to row";
    let mut proofs = Vec::new();
    for class in ["CDL.Reals.MultiSum", "CDL.Integers.MultiSum"] {
        proofs.push(Proof {
            class,
            listed_for: &["nin", "k_<i>"],
            line: "k_<i> has <i> from 1 to nin",
            refused: "nin=2 k_3=1",
            allowed: "nin=3 k_3=1",
        });
    }
    for class in [
        "CDL.Routing.RealVectorFilter",
        "CDL.Routing.IntegerVectorFilter",
        "CDL.Routing.BooleanVectorFilter",
    ] {
        proofs.push(Proof {
            class,
            listed_for: &["nin", "msk_<i>"],
            line: "msk_<i> has <i> from 1 to nin",
            refused: "nin=2 nout=2 msk_3=true",
            allowed: "nin=3 nout=3 msk_3=true",
        });
    }
    for class in [
        "CDL.Routing.RealExtractSignal",
        "CDL.Routing.IntegerExtractSignal",
        "CDL.Routing.BooleanExtractSignal",
    ] {
        proofs.push(Proof {
            class,
            listed_for: &["nout", "extract_<i>"],
            line: "extract_<i> has <i> from 1 to nout",
            refused: "nin=2 nout=1 extract_2=1",
            allowed: "nin=2 nout=2 extract_2=1",
        });
        proofs.push(Proof {
            class,
            listed_for: &["nin"],
            line: "1 <= extract_<i> <= nin",
            refused: "nin=2 nout=1 extract_1=3",
            allowed: "nin=3 nout=1 extract_1=3",
        });
    }
    proofs.push(Proof {
        class: GAIN,
        listed_for: &["K_<row>_<col>"],
        line: "the largest <row> and <col> given set the shape of K, and every cell of it is \
               given, at most 1048576",
        refused: "K_1_1=1 K_1_2=1 K_2_1=1",
        allowed: "K_1_1=1 K_1_2=1 K_2_1=1 K_2_2=1",
    });
    for class in [REAL_TABLE, INTEGER_TABLE, BOOLEAN_TABLE] {
        // The Real source has no `period`; the others need one.
        let of = |real, step| if class == REAL_TABLE { real } else { step };
        proofs.push(Proof {
            class,
            listed_for: &[TABLE],
            line: SHAPE,
            refused: of(
                "table_1_1=0 table_1_2=1 table_2_1=2",
                "period=4 table_1_1=0 table_1_2=1 table_2_1=2",
            ),
            allowed: of(
                "table_1_1=0 table_1_2=1 table_2_1=2 table_2_2=1",
                "period=4 table_1_1=0 table_1_2=1 table_2_1=2 table_2_2=1",
            ),
        });
        proofs.push(Proof {
            class,
            listed_for: &[TABLE],
            line: TIMES,
            refused: of(
                "table_1_1=0 table_1_2=1 table_2_1=2 table_2_2=1 table_3_1=1 table_3_2=1",
                "period=4 table_1_1=0 table_1_2=1 table_2_1=2 table_2_2=1 table_3_1=1 table_3_2=1",
            ),
            // Two rows of one time are a step, which is allowed.
            allowed: of(
                "table_1_1=0 table_1_2=1 table_2_1=2 table_2_2=1 table_3_1=2 table_3_2=1",
                "period=4 table_1_1=0 table_1_2=1 table_2_1=2 table_2_2=1 table_3_1=2 table_3_2=1",
            ),
        });
    }
    proofs.push(Proof {
        class: REAL_TABLE,
        listed_for: &["extrapolation", TABLE],
        line: "the last table_<row>_1 > table_1_1 if extrapolation is Periodic and table has more \
               than one row",
        refused: "table_1_1=1 table_1_2=1 table_2_1=1 table_2_2=2",
        allowed: "table_1_1=1 table_1_2=1 table_2_1=1 table_2_2=2 extrapolation=LastTwoPoints",
    });
    for (class, outputs, bad) in [
        (
            INTEGER_TABLE,
            "the cells of column 2 and up are whole numbers",
            "period=4 table_1_1=0 table_1_2=1.5",
        ),
        (
            BOOLEAN_TABLE,
            "the cells of column 2 and up are 0 or 1",
            "period=4 table_1_1=0 table_1_2=2",
        ),
    ] {
        proofs.push(Proof {
            class,
            listed_for: &[TABLE],
            line: "table_1_1 == 0",
            refused: "period=4 table_1_1=1 table_1_2=1",
            allowed: "period=4 table_1_1=0 table_1_2=1",
        });
        proofs.push(Proof {
            class,
            listed_for: &["timeScale", "period", TABLE],
            line: "the last table_<row>_1 * timeScale < period",
            refused: "period=4 timeScale=2 table_1_1=0 table_1_2=1 table_2_1=2 table_2_2=1",
            allowed: "period=5 timeScale=2 table_1_1=0 table_1_2=1 table_2_1=2 table_2_2=1",
        });
        proofs.push(Proof {
            class,
            listed_for: &[TABLE],
            line: outputs,
            refused: bad,
            allowed: "period=4 table_1_1=0 table_1_2=1",
        });
    }
    proofs.push(Proof {
        class: INTEGER_TABLE,
        listed_for: &[TABLE],
        line: "the cells of column 2 and up are from -9007199254740992 to 9007199254740992",
        refused: "period=4 table_1_1=0 table_1_2=-9007199254740994.0",
        allowed: "period=4 table_1_1=0 table_1_2=-9007199254740992.0",
    });
    proofs
}

#[test]
fn every_elements_line_is_a_refusal_of_the_engine() {
    let mut proved = BTreeSet::new();
    for proof in proofs() {
        let (class, line) = (proof.class, proof.line);
        let refused = catalog(class, proof.refused);
        assert_eq!(refused.code, 1, "{class}: {line}\n{}", refused.transcript());
        let report = refused.report();
        let findings = report["findings"].as_array().expect("findings");
        // One finding, so nothing but the line's own constraint is broken.
        assert_eq!(findings.len(), 1, "{class}: {line}\n{report}");
        assert_eq!(findings[0]["code"], "parameter-out-of-range", "{class}");
        let allowed = catalog(class, proof.allowed);
        assert_eq!(allowed.code, 0, "{class}: {line}\n{}", allowed.transcript());
        for parameter in proof.listed_for {
            proved.insert((class.to_owned(), (*parameter).to_owned(), line.to_owned()));
        }
    }
    // Every line the tool prints is proved here, for exactly the parameters that carry it.
    let listed = listed();
    let rows: BTreeSet<_> = listed.iter().cloned().collect();
    assert_eq!(rows.len(), listed.len(), "a line is printed twice");
    assert_eq!(rows, proved);
}

#[test]
fn the_cell_bound_and_the_column_floor_are_the_engines() {
    let detail = |class, params| {
        let run = catalog(class, params);
        assert_eq!(run.code, 1, "{params}");
        run.report()["findings"][0]["detail"]
            .as_str()
            .expect("a detail")
            .to_owned()
    };
    // At the bound the engine goes on to look for the cells; one row or column more and it stops at
    // the bound.
    for (class, within, past) in [
        (GAIN, "K_1_1048576=1", "K_1_1048577=1"),
        (REAL_TABLE, "table_524288_2=1", "table_524289_2=1"),
    ] {
        let within = detail(class, within);
        assert!(!within.contains("maximum"), "{within}");
        let past = detail(class, past);
        assert!(
            past.contains("maximum flattened cell count 1048576"),
            "{past}"
        );
    }
    let one_column = detail(REAL_TABLE, "table_1_1=0 table_2_1=1");
    assert!(one_column.contains("at least"), "{one_column}");
}

#[test]
fn catalog_describes_the_shape_of_arrays_and_tables() {
    let table = ["catalog", INTEGER_TABLE, "--param", "period=4"];
    let cells = ["--param", "table_1_1=0", "--param", "table_1_2=1"];
    let args = [&table[..], &cells[..]].concat();
    case("catalog_time_table", 0, &args, b"");
    case(
        "catalog_extract_signal_json",
        0,
        &["catalog", "CDL.Routing.RealExtractSignal", "--json"],
        b"",
    );
    case("catalog_matrix_gain", 0, &["catalog", GAIN], b"");
}
