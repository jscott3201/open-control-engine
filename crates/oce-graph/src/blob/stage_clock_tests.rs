//! Old blob engines could stand at a clock that new admission cannot reach.

use super::{
    Executable, StateWordsRefusal,
    checked::{CheckedExecutable, CheckedStateWordsError},
};
use oce_blocks::NoopDiagnostics;
use oce_model::Value;

#[test]
fn old_same_clock_latches_are_refused_before_the_first_resumed_frame() {
    let bytes = include_bytes!("../../../../tests/fixtures/determinism/stage_holds.oceb");
    for t in [-1e300_f64, 1e300] {
        let mut reference = Executable::from_blob(bytes).unwrap();
        let mut checked = CheckedExecutable::from_blob(bytes).unwrap();
        let at = t.to_bits();
        // Seven words a stage: the previous time is the executable's own, set below.
        let good = [0, at, 0, 0, 0, 1, 0].repeat(2);
        let half = 0.5_f64.to_bits();
        let bad = [2, at, half, half, 1, 1, 1].repeat(2);
        for live in [&mut reference, &mut checked.live] {
            live.prev_t = Some(t);
            live.sequence = 1;
            live.decoded.state.t = t;
            live.decoded.state.words.copy_from_slice(&good);
        }
        let error = StateWordsRefusal::InvalidRegion { block: 0 };
        assert_eq!(reference.restore_state_words(&bad), Err(error));
        assert_eq!(
            checked.restore_state_words(&bad),
            Err(CheckedStateWordsError::Structural { source: error })
        );
        for live in [&reference, &checked.live] {
            assert_eq!(live.state_words(), good);
            assert_eq!(live.time(), Some(t));
            assert_eq!(live.sequence(), 1);
        }
        reference.restore_state_words(&good).unwrap();
        checked.restore_state_words(&good).unwrap();
        let input = &[Value::Real(0.8)];
        let refusal = crate::frame::FrameRefusal::ModelTimeUnrepresentable { now: t };
        assert_eq!(
            reference.execute_frame(t, input, &NoopDiagnostics),
            Err(refusal)
        );
        assert_eq!(
            checked.execute_frame(t, input, &NoopDiagnostics),
            Err(crate::frame::CheckedFrameError::Admission { source: refusal })
        );
        if t < 0.0 {
            reference
                .execute_frame(1000.0, input, &NoopDiagnostics)
                .unwrap();
            checked
                .execute_frame(1000.0, input, &NoopDiagnostics)
                .unwrap();
            assert_eq!(reference.state_words(), checked.state_words());
            assert_eq!(reference.state_words()[0], 2);
        }
    }
}
