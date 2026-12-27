//! Whole models of hostile parameter tables through the blob decoder (issue #700): seeded
//! models of up to twelve blocks, each a registered class with one of the parameter fuzz's
//! hostile tables (`oce-blocks`' `tests/support/hostile_tables.rs`: a class's own names with
//! index-sized members such as `table_524288_2`, junk names, edge values), written as a blob
//! that is correct in every other respect.
//!
//! For every case the test predicts the decoder's outcome from the blocks it constructed
//! itself, block by block in id order: a block that binds an element outside its class's shape
//! (a lone table corner cell sizing a table it does not fill, an element past its vector's
//! length) is `ElementOutsideShape` naming the first such element, before the block is built
//! (issue #772); otherwise the first block that takes the constructed total past
//! `oce_graph::MAX_CONSTRUCTED_WORDS` is a typed `ConstructedTooLarge` naming that block and
//! the words requested; a block too wide to wire is the arity refusal it was written to be;
//! otherwise the blob decodes. Since issue #772 most of this fuzz's heavy blocks (lone corner
//! cells) end their model at the shape refusal; the budget itself is reached by shape-valid
//! blocks in `blob_constructed_budget.rs` and `blob_peak_allocation.rs`. `decode` must agree, `inspect` must carry the same verdict, and
//! the peak held must stay within the documented bound: the linear term, the words of the
//! blocks kept, one block's construction, and the state words.
//!
//! `OCE_MODEL_FUZZ_CASES` overrides the case count (default 100) and `OCE_MODEL_FUZZ_SEED` the
//! seed.

// Shared helpers, declared once for this binary in its root `facade_allocation_census.rs`.
use crate::blob_image;
use crate::blob_models;
use crate::blob_peak_allocation::{LINEAR_PEAK_RATIO, documented_peak_bound};
use crate::expected_error::{Expected, expected};
use crate::hostile_tables;

use std::sync::Arc;

use allocation_counter::measure;
use blob_image::{Image, In, Inst, VType, Val, words_crc};
use blob_models::class;
use hostile_tables::{XorShift, env_u64, hostile_tables_sized_by_index as tables_of};
use oce_blocks::{Block, BlockKind, MAX_CONSTRUCTION_PEAK_BYTES, PortKind, catalog, lookup};
use oce_graph::MAX_CONSTRUCTED_WORDS;
use oce_graph::blob::{BlobError, InstanceField, decode, inspect};
use oce_model::{ParamTable, Value, enum_descriptor};

/// A block with more ports or state than this is written without them, so the decoder refuses
/// it at its arity or state length: wiring a million connectors is the linear term, which
/// `blob_peak_allocation.rs` pins.
const MAX_WIRED_PORTS: usize = 2048;
const MAX_WIRED_STATE_WORDS: usize = 1 << 16;

/// The table as the decoder would construct from it: one binding per name, no name its class
/// does not declare (issue #748), no non-finite Real, no Enum the wire form cannot carry and no
/// value its parameter's catalog type does not admit (issue #734). The decoder refuses each of
/// those before it constructs the block, which is not what this fuzz is about.
fn constructible(class_path: &str, table: &ParamTable) -> ParamTable {
    let mut values: Vec<(Arc<str>, Value)> = Vec::new();
    for (name, value) in &table.values {
        let carried = match value {
            Value::Real(x) => x.is_finite(),
            Value::Enum { class, ordinal } => enum_descriptor(*class).is_some_and(|descriptor| {
                *ordinal >= 1 && *ordinal as usize <= descriptor.members.len()
            }),
            _ => true,
        } && oce_blocks::declares_parameter(class_path, name) == Some(true)
            && oce_blocks::parameter_kind_fault(class_path, name, value).is_none();
        if carried && !values.iter().any(|(seen, _)| seen == name) {
            values.push((Arc::clone(name), value.clone()));
        }
    }
    ParamTable { values }
}

/// One block of a case: what the test learned by constructing it.
struct Planned {
    class_path: &'static str,
    params: ParamTable,
    block: Box<dyn Block>,
    words: usize,
    /// The refusal this block's record earns when it is too wide to wire, if any.
    unwired: Option<InstanceField>,
}

