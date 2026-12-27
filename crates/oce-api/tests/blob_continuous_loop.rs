//! A compiled-schedule blob whose feedback loop closes through a continuous block's state is
//! refused by the decoder with a typed error (issue #1208), as the load refuses the same model.
//!
//! No encoder writes such a blob, since BUILD refuses the model first, so these blobs are built
//! by hand (`support/blob_models.rs`): a well-framed blob with a valid schedule whose only fault
//! is the loop. The same loop through a `UnitDelay`, or a `Sampler` that feeds through, decodes.
//! A blob with a wide routing block is read in time linear in its ports: `oce-graph`'s
//! `continuous_loop_work` tests count that work; here the facade reads the same shape.

// Shared helpers, declared once for this binary in its root `facade.rs`.
use crate::blob_image;
use crate::blob_models;
use crate::expected_error::expected;

use blob_image::Val;
use blob_models::{integrator_loop, integrator_loop_cut_by, refusal, wide_extract_signal};
use oce_api::Value;
use oce_graph::blob::{BlobError, ScheduleFault, decode, inspect};

#[test]
fn a_loop_through_an_integrator_alone_is_refused_and_through_a_delay_decodes() {
    let looped = integrator_loop(false);
    assert_eq!(
        refusal(&looped),
        expected!(BlobError::ContinuousLoop { block: 0 })
    );
    let bytes = looped.to_bytes();
    // The summary carries the decoder's own refusal, through the core reader and the facade.
    assert_eq!(
        inspect(&bytes).unwrap().decode_refusal,
        expected!(BlobError::ContinuousLoop { block: 0 })
    );
    assert_eq!(
        oce_api::inspect_blob(&bytes).unwrap().decode_refusal,
        expected!(oce_api::BlobError::ContinuousLoop { block: 0 })
    );
    let display = refusal(&looped).to_string();
    assert!(
        display.contains("closes through the state of continuous block 0"),
        "{display}"
    );

    let sampled = integrator_loop(true).to_bytes();
    assert!(decode(&sampled).is_ok(), "the delayed loop decodes");
    assert_eq!(inspect(&sampled).unwrap().decode_refusal, None);
}

#[test]
fn the_refusal_names_the_integrator_by_its_block_id_not_its_schedule_position() {
    // The gain is block 0 and the integrator block 1; the schedule still runs the integrator
    // first, since its output does not depend on its `u`.
    let mut image = integrator_loop(false);
    image.instances.swap(0, 1);
    image.instances[0].inputs = vec![0];
    image.instances[0].outputs = vec![1];
    image.instances[1].inputs = vec![2, 3, 4];
    image.instances[1].outputs = vec![5];
    image.connections = vec![(5, 0), (1, 2)];
    image.inputs[0].targets = vec![4];
    image.inputs[1].targets = vec![3];
    image.outputs[0].source = 5;
    image.schedule = vec![1, 0];
    assert_eq!(
        refusal(&image),
        expected!(BlobError::ContinuousLoop { block: 1 })
    );
}

#[test]
fn a_schedule_fault_is_reported_before_the_loop_and_the_loop_before_the_state() {
    // The schedule is checked first: running the gain before the integrator that feeds it is an
    // emit-before fault, whatever loop the blob also holds.
    let mut unscheduled = integrator_loop(false);
    unscheduled.schedule = vec![1, 0];
    assert_eq!(
        refusal(&unscheduled),
        expected!(BlobError::InvalidSchedule {
            position: 0,
            fault: ScheduleFault::EmitBefore,
        })
    );
    // The initial-state CRC is checked after: a wrong one does not hide the loop.
    let mut wrong_state = integrator_loop(false);
    wrong_state.instances[0].state_crc ^= 1;
    assert_eq!(
        refusal(&wrong_state),
        expected!(BlobError::ContinuousLoop { block: 0 })
    );
    // A non-finite parameter is checked before both.
    let mut non_finite = integrator_loop(false);
    non_finite.instances[1].params[0].1 = Val::from_value(&Value::Real(f64::NAN));
    assert_eq!(
        refusal(&non_finite),
        expected!(BlobError::NonFiniteParameter {
            block: 1,
            parameter: 0
        })
    );
}

#[test]
fn the_loop_cut_by_a_discrete_block_that_feeds_through_decodes() {
    // A `Sampler` declares `u → y` as feedthrough, a sample, so the schedule runs it after the
    // gain; the `CDL.Discrete` rule leaves that edge out of the loop graph.
    let image = integrator_loop_cut_by(Some((
        "CDL.Discrete.Sampler",
        &[("samplePeriod", Value::Real(1.0))],
    )));
    let bytes = image.to_bytes();
    assert!(decode(&bytes).is_ok(), "the sampled loop decodes");
    assert_eq!(oce_api::inspect_blob(&bytes).unwrap().decode_refusal, None);
    // Run in the wrong order, the sampler's feedthrough is still an emit-before fault.
    let mut unscheduled = image;
    unscheduled.schedule = vec![1, 2, 0];
    assert_eq!(
        refusal(&unscheduled),
        expected!(BlobError::InvalidSchedule {
            position: 0,
            fault: ScheduleFault::EmitBefore,
        })
    );
}

#[test]
fn a_hostile_wide_routing_block_is_decoded_and_summarised_without_a_pairwise_search() {
    // 200,000 inputs and outputs: a search asking every pair would make 4 × 10¹⁰ queries, far
    // past the test runner's time limit; the search reads the block's description instead.
    const WIDTH: u32 = 200_000;
    let clear = wide_extract_signal(WIDTH, false).to_bytes();
    assert!(clear.len() < 4 << 20, "{} bytes", clear.len());
    assert!(decode(&clear).is_ok());
    assert_eq!(oce_api::inspect_blob(&clear).unwrap().decode_refusal, None);
    let looped = wide_extract_signal(WIDTH, true).to_bytes();
    assert!(matches!(
        decode(&looped),
        Err(BlobError::ContinuousLoop { block: 0, .. })
    ));
    assert_eq!(
        oce_api::inspect_blob(&looped).unwrap().decode_refusal,
        expected!(oce_api::BlobError::ContinuousLoop { block: 0 })
    );
}
