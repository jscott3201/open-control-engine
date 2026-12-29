//! Where the constructed-budget refusal stands among the decoder's refusals, and that every
//! reader of a blob reports it alike (issue #700).
//!
//! `oce_graph::blob::decode` charges each block against `oce_graph::MAX_CONSTRUCTED_WORDS` the
//! moment it is constructed, in step 7, before any field of that block is compared. So the
//! refusal loses to everything checked before the crossing block is constructed (the header and
//! structure, the class table, every earlier block, and the crossing block's own class index
//! and parameters) and wins over everything checked after (that block's kind, state length,
//! arity and connectors, every later block, and steps 8 to 10). `inspect`, `inspect_blob` and
//! `Executable::from_blob` run the same building pass and report the same error.
//!
//! The memory side of the budget is pinned in `blob_peak_allocation.rs`.
//!
//! A blob past the budget is 30 MB, and one decode of it takes about 1.7 s in debug codegen, most
//! of it the checksum. So each test here decodes at most three of them, and nextest runs two of the
//! tests side by side (issue #1461).

// Shared helpers, declared once for this binary in its root `facade.rs`.
use crate::blob_image;
use crate::blob_models;
use crate::blob_summary_facts;
use crate::expected_error::{Expected, expected};

use blob_image::{Image, Val};
use blob_models::{
    AT_BUDGET_SUMS, REAL_MULTI_SUM, class, moving_mean, multi_sum_words, sums_then_table,
    time_table_words,
};
use blob_summary_facts::{Facts, summarise_with_refusal};
use oce_api::{BlobError, InstanceField, OcError};
use oce_graph::blob::{ConnectorFault, Executable, MalformedFault, decode};
use oce_graph::{MAX_CONSTRUCTED_WORDS, MAX_STATE_WORDS};

/// Four `MultiSum` blocks holding exactly the budget (`AT_BUDGET_SUMS`) and a fifth block, a
/// complete one-row table of four words, that crosses it at block 4. Every block is shape-valid:
/// since issue #772 the decoder refuses a lone table corner cell before it builds the block, so
/// the budget is reached by blocks a valid blob can hold (built here, never a tracked file).
fn one_block_past_the_budget() -> Image {
    sums_then_table(&AT_BUDGET_SUMS, true)
}

/// The same five blocks, each sum one input wide: the faults below in a blob within the budget.
fn within_the_budget() -> Image {
    sums_then_table(&[1, 1, 1, 1], true)
}

/// The refusal of [`one_block_past_the_budget`].
fn crossed_at_block_4() -> Expected<BlobError> {
    expected!(BlobError::ConstructedTooLarge {
        block: 4,
        requested: MAX_CONSTRUCTED_WORDS as u64 + 4,
    })
}

fn refusal(image: &Image) -> Option<BlobError> {
    decode(&image.to_bytes()).err()
}

/// One defect applied to an image.
type Fault<'a> = &'a dyn Fn(&mut Image);

