//! Every registry class's [`Block::feedthrough_inputs`] names exactly the inputs its own
//! [`Block::feeds_through`] does (issue #1208).
//!
//! `oce-graph`'s continuous-loop search, and BUILD for an algebraic block, read the description
//! instead of asking every `(input, output)` pair. In the search, a description that listed one
//! input too few would hide a loop and one too many would refuse a model that has none. Each class is checked at its defaults; every
//! class whose port count a parameter sets is also checked across widths and selector, mask and
//! axis values, including out-of-range selectors and widths of zero. Those classes never answer
//! [`FeedthroughInputs::Scan`], and at their widest their descriptions list at most one input
//! per input and output, which is what keeps the search linear on a wide block. A probe built
//! from each class's own structural, matrix and time-table rules finds every class whose port
//! count a parameter moves, whatever its name, and holds that none of them answers `Scan`, and that
//! none has both a state and an input: BUILD asks a stateful block about every pair, and the blob
//! decoder's schedule check about each output for each connection into it (issue #1222). The hostile parameter fuzz
//! (`hostile_parameters.rs`) checks the same agreement on random tables.

use std::collections::BTreeSet;
use std::sync::Arc;

use oce_blocks::{
    Block, BlockKind, FeedthroughInputs, MAX_RESOLVED_PORT_WIDTH, ParamRule, catalog, lookup,
};
use oce_model::{ParamTable, Value};

fn table(params: &[(String, Value)]) -> ParamTable {
    ParamTable {
        values: params
            .iter()
            .map(|(name, value)| (Arc::from(name.as_str()), value.clone()))
            .collect(),
    }
}

fn make(class: &str, params: &[(String, Value)]) -> Box<dyn Block> {
    (lookup(class)
        .unwrap_or_else(|| panic!("{class} is registered"))
        .make)(&table(params))
}

/// The description of every output of `block` lists exactly the inputs `feeds_through` names, a
/// [`FeedthroughInputs::Strided`] one no input past the block's. Returns how many outputs
/// answered [`FeedthroughInputs::Scan`].
fn agrees(class: &str, block: &dyn Block, label: &str) -> usize {
    let signature = block.resolved_signature();
    let (inputs, outputs) = (signature.inputs.len(), signature.outputs.len());
    let mut scans = 0;
    for out in 0..outputs {
        let described = block.feedthrough_inputs(out);
        let listed: Vec<usize> = described.listed(block, out, inputs).collect();
        let expected: Vec<usize> = (0..inputs)
            .filter(|&i| block.feeds_through(i, out))
            .collect();
        assert_eq!(
            listed, expected,
            "{class} {label}: output {out}, {described:?}"
        );
        match described {
            FeedthroughInputs::Strided { step, count, .. } => {
                assert_eq!(
                    listed.len(),
                    count,
                    "{class} {label}: lists past its inputs"
                );
                assert!(count < 2 || step > 0, "{class} {label}: a zero step");
            }
            FeedthroughInputs::Scan => scans += 1,
            _ => {}
        }
    }
    scans
}

fn int(name: &str, value: i64) -> (String, Value) {
    (name.to_owned(), Value::Integer(value))
}

fn flag(name: &str, value: bool) -> (String, Value) {
    (name.to_owned(), Value::Boolean(value))
}

/// `base_1 … base_n` bound to `values`.
fn elements(base: &str, values: &[Value]) -> Vec<(String, Value)> {
    values
        .iter()
        .enumerate()
        .map(|(i, value)| (format!("{base}_{}", i + 1), value.clone()))
        .collect()
}

