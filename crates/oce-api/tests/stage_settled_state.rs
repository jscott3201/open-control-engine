//! Public scenarios shared with the private arena assertions.
pub(crate) use super::stage_frames::{DOCUMENT, frame, loaded};

#[test]
fn a_one_frame_hold_follows_the_input_through_the_facade_and_the_decoded_blob() {
    super::stage_histories::a_one_frame_hold_follows_the_input_through_the_facade_and_the_decoded_blob();
}

#[test]
fn a_run_repeated_is_bit_identical() {
    super::stage_histories::a_run_repeated_is_bit_identical();
}

#[test]
fn a_capture_after_any_frame_restores_and_continues_bit_for_bit() {
    super::stage_histories::a_capture_after_any_frame_restores_and_continues_bit_for_bit();
}

#[test]
fn a_snapshot_whose_condition_word_breaks_the_equality_is_refused() {
    super::stage_histories::a_snapshot_whose_condition_word_breaks_the_equality_is_refused();
}

#[test]
fn a_repeated_timestamp_keeps_the_hold_and_settles_on_its_own_sample() {
    super::stage_histories::a_repeated_timestamp_keeps_the_hold_and_settles_on_its_own_sample();
}

#[test]
fn a_development_snapshot_left_with_its_condition_true_after_the_hold_is_refused() {
    super::stage_histories::a_development_snapshot_left_with_its_condition_true_after_the_hold_is_refused();
}

#[test]
fn a_snapshot_whose_next_event_time_is_past_one_hold_is_refused() {
    super::stage_histories::a_snapshot_whose_next_event_time_is_past_one_hold_is_refused();
}

#[test]
fn a_snapshot_whose_stage_or_thresholds_the_block_cannot_write_is_refused() {
    super::stage_histories::a_snapshot_whose_stage_or_thresholds_the_block_cannot_write_is_refused(
    );
}

#[test]
fn a_snapshot_latched_behind_a_far_past_next_event_time_is_refused() {
    super::stage_histories::a_snapshot_latched_behind_a_far_past_next_event_time_is_refused();
}

#[test]
fn a_resealed_latch_fails_even_at_its_own_clock_on_either_sign() {
    super::stage_histories::a_resealed_latch_fails_even_at_its_own_clock_on_either_sign();
}

#[test]
fn four_weeks_offline_preserve_stage_edges_across_named_slot_and_blob_paths() {
    super::stage_histories::four_weeks_offline_preserve_stage_edges_across_named_slot_and_blob_paths();
}

#[test]
fn infinite_deadline_is_not_a_latch_and_checked_restore_still_refuses_it() {
    super::stage_histories::infinite_deadline_is_not_a_latch_and_checked_restore_still_refuses_it();
}