/// The image of `plan`, every wired block's ports claimed in order and every input driven by a
/// boundary input of its kind, and the refusal the decoder must report for it, if any.
fn image_of(plan: &[Planned]) -> (Image, Option<Expected<BlobError>>) {
    let mut paths: Vec<&str> = plan.iter().map(|block| block.class_path).collect();
    paths.sort_unstable();
    paths.dedup();
    let mut image = Image::new();
    image.classes = paths.iter().map(|path| class(path)).collect();
    let mut connector = 0u32;
    let mut claim = |count: usize| -> Vec<u32> {
        let ids: Vec<u32> = (connector..connector + u32::try_from(count).unwrap()).collect();
        connector += u32::try_from(count).unwrap();
        ids
    };
    for planned in plan {
        let block = &planned.block;
        let stateful = block.kind() == BlockKind::Stateful;
        let signature = block.resolved_signature();
        let (inputs, outputs, state_len, state_crc) = if planned.unwired.is_some() {
            (Vec::new(), Vec::new(), 0, 0)
        } else {
            let mut region = vec![0u64; block.state_len()];
            block.init_state(&mut region, &planned.params);
            let inputs = claim(signature.inputs.len());
            for (id, kind) in inputs.iter().zip(signature.inputs.iter()) {
                image.inputs.push(In {
                    path: format!("urn:fuzz:{id:08}").into_bytes(),
                    vtype: match kind {
                        PortKind::Real => VType::Real,
                        PortKind::Integer => VType::Integer,
                        PortKind::Boolean => VType::Boolean,
                    },
                    min: None,
                    max: None,
                    targets: vec![*id],
                    payload: Vec::new(),
                });
            }
            (
                inputs,
                claim(signature.outputs.len()),
                u32::try_from(region.len()).unwrap(),
                if stateful { words_crc(&region) } else { 0 },
            )
        };
        image.instances.push(Inst {
            class: u32::try_from(
                paths
                    .iter()
                    .position(|path| *path == planned.class_path)
                    .unwrap(),
            )
            .unwrap(),
            kind: u8::from(stateful),
            state_len,
            state_crc,
            inputs,
            outputs,
            params: planned
                .params
                .values
                .iter()
                .map(|(name, value)| (name.as_bytes().to_vec(), Val::from_value(value)))
                .collect(),
        });
    }
    image.connectors = connector;
    image.schedule = (0..u32::try_from(plan.len()).unwrap()).collect();

    // The oracle: the decoder refuses an element outside the class's shape before it builds the
    // block, charges a block the moment it is constructed, then compares it.
    let mut total = 0usize;
    for (index, planned) in plan.iter().enumerate() {
        let block = u32::try_from(index).unwrap();
        if let Some(position) =
            oce_blocks::element_outside_extent(planned.class_path, &planned.params)
        {
            let parameter = u32::try_from(position).unwrap();
            return (
                image,
                Some(expected!(BlobError::ElementOutsideShape {
                    block,
                    parameter
                })),
            );
        }
        total += planned.words;
        if total > MAX_CONSTRUCTED_WORDS {
            let requested = total as u64;
            return (
                image,
                Some(expected!(BlobError::ConstructedTooLarge {
                    block,
                    requested
                })),
            );
        }
        if let Some(field) = planned.unwired {
            return (
                image,
                Some(expected!(BlobError::InstanceMismatch { block, field })),
            );
        }
    }
    (image, None)
}

fn plan_block(class_path: &'static str, table: &ParamTable) -> Planned {
    let params = constructible(class_path, table);
    let block = (lookup(class_path).unwrap().make)(&params);
    let signature = block.resolved_signature();
    let (inputs, outputs) = (signature.inputs.len(), signature.outputs.len());
    let wired = inputs + outputs <= MAX_WIRED_PORTS && block.state_len() <= MAX_WIRED_STATE_WORDS;
    // An unwired record carries no state and no ports, so the first of the block's own state
    // length, inputs and outputs that is not zero is the field the decoder names.
    let unwired = if wired {
        None
    } else if block.state_len() != 0 {
        Some(InstanceField::StateLen)
    } else if inputs != 0 {
        Some(InstanceField::InputArity)
    } else {
        Some(InstanceField::OutputArity)
    };
    drop(signature);
    Planned {
        class_path,
        words: block.constructed_words(),
        params,
        block,
        unwired,
    }
}

