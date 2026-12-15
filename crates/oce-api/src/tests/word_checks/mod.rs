//! Live state assertions belong to the owning crate, never to the host API.
use crate::Engine;

impl Engine {
    pub(crate) fn verification_words(&self) -> &[u64] {
        &self.state.words
    }
}

#[path = "../../../tests/support/blob_corpus.rs"]
mod blob_corpus;
#[path = "../../../tests/support/content_id_corpus.rs"]
mod content_id_corpus;
#[path = "../../../tests/support/divide_stage.rs"]
mod divide_stage;
#[path = "../../../tests/support/dual_entry.rs"]
mod dual_entry;
use super::frame_schedule;
#[path = "../../../tests/support/latch_frames.rs"]
mod latch_frames;
#[path = "../../../tests/support/pulse_frames.rs"]
mod pulse_frames;
#[path = "../../../tests/support/settled_rule_documents.rs"]
mod settled_rule_documents;
#[allow(dead_code, reason = "only the two latch graphs are needed here")]
#[path = "../../../tests/support/settled_rule_graphs.rs"]
mod settled_rule_graphs;
#[path = "../../../tests/support/snapshot_bytes.rs"]
mod snapshot_bytes;
#[path = "../../../tests/support/stage_epoch.rs"]
mod stage_epoch;
#[path = "../../../tests/support/stage_settled_state.rs"]
mod stage_frames;

mod checked_corpus;
mod checked_execution;
mod content_id_behaviour;
mod latch_clear_state;
mod sample_trigger_negative_start;
mod settled_event_state;
mod stage_clock;
mod stage_images;

fn check_live_words(named: &Engine, slotted: &Engine) -> Result<(), String> {
    if named.verification_words() != slotted.verification_words() {
        return Err("state words differ".into());
    }
    Ok(())
}

#[path = "../../../tests/support/slot_refusals.rs"]
mod slot_refusals;

#[test]
fn every_refusal_class_refuses_both_entries_alike_and_leaves_state_untouched() {
    slot_refusals::every_refusal_class_refuses_both_entries_alike_and_leaves_state_untouched();
}

#[test]
fn refusal_precedence_is_the_named_path_order_on_both_entries() {
    slot_refusals::refusal_precedence_is_the_named_path_order_on_both_entries();
}

#[test]
fn an_oversized_slot_vector_is_refused_before_any_value_is_read() {
    slot_refusals::an_oversized_slot_vector_is_refused_before_any_value_is_read();
}

#[test]
fn a_first_frame_at_negative_zero_keeps_its_sign_bit_through_both_entries() {
    slot_refusals::a_first_frame_at_negative_zero_keeps_its_sign_bit_through_both_entries();
}

#[path = "../../../tests/support/slot_history.rs"]
mod slot_history;

#[test]
fn both_entries_agree_bit_for_bit_after_every_frame_of_every_fixture() {
    slot_history::both_entries_agree_bit_for_bit_after_every_frame_of_every_fixture();
}

#[test]
fn decoded_arena_length_matches_the_live_observation() {
    for name in blob_corpus::FIXTURES {
        let engine = blob_corpus::load(name);
        let blob = engine.compile_blob().unwrap();
        let decoded = oce_graph::blob::decode(&blob.bytes).unwrap();
        assert_eq!(
            decoded.state.words.len(),
            engine.verification_words().len(),
            "{name}"
        );
    }
}
#[path = "../../../tests/support/catalog_modes.rs"]
mod catalog_modes;
#[path = "../../../tests/support/checked_retry.rs"]
mod checked_retry;
#[path = "../../../tests/support/event_continuation.rs"]
mod event_continuation;
#[path = "../../../tests/support/latch_continuation.rs"]
mod latch_continuation;
#[path = "../../../tests/support/negative_start.rs"]
mod negative_start;
#[path = "../../../tests/support/permuted_frames.rs"]
mod permuted_frames;
#[path = "../../../tests/support/stage_histories.rs"]
mod stage_histories;
#[path = "../../../tests/support/zero_hold.rs"]
mod zero_hold;

mod observations;
