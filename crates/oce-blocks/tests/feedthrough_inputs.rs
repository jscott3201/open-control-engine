//! Every registry class's [`Block::feedthrough_inputs`] names exactly the inputs its own
//! [`Block::feeds_through`] does (issue #1208).
//!
//! `oce-graph`'s continuous-loop search reads the description instead of asking every
//! `(input, output)` pair, so a description that listed one input too few would hide a loop and
//! one too many would refuse a model that has none. Each class is checked at its defaults; every
//! class whose port count a parameter sets is also checked across widths and selector, mask and
//! axis values, including out-of-range selectors and widths of zero. Those classes never answer
//! [`FeedthroughInputs::Scan`], and at their widest their descriptions list at most one input
//! per input and output, which is what keeps the search linear on a wide block. The hostile
//! parameter fuzz (`hostile_parameters.rs`) checks the same agreement on random tables.

use std::sync::Arc;

use oce_blocks::{Block, FeedthroughInputs, MAX_RESOLVED_PORT_WIDTH, catalog, lookup};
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
