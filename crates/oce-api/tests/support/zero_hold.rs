//! Zero-duration Stage latching above the clock resolution limit.
use super::{
    stage_epoch::{MODES, P, load},
    stage_frames::{DOCUMENT, frame},
};
pub(crate) fn signed_zero_holds_still_latch_on_an_epoch_too_large_for_one_second() {
    for mode in MODES {
        for hold in ["0.0", "-0.0"] {
            let mut engine = load(mode, &DOCUMENT.replace("\"1.0\"", &format!("\"{hold}\"")));
            for (u, y) in [(0.0, 0), (0.8, 2), (-1.0, 2)] {
                assert_eq!(frame(&mut engine, P, u), y);
            }
            super::observations::latched(&engine);
            engine.state_snapshot().unwrap();
        }
    }
}