/// Parameter tables that move each width-driven class's ports and wiring, by class family.
fn tables(class: &str) -> Vec<Vec<(String, Value)>> {
    let widths = [0, 1, 3, 5];
    let suffix = class.rsplit('.').next().unwrap_or(class);
    let mut out = Vec::new();
    match suffix {
        s if s.ends_with("ExtractSignal") => {
            for nin in widths {
                for nout in widths {
                    out.push(vec![int("nin", nin), int("nout", nout)]);
                    // Every output from the last input; selectors past either end; repeats.
                    let last: Vec<Value> = (0..nout).map(|_| Value::Integer(nin)).collect();
                    let wild: Vec<Value> = (0..nout)
                        .map(|k| Value::Integer([0, nin + 1, 1, nin, -1][k as usize % 5]))
                        .collect();
                    for selectors in [last, wild] {
                        let mut params = vec![int("nin", nin), int("nout", nout)];
                        params.extend(elements("extract", &selectors));
                        out.push(params);
                    }
                }
            }
        }
        s if s.ends_with("VectorFilter") => {
            for nin in widths {
                for nout in widths {
                    out.push(vec![int("nin", nin), int("nout", nout)]);
                    for pattern in [
                        [true, false, true],
                        [false, false, false],
                        [false, true, true],
                    ] {
                        let mask: Vec<Value> = (0..nin)
                            .map(|k| Value::Boolean(pattern[k as usize % 3]))
                            .collect();
                        let mut params = vec![int("nin", nin), int("nout", nout)];
                        params.extend(elements("msk", &mask));
                        out.push(params);
                    }
                }
            }
        }
        s if s.ends_with("VectorReplicator") => {
            for nin in widths {
                for nout in widths {
                    out.push(vec![int("nin", nin), int("nout", nout)]);
                }
            }
        }
        s if s.ends_with("ScalarReplicator") => {
            out.extend(widths.map(|nout| vec![int("nout", nout)]));
        }
        "MatrixMax" | "MatrixMin" => {
            let axis = if suffix == "MatrixMax" {
                "rowMax"
            } else {
                "rowMin"
            };
            for (rows, cols) in [(0, 3), (1, 1), (2, 3), (3, 2), (4, 1), (1, 4)] {
                for by_row in [true, false] {
                    out.push(vec![
                        int("nRow", rows),
                        int("nCol", cols),
                        flag(axis, by_row),
                    ]);
                }
            }
        }
        "MatrixGain" => {
            for (rows, cols) in [(1, 1), (2, 3), (3, 1), (1, 4)] {
                out.push(vec![(format!("K_{rows}_{cols}"), Value::Real(2.0))]);
            }
        }
        "Sort" => {
            for nin in widths {
                for ascending in [true, false] {
                    out.push(vec![int("nin", nin), flag("ascending", ascending)]);
                }
            }
        }
        _ if suffix.starts_with("Multi") || suffix.ends_with("Extractor") => {
            out.extend(widths.map(|nin| vec![int("nin", nin)]));
        }
        _ if suffix == "TimeTable" => {
            // Columns set the output count; there is no input to list.
            for columns in [1, 3] {
                let mut params = vec![];
                for row in 1..=2 {
                    for col in 1..=columns + 1 {
                        params.push((format!("table_{row}_{col}"), Value::Real(f64::from(row))));
                    }
                }
                out.push(params);
            }
        }
        _ => panic!("{class}: no tables for this width-driven class"),
    }
    out
}

#[test]
fn every_class_describes_its_feedthrough_exactly_at_its_defaults() {
    for entry in catalog() {
        let block = make(entry.class_path, &[]);
        let scans = agrees(entry.class_path, block.as_ref(), "at its defaults");
        if entry.width_driven {
            assert_eq!(
                scans, 0,
                "{}: a width-driven class answers Scan",
                entry.class_path
            );
        }
    }
}