/// Each fault of the crossing block loses to the constructed refusal, and in a blob within the
/// budget is refused as a fault of that block or of a connector.
fn assert_later_fault_of_the_crossing_block_loses(faults: &[(&str, Fault<'_>)]) {
    for (what, fault) in faults {
        let mut image = one_block_past_the_budget();
        fault(&mut image);
        assert_eq!(refusal(&image), crossed_at_block_4(), "{what}");

        // The same fault in a blob within the budget is the refusal that fault names.
        let mut within = within_the_budget();
        fault(&mut within);
        let named = refusal(&within).unwrap_or_else(|| panic!("{what}: decodes"));
        assert!(
            matches!(
                named,
                BlobError::InstanceMismatch { block: 4, .. } | BlobError::InvalidConnector { .. }
            ),
            "{what}: {named:?}"
        );
    }
}

/// Each fault loses to the constructed refusal, and in a blob within the budget is refused as
/// named.
fn assert_later_fault_loses(faults: &[(&str, Fault<'_>, Expected<BlobError>)]) {
    for (what, fault, named) in faults {
        let mut image = one_block_past_the_budget();
        fault(&mut image);
        assert_eq!(refusal(&image), crossed_at_block_4(), "{what}");

        // The same fault in a blob within the budget is the refusal that fault names.
        let mut within = within_the_budget();
        fault(&mut within);
        assert_eq!(refusal(&within), *named, "{what}");
    }
}

/// Each fault, in a blob past the budget, is refused as named and not as past the budget.
fn assert_earlier_fault_wins(faults: &[(&str, Fault<'_>, Expected<BlobError>)]) {
    for (what, fault, named) in faults {
        let mut image = one_block_past_the_budget();
        fault(&mut image);
        let found = refusal(&image).unwrap_or_else(|| panic!("{what}: decodes"));
        assert_eq!(found, *named, "{what}");
    }
}

#[test]
fn the_fixture_is_one_block_past_a_blob_that_decodes() {
    let held: u64 = AT_BUDGET_SUMS
        .iter()
        .map(|&width| multi_sum_words(u64::from(width)))
        .sum();
    assert_eq!(held, MAX_CONSTRUCTED_WORDS as u64);
    assert_eq!(time_table_words(1), 4);
    assert_eq!(refusal(&sums_then_table(&AT_BUDGET_SUMS, false)), None);
    assert_eq!(refusal(&one_block_past_the_budget()), crossed_at_block_4());
}

#[test]
fn the_constructed_refusal_wins_over_a_wrong_kind_or_state_of_the_crossing_block() {
    assert_later_fault_of_the_crossing_block_loses(&[
        ("recorded as stateful", &|image| image.instances[4].kind = 1),
        ("a state length it does not have", &|image| {
            image.instances[4].state_len = 9;
        }),
        ("a CRC without state", &|image| {
            image.instances[4].state_crc = 1;
        }),
    ]);
}

#[test]
fn the_constructed_refusal_wins_over_a_wrong_arity_of_the_crossing_block() {
    assert_later_fault_of_the_crossing_block_loses(&[
        ("an input it does not have", &|image| {
            let next = image.connectors;
            image.instances[4].inputs = vec![next];
            image.instances[4].outputs = vec![next + 1];
            image.connectors = next + 2;
        }),
        ("no outputs", &|image| image.instances[4].outputs.clear()),
    ]);
}

#[test]
fn the_constructed_refusal_wins_over_a_wrong_connector_of_the_crossing_block() {
    assert_later_fault_of_the_crossing_block_loses(&[
        ("a connector out of range", &|image| {
            image.instances[4].outputs = vec![image.connectors + 99];
        }),
        ("a connector another block claimed", &|image| {
            image.instances[4].outputs = vec![0];
        }),
    ]);
}

/// A connector id past the image's own count, whichever image it is.
fn past(image: &Image, by: u32) -> u32 {
    image.connectors + by
}

#[test]
fn the_constructed_refusal_wins_over_a_later_block_and_an_unused_class() {
    assert_later_fault_loses(&[
        (
            "a later block with the wrong arity",
            &|image| {
                image.instances.push(image.instances[4].clone());
                image.instances[5].outputs.clear();
            },
            expected!(BlobError::InstanceMismatch {
                block: 5,
                field: InstanceField::OutputArity,
            }),
        ),
        (
            "a class no instance uses",
            &|image| {
                image.classes.insert(0, class("CDL.Reals.Abs"));
                for instance in &mut image.instances {
                    instance.class += 1;
                }
            },
            expected!(BlobError::UnusedClass { class: 0 }),
        ),
    ]);
}

#[test]
fn the_constructed_refusal_wins_over_every_connector_and_connection_step() {
    let within_connectors = within_the_budget().connectors;
    assert_later_fault_loses(&[
        (
            "a connector no block claims",
            &|image| image.connectors += 1,
            expected!(BlobError::InvalidConnector {
                connector: within_connectors,
                fault: ConnectorFault::Missing,
            }),
        ),
        (
            "a boundary output read from a connector that does not exist",
            &|image| image.outputs = vec![blob_models::out("urn:test:y", past(image, 77))],
            expected!(BlobError::InvalidOutput {
                output: 0,
                fault: oce_graph::blob::OutputFault::SourceOutOfRange,
            }),
        ),
        (
            "a connection between connectors that do not exist",
            &|image| image.connections = vec![(past(image, 70), past(image, 71))],
            expected!(BlobError::InvalidConnection {
                connection: 0,
                fault: oce_graph::blob::ConnectionFault::OutOfRange,
            }),
        ),
    ]);
}

#[test]
fn the_constructed_refusal_wins_over_a_wrong_schedule() {
    assert_later_fault_loses(&[
        (
            "an empty schedule",
            &|image| image.schedule.clear(),
            expected!(BlobError::InvalidSchedule {
                position: 0,
                fault: oce_graph::blob::ScheduleFault::CountMismatch,
            }),
        ),
        (
            "a schedule naming one block twice",
            &|image| image.schedule[1] = 0,
            expected!(BlobError::InvalidSchedule {
                position: 1,
                fault: oce_graph::blob::ScheduleFault::Duplicate,
            }),
        ),
    ]);
}

/// `blocks` behind one moving mean (block 0) whose window is one word past the state budget: the
/// mean takes connectors 0 to 2, so every connector of `blocks` moves up by three.
fn blocks_after_a_state_region_past_its_budget(mut image: Image) -> Image {
    let window = i64::try_from(MAX_STATE_WORDS).unwrap() - 3;
    let mean = moving_mean(window);
    // The class table is in canonical (path) order: the moving mean's `CDL.Discrete…` first.
    image.classes.insert(0, mean.classes[0].clone());
    for instance in &mut image.instances {
        instance.class += 1;
        for connector in instance.inputs.iter_mut().chain(&mut instance.outputs) {
            *connector += 3;
        }
    }
    for input in &mut image.inputs {
        for target in &mut input.targets {
            *target += 3;
        }
    }
    let mut first = mean.instances[0].clone();
    first.class = 0;
    image.instances.insert(0, first);
    image.connectors += 3;
    image.schedule = (0..u32::try_from(image.instances.len()).unwrap()).collect();
    image.inputs.extend(mean.inputs);
    image
}

#[test]
fn the_constructed_refusal_wins_over_the_state_budget_even_for_an_earlier_block() {
    // The state budget is the last step: a stateful block declared first, one word past the
    // state budget, is reported only when the constructed blocks fit.
    let state_refusal = expected!(BlobError::StateTooLarge {
        block: 0,
        requested: MAX_STATE_WORDS as u64 + 1,
    });
    let within = blocks_after_a_state_region_past_its_budget(within_the_budget());
    assert_eq!(refusal(&within), state_refusal);

    let past = blocks_after_a_state_region_past_its_budget(one_block_past_the_budget());
    assert_eq!(
        refusal(&past),
        expected!(BlobError::ConstructedTooLarge {
            block: 5,
            requested: MAX_CONSTRUCTED_WORDS as u64 + 4,
        })
    );
}

#[test]
fn a_fault_of_the_header_or_class_table_wins_over_the_constructed_refusal() {
    assert_earlier_fault_wins(&[
        (
            "reserved flags",
            &|image| image.flags = 1,
            expected!(BlobError::NonzeroFlags { flags: 1 }),
        ),
        (
            "a class hash that is not this build's",
            &|image| image.classes[0].1 ^= 1,
            expected!(BlobError::ClassSignatureMismatch {
                class: 0,
                expected: class(REAL_MULTI_SUM).1,
                found: class(REAL_MULTI_SUM).1 ^ 1,
            }),
        ),
    ]);
}

#[test]
fn a_fault_of_an_earlier_block_wins_over_the_constructed_refusal() {
    assert_earlier_fault_wins(&[
        (
            "an earlier block with the wrong arity",
            &|image| {
                image.instances[1].outputs.clear();
            },
            expected!(BlobError::InstanceMismatch {
                block: 1,
                field: InstanceField::OutputArity,
            }),
        ),
        (
            "an earlier block claiming a connector twice",
            &|image| image.instances[2].outputs = vec![0],
            expected!(BlobError::InvalidConnector {
                connector: 0,
                fault: ConnectorFault::Duplicated,
            }),
        ),
    ]);
}

#[test]
fn a_wrong_class_or_parameter_name_of_the_crossing_block_wins_over_the_constructed_refusal() {
    assert_earlier_fault_wins(&[
        (
            "a class index outside the table",
            &|image| image.instances[4].class = 3,
            expected!(BlobError::InstanceMismatch {
                block: 4,
                field: InstanceField::ClassIndex,
            }),
        ),
        (
            "a repeated parameter name in the crossing block",
            &|image| {
                let again = image.instances[4].params[0].clone();
                image.instances[4].params.push(again);
            },
            expected!(BlobError::DuplicateParameter {
                block: 4,
                parameter: 2,
            }),
        ),
        (
            "a table cell outside the crossing block's shape (issue #772)",
            &|image| {
                image.instances[4]
                    .params
                    .push((b"table_2_2".to_vec(), Val::real(9.0)));
            },
            expected!(BlobError::ElementOutsideShape {
                block: 4,
                parameter: 2,
            }),
        ),
    ]);
}

#[test]
fn a_wrong_parameter_value_of_the_crossing_block_wins_over_the_constructed_refusal() {
    assert_earlier_fault_wins(&[
        (
            "a non-finite parameter in the crossing block",
            &|image| image.instances[4].params[0].1 = Val::real(f64::NAN),
            expected!(BlobError::NonFiniteParameter {
                block: 4,
                parameter: 0,
            }),
        ),
        (
            "an enum ordinal of zero in the crossing block",
            &|image| {
                image.instances[4].params[0].1 =
                    Val::Enum(b"CDL.Types.SimpleController".to_vec(), 0);
            },
            // An offset depends on the layout, so neither this case nor the next names one.
            expected!(BlobError::EnumOrdinalOutOfRange { ordinal: 0 }),
        ),
        (
            "a tag outside its table in the crossing block",
            &|image| image.instances[4].params[0].1 = Val::Tag(9),
            expected!(BlobError::Malformed {
                fault: MalformedFault::InvalidTag,
            }),
        ),
    ]);
}

#[test]
fn every_summary_of_a_blob_past_the_budget_reports_the_decoders_refusal() {
    // The core and the facade summary: the blob as written, with the decoder's refusal beside
    // it (`summarise_with_refusal` holds both readers to `decode` and to each other).
    let image = one_block_past_the_budget();
    let (facts, verdict) = summarise_with_refusal(&image.to_bytes()).unwrap();
    assert_eq!(verdict, crossed_at_block_4());
    assert_eq!(facts, Facts::of_image(&image));
    assert_eq!(facts.instances.len(), 5, "every block as written");
}

#[test]
fn every_summary_of_a_blob_at_the_budget_has_no_refusal() {
    let at_budget = sums_then_table(&AT_BUDGET_SUMS, false).to_bytes();
    assert_eq!(summarise_with_refusal(&at_budget).unwrap().1, None);
}

#[test]
fn the_execution_entry_accepts_a_blob_at_the_budget_and_refuses_one_past_it() {
    // Past the budget it refuses with the decoder's error and no executable.
    let past = one_block_past_the_budget().to_bytes();
    assert_eq!(Executable::from_blob(&past).err(), crossed_at_block_4());

    let at_budget = sums_then_table(&AT_BUDGET_SUMS, false).to_bytes();
    let executable = Executable::from_blob(&at_budget).expect("decodes at the budget");
    assert_eq!(executable.outputs().len(), 0);
}

#[test]
fn the_refusal_is_a_typed_value_with_a_message_naming_the_block_and_the_words() {
    let error = refusal(&one_block_past_the_budget()).unwrap();
    assert_eq!(
        error.to_string(),
        "constructed blocks hold 4194308 words through block 4, over the supported maximum"
    );
    let wrapped = OcError::from(error);
    assert!(matches!(
        wrapped,
        OcError::Blob {
            source: BlobError::ConstructedTooLarge { block: 4, .. },
            ..
        }
    ));
    assert!(wrapped.to_string().contains("4194308 words"), "{wrapped}");
}
