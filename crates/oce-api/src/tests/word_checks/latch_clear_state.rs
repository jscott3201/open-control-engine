//! Live arena checks on the same histories as the grouped facade tests.

#[test]
fn the_stored_clr_is_carried_by_a_snapshot_taken_at_any_frame() {
    // The set output and the stored clear event must coexist.
    for count in
        super::latch_continuation::the_stored_clr_is_carried_by_a_snapshot_taken_at_any_frame(|e| {
            e.verification_words()
                .windows(2)
                .any(|pair| pair[0] == 1 && pair[1] & 2 == 2)
        })
    {
        assert!(count >= 4, "{count} captures held a set latch under clr");
    }
}

#[test]
fn the_blob_entry_keeps_the_same_event_words_and_outputs_at_every_frame() {
    super::latch_continuation::the_blob_entry_keeps_the_same_event_words_and_outputs_at_every_frame(
    );
}