#[test]
fn every_width_driven_class_describes_its_feedthrough_exactly_across_its_parameters() {
    let mut classes = 0;
    let port_count_set = |path: &str| path.ends_with(".TimeTable");
    for entry in catalog()
        .iter()
        .filter(|entry| entry.width_driven || port_count_set(entry.class_path))
    {
        classes += 1;
        for params in tables(entry.class_path) {
            let block = make(entry.class_path, &params);
            let label = format!("{params:?}");
            let scans = agrees(entry.class_path, block.as_ref(), &label);
            assert_eq!(scans, 0, "{} {label}: answers Scan", entry.class_path);
        }
    }
    // The 25 width-driven classes of `resolved_ports` and the three `TimeTable` sources.
    assert_eq!(classes, 28);
}

/// How many inputs a search reads through `block`'s descriptions, one shared hub per block for
/// [`FeedthroughInputs::All`]; `None` when an output answers `Scan`.
fn listed_cost(block: &dyn Block) -> Option<usize> {
    let signature = block.resolved_signature();
    let inputs = signature.inputs.len();
    let mut cost = 0usize;
    let mut hub = false;
    for out in 0..signature.outputs.len() {
        cost += match block.feedthrough_inputs(out) {
            FeedthroughInputs::All => {
                hub = true;
                1
            }
            FeedthroughInputs::Strided { count, .. } => count,
            _ => return None,
        };
    }
    Some(cost + if hub { inputs } else { 0 })
}

#[test]
fn at_their_widest_the_descriptions_list_no_more_than_the_ports() {
    // A pairwise search would ask inputs × outputs: here up to 2⁴⁰ for a class whose port count
    // reaches the width cap on both sides.
    let width = i64::try_from(MAX_RESOLVED_PORT_WIDTH).unwrap();
    let side = 1 << 10;
    let mut checked = 0;
    for entry in catalog().iter().filter(|entry| entry.width_driven) {
        let suffix = entry.class_path.rsplit('.').next().unwrap();
        let params = match suffix {
            "MatrixMax" | "MatrixMin" => vec![int("nRow", side), int("nCol", side)],
            "MatrixGain" => vec![(format!("K_{side}_{side}"), Value::Real(1.0))],
            s if s.ends_with("VectorReplicator") => vec![int("nin", side), int("nout", side)],
            "TimeTable" => continue,
            _ => vec![int("nin", width), int("nout", width)],
        };
        let block = make(entry.class_path, &params);
        let signature = block.resolved_signature();
        let ports = signature.inputs.len() + signature.outputs.len();
        assert!(
            ports >= 2 * side as usize,
            "{}: not wide ({ports} ports)",
            entry.class_path
        );
        let cost = listed_cost(block.as_ref())
            .unwrap_or_else(|| panic!("{}: answers Scan", entry.class_path));
        assert!(
            cost <= ports,
            "{}: lists {cost} for {ports} ports",
            entry.class_path
        );
        checked += 1;
    }
    assert_eq!(checked, 25);
}

/// Parameter tables that may move a class's port count, built from the class's own rules: each
/// structural parameter alone at widths of 0, 1 and 3 and at either Boolean value, each matrix
/// parameter at 2 × 3, each time table at four value columns, all of them together, and none.
fn port_probes(rules: &[ParamRule]) -> Vec<Vec<(String, Value)>> {
    let mut probes = vec![Vec::new()];
    let mut together = Vec::new();
    for rule in rules {
        match *rule {
            ParamRule::Structural { name, .. } => {
                for value in [
                    Value::Integer(0),
                    Value::Integer(1),
                    Value::Integer(3),
                    Value::Boolean(false),
                    Value::Boolean(true),
                ] {
                    probes.push(vec![(name.to_owned(), value)]);
                }
                together.push(int(name, 3));
            }
            ParamRule::RealMatrixElements { base, .. } => {
                let cell = (format!("{base}_2_3"), Value::Real(1.0));
                probes.push(vec![cell.clone()]);
                together.push(cell);
            }
            ParamRule::TimeTableMatrix { base, .. } => {
                let table: Vec<(String, Value)> = (1..=2)
                    .flat_map(|row| {
                        (1..=5).map(move |col| {
                            (format!("{base}_{row}_{col}"), Value::Real(f64::from(row)))
                        })
                    })
                    .collect();
                probes.push(table.clone());
                together.extend(table);
            }
            _ => {}
        }
    }
    probes.push(together);
    probes
}