/// The shapes of issue #700 at seeded sizes, one in four a table or gain sized by one corner cell
/// name: each would hold up to 8 MiB behind a few ports, and since issue #772 the corner alone is
/// outside its class's shape (the cells do not fill their rectangle) and is refused before it is
/// built. The others bind every cell of a table or gain of up to 3,000 cells, as an encoder
/// writes them, so models of them decode.
fn narrow_and_heavy(rng: &mut XorShift) -> (&'static str, ParamTable) {
    let integer = |name: String, value: i64| (Arc::from(name.as_str()), Value::Integer(value));
    let lone_corner = rng.below(4) == 0;
    if rng.below(8) == 0 {
        let (rows, cols) = if lone_corner {
            *rng.pick(&[(1024, 1024), (1000, 1024), (512, 512), (48, 2000)])
        } else {
            *rng.pick(&[(1, 1), (2, 3), (16, 16), (64, 32)])
        };
        // A lone corner, or every cell of the matrix: shape-valid, as an encoder writes it.
        let values = if lone_corner {
            vec![integer(format!("K_{rows}_{cols}"), 1)]
        } else {
            (1..=rows)
                .flat_map(|row| (1..=cols).map(move |col| (row, col)))
                .map(|(row, col)| integer(format!("K_{row}_{col}"), i64::from(row == col)))
                .collect()
        };
        return ("CDL.Reals.MatrixGain", ParamTable { values });
    }
    let class_path = *rng.pick(&[
        "CDL.Reals.Sources.TimeTable",
        "CDL.Integers.Sources.TimeTable",
        "CDL.Logical.Sources.TimeTable",
    ]);
    let cols = *rng.pick(&[2usize, 2, 3]);
    if lone_corner {
        let rows = *rng.pick(&[1000usize, 262_143, 349_525, 524_287, 524_288]);
        return (
            class_path,
            ParamTable {
                values: vec![integer(format!("table_{rows}_{cols}"), 0)],
            },
        );
    }
    // A complete table, its time column strictly increasing and its values 0 or 1 so every
    // table class admits them.
    let rows = *rng.pick(&[1usize, 2, 100, 1000]);
    let values = (1..=rows)
        .flat_map(|row| (1..=cols).map(move |col| (row, col)))
        .map(|(row, col)| {
            let value = if col == 1 {
                row as i64
            } else {
                (row % 2) as i64
            };
            integer(format!("table_{row}_{col}"), value)
        })
        .collect();
    (class_path, ParamTable { values })
}

/// Every size parameter of `class_path` set to 5,000: more ports than this fuzz wires, for
/// every class whose width a parameter sets (a table keeps its one default output).
fn wide(class_path: &str) -> ParamTable {
    let values = hostile_tables::names_of(class_path)
        .into_iter()
        .filter(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic()))
        .map(|name| (Arc::from(name.as_str()), Value::Integer(5_000)))
        .collect();
    ParamTable { values }
}

