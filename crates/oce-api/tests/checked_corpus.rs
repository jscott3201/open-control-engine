//! Compare the two public execution modes after every frame of the G36 corpus.

#[test]
fn all_catalog_frames_match_between_reference_and_checked_engines() {
    super::catalog_modes::all_catalog_frames_match_between_reference_and_checked_engines();
}

#[test]
fn checked_captures_at_load_continue_in_both_modes() {
    super::catalog_modes::checked_captures_at_load_continue_in_both_modes();
}

#[test]
fn reference_captures_at_load_continue_in_both_modes() {
    super::catalog_modes::reference_captures_at_load_continue_in_both_modes();
}

#[test]
fn running_checked_captures_continue_in_both_modes() {
    super::catalog_modes::running_checked_captures_continue_in_both_modes();
}

#[test]
fn running_reference_captures_continue_in_both_modes() {
    super::catalog_modes::running_reference_captures_continue_in_both_modes();
}
