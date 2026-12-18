//! A compiled-schedule blob whose feedback loop closes through a continuous block's state is
//! refused by the decoder with a typed error (issue #1208), as the load refuses the same model.
//!
//! No encoder writes such a blob, since BUILD refuses the model first, so these blobs are built
//! by hand (`support/blob_models.rs`): a well-framed blob with a valid schedule whose only fault
//! is the loop. The same loop through a `UnitDelay` decodes.

// Shared helpers, declared once for this binary in its root `facade.rs`.
use crate::blob_image;
use crate::blob_models;

use blob_image::Val;
use blob_models::{integrator_loop, refusal};
use oce_api::Value;
use oce_graph::blob::{BlobError, ScheduleFault, decode, inspect};

#[test]
fn a_loop_through_an_integrator_alone_is_refused_and_through_a_delay_decodes() {
    let looped = integrator_loop(false);
    assert_eq!(refusal(&looped), BlobError::ContinuousLoop { block: 0 });
    let bytes = looped.to_bytes();
    // The summary carries the decoder's own refusal, through the core reader and the facade.
    assert_eq!(
        inspect(&bytes).unwrap().decode_refusal,
        Some(BlobError::ContinuousLoop { block: 0 })
    );
    assert_eq!(
        oce_api::inspect_blob(&bytes).unwrap().decode_refusal,
        Some(oce_api::BlobError::ContinuousLoop { block: 0 })
    );
    let display = BlobError::ContinuousLoop { block: 0 }.to_string();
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
    assert_eq!(refusal(&image), BlobError::ContinuousLoop { block: 1 });
}

#[test]
fn a_schedule_fault_is_reported_before_the_loop_and_the_loop_before_the_state() {
    // The schedule is checked first: running the gain before the integrator that feeds it is an
    // emit-before fault, whatever loop the blob also holds.
    let mut unscheduled = integrator_loop(false);
    unscheduled.schedule = vec![1, 0];
    assert_eq!(
        refusal(&unscheduled),
        BlobError::InvalidSchedule {
            position: 0,
            fault: ScheduleFault::EmitBefore,
        }
    );
    // The initial-state CRC is checked after: a wrong one does not hide the loop.
    let mut wrong_state = integrator_loop(false);
    wrong_state.instances[0].state_crc ^= 1;
    assert_eq!(
        refusal(&wrong_state),
        BlobError::ContinuousLoop { block: 0 }
    );
    // A non-finite parameter is checked before both.
    let mut non_finite = integrator_loop(false);
    non_finite.instances[1].params[0].1 = Val::from_value(&Value::Real(f64::NAN));
    assert_eq!(
        refusal(&non_finite),
        BlobError::NonFiniteParameter {
            block: 1,
            parameter: 0
        }
    );
}