#[test]
fn hostile_models_decode_or_refuse_typed_within_the_documented_peak() {
    let positive = measure(|| drop(std::hint::black_box(vec![0_u8; 64])));
    assert_eq!(positive.count_total, 1, "the counter observes allocations");

    let cases = env_u64("OCE_MODEL_FUZZ_CASES", 100);
    let mut rng = XorShift(env_u64("OCE_MODEL_FUZZ_SEED", 0x0CEB_0700_B10B_F00D).max(1));
    // Three blocks in four come from the classes whose shape a parameter sets.
    let sized: Vec<&'static str> = catalog()
        .iter()
        .filter(|entry| entry.width_driven || entry.class_path.ends_with(".Sources.TimeTable"))
        .map(|entry| entry.class_path)
        .collect();
    assert_eq!(sized.len(), 28, "the width-driven classes and the tables");
    let every: Vec<&'static str> = catalog().iter().map(|entry| entry.class_path).collect();

    let (mut accepted, mut crossed, mut unwired, mut largest) = (0u64, 0u64, 0u64, 0u64);
    let mut shaped = 0u64;
    for case in 0..cases {
        // One case in three takes its blocks as they come, so a block too wide to wire ends
        // it at that block. The others redraw such a block, so the model is refused only by
        // the budget, if at all.
        let any_width = rng.below(3) == 0;
        let plan: Vec<Planned> = (0..2 + rng.below(12))
            .map(|_| {
                loop {
                    let planned = match rng.below(6) {
                        0..=3 => {
                            let (class_path, table) = narrow_and_heavy(&mut rng);
                            plan_block(class_path, &table)
                        }
                        4 => {
                            let class_path = *rng.pick(&every);
                            let tables = tables_of(class_path, 8, &mut rng);
                            plan_block(class_path, rng.pick(&tables))
                        }
                        _ if any_width => {
                            let class_path = *rng.pick(&sized);
                            plan_block(class_path, &wide(class_path))
                        }
                        _ => {
                            let class_path = *rng.pick(&sized);
                            let tables = tables_of(class_path, 8, &mut rng);
                            plan_block(class_path, rng.pick(&tables))
                        }
                    };
                    if any_width || planned.unwired.is_none() {
                        break planned;
                    }
                }
            })
            .collect();
        let (image, expected) = image_of(&plan);
        let bytes = image.to_bytes();
        let describe = || {
            plan.iter()
                .map(|block| format!("{} {:?}", block.class_path, block.params.values))
                .collect::<Vec<_>>()
        };

        let mut outcome = Ok(());
        let info = measure(|| outcome = decode(&bytes).map(|_| ()));
        match expected {
            Some(expected) => assert_eq!(outcome, expected, "case {case}: {:?}", describe()),
            None => assert_eq!(outcome, Ok(()), "case {case}: {:?}", describe()),
        }
        let verdict = inspect(&bytes)
            .unwrap_or_else(|error| panic!("case {case}: no summary: {error:?}"))
            .decode_refusal;
        assert_eq!(verdict, outcome.err(), "case {case}: inspect");

        // The blocks kept when the decoder stopped, one construction on top, and the state the
        // wired blocks own (at most `MAX_WIRED_STATE_WORDS` each, far inside the state budget).
        let stopped_at = match outcome {
            Ok(()) => plan.len(),
            Err(BlobError::ConstructedTooLarge { block, .. })
            | Err(BlobError::InstanceMismatch { block, .. })
            | Err(BlobError::ElementOutsideShape { block, .. }) => block as usize,
            Err(other) => panic!("case {case}: unpredicted {other:?}"),
        };
        let kept: usize = plan[..stopped_at].iter().map(|block| block.words).sum();
        assert!(kept <= MAX_CONSTRUCTED_WORDS, "case {case}: kept {kept}");
        let state = 8 * (plan.len() * MAX_WIRED_STATE_WORDS) as u64;
        let bound = LINEAR_PEAK_RATIO * bytes.len() as u64
            + 8 * kept as u64
            + MAX_CONSTRUCTION_PEAK_BYTES as u64
            + state;
        assert!(
            info.bytes_max <= bound && info.bytes_max <= documented_peak_bound(bytes.len()),
            "case {case}: peak {} over {bound}: {:?}",
            info.bytes_max,
            describe()
        );
        largest = largest.max(info.bytes_max);
        match outcome {
            Ok(()) => accepted += 1,
            Err(BlobError::ConstructedTooLarge { .. }) => crossed += 1,
            Err(BlobError::ElementOutsideShape { .. }) => shaped += 1,
            Err(_) => unwired += 1,
        }
    }
    // The seeded default reaches the outcomes its blocks can reach. Before issue #772 a lone
    // corner cell built its megabyte table and 10 or more models crossed the budget, peaking
    // above 24 MiB; the corner is now refused before it is built, so these models stop at its
    // shape and hold little. The budget is reached by shape-valid blocks instead
    // (`blob_constructed_budget.rs`, `blob_peak_allocation.rs`).
    if cases >= 100 {
        assert!(accepted >= 10, "{accepted} accepted");
        assert!(
            shaped >= 10,
            "{shaped} refused for an element outside its shape"
        );
        assert!(unwired >= 10, "{unwired} too wide to wire");
        assert!(
            largest < 24 << 20,
            "largest peak {largest}: no corner cell built a table"
        );
        // No model of these blocks holds the budget any more: shape-valid tables of at most
        // 3,000 cells, and corners refused before they are built. This describes the generator,
        // not the decoder; issue #783 adds heavy shape-valid blocks so models cross it again.
        assert_eq!(crossed, 0, "{crossed} past the budget");
    }
}