#[test]
fn a_class_whose_port_count_moves_with_its_parameters_never_answers_scan() {
    // Over the whole catalog, by rule and not by name: a class added later whose resolved port
    // count differs from its static signature is caught here as long as a structural, matrix or
    // time-table rule declares the parameter that moves it, which is what makes a change of that
    // parameter rebuild the model.
    let mut moved = BTreeSet::new();
    for entry in catalog() {
        for params in port_probes(entry.param_rules) {
            let block = make(entry.class_path, &params);
            let declared = block.signature();
            let resolved = block.resolved_signature();
            if (resolved.inputs.len(), resolved.outputs.len())
                == (declared.inputs.len(), declared.outputs.len())
            {
                continue;
            }
            moved.insert(entry.class_path);
            assert!(
                block.kind() == BlockKind::Algebraic || resolved.inputs.is_empty(),
                "{} {params:?}: a stateful block whose inputs a parameter counts makes BUILD \
                 and the decoder's schedule check quadratic",
                entry.class_path
            );
            for out in 0..resolved.outputs.len() {
                assert!(
                    !matches!(block.feedthrough_inputs(out), FeedthroughInputs::Scan),
                    "{} {params:?}: output {out} answers Scan, and its port count moved",
                    entry.class_path
                );
            }
        }
    }
    // Exactly the 25 width-driven classes and the three `TimeTable` sources: a class that starts
    // to move its ports shows here first.
    let expected: BTreeSet<&str> = catalog()
        .iter()
        .filter(|entry| entry.width_driven || entry.class_path.ends_with(".TimeTable"))
        .map(|entry| entry.class_path)
        .collect();
    assert_eq!(expected.len(), 28);
    assert_eq!(moved, expected);
}

#[test]
fn the_reference_reading_lists_a_zero_step_once_and_stops_at_the_inputs() {
    // `listed` asks the block only for `Scan`; `CDL.Reals.Add` feeds both inputs through.
    let block = make("CDL.Reals.Add", &[]);
    let read = |described: FeedthroughInputs, inputs: usize| -> Vec<usize> {
        described.listed(block.as_ref(), 0, inputs).collect()
    };
    let strided = |first, step, count| FeedthroughInputs::Strided { first, step, count };
    let none: [usize; 0] = [];
    // A zero step names `first` once, however large `count` is, as the search reads it; a hostile
    // count is read in one step.
    assert_eq!(read(strided(1, 0, usize::MAX), 3), [1]);
    assert_eq!(read(strided(3, 0, usize::MAX), 3), none);
    assert_eq!(read(strided(1, 0, 0), 3), none);
    // Any other step lists ascending inputs and ends at the first at or past the inputs.
    assert_eq!(read(strided(0, 1, usize::MAX), 3), [0, 1, 2]);
    assert_eq!(read(strided(1, 2, usize::MAX), 6), [1, 3, 5]);
    assert_eq!(read(strided(2, usize::MAX, usize::MAX), 3), [2]);
    assert_eq!(
        read(strided(usize::MAX - 1, 1, usize::MAX), usize::MAX),
        [usize::MAX - 1]
    );
    // An offset that overflows ends the list too.
    assert_eq!(
        read(strided(usize::MAX - 1, 2, usize::MAX), usize::MAX),
        [usize::MAX - 1]
    );
    assert_eq!(read(FeedthroughInputs::All, 3), [0, 1, 2]);
    assert_eq!(read(FeedthroughInputs::All, 0), none);
    assert_eq!(read(FeedthroughInputs::NONE, 3), none);
    assert_eq!(read(FeedthroughInputs::Scan, 2), [0, 1]);
}
