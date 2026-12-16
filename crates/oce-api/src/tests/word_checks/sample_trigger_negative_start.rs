//! Live arena checks on the same histories as the grouped facade tests.

#[test]
fn a_run_from_before_zero_repeats_bit_for_bit() {
    super::negative_start::a_run_from_before_zero_repeats_bit_for_bit();
}

#[test]
fn the_decoded_blob_runs_the_same_frames_before_zero() {
    super::negative_start::the_decoded_blob_runs_the_same_frames_before_zero();
}

#[test]
fn a_capture_before_zero_restores_and_continues_bit_for_bit() {
    super::negative_start::a_capture_before_zero_restores_and_continues_bit_for_bit();
}
