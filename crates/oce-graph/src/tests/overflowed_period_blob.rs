//! A `VariablePulse` whose adjusted period overflows, in a decoded blob. A load refuses its hold time
//! (issue #1428), but the decoder applies no class limits, so a blob can still hold it.

use super::checked_frames::{blob, same_frame};
use super::*;
use crate::blob::{CheckedExecutable, Executable};
use crate::frame::{
    CheckedFrameError, NumericFault, NumericKind, NumericOrigin, NumericPass, NumericSite,
};
use Value::{Boolean, Real};

/// The longest hold time of which 2.02 times is finite.
const LONGEST: f64 = 8.899470964664929e307;

fn pulse(period: f64, hold: f64) -> Vec<u8> {
    let params = [("period", Real(period)), ("minTruFalHol", Real(hold))];
    blob(&[("CDL.Logical.VariablePulse", &params)])
}

fn output<'a>(executable: &'a Executable<'_>) -> &'a Value {
    let decoded = executable.decoded();
    &decoded.state.values[decoded.model.blocks[0].outputs[0].0 as usize]
}

#[test]
fn a_decoded_pulse_with_an_overflowed_period_stays_off_in_reference_and_has_no_checked_frame() {
    let times = [0.0, 1.0, 1e9];
    for (period, hold) in [(4.0, LONGEST.next_up()), (1.79e308, 8.95e307)] {
        let bytes = pulse(period, hold);
        let untouched = Executable::from_blob(&bytes).unwrap();
        let mut reference = Executable::from_blob(&bytes).unwrap();
        let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
        for time in times {
            let input = [Real(1.0)];
            reference
                .execute_frame(time, &input, &NoopDiagnostics)
                .unwrap();
            assert!(output(&reference).bit_eq(&Boolean(false)), "at {time}");
            let refused = checked.execute_frame(time, &input, &NoopDiagnostics);
            let Err(CheckedFrameError::Numeric {
                source: NumericFault { kind, origin },
            }) = refused
            else {
                panic!("{hold:e} at {time}: {refused:?}");
            };
            assert_eq!(kind, NumericKind::PositiveInfinity);
            let NumericOrigin::Block {
                index: 0,
                class: "CDL.Logical.VariablePulse",
                pass: NumericPass::Emit,
                site: site @ NumericSite::Expression(_),
                ..
            } = origin
            else {
                panic!("{origin:?}");
            };
            assert_eq!(site.to_string(), "expression minimum-cycle-period");
            // No frame was accepted.
            same_frame(&checked.live, &untouched);
        }
    }
    // One double lower the period is finite, and both run.
    let bytes = pulse(4.0, LONGEST);
    let mut reference = Executable::from_blob(&bytes).unwrap();
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    for time in times {
        let input = [Real(1.0)];
        reference
            .execute_frame(time, &input, &NoopDiagnostics)
            .unwrap();
        checked
            .execute_frame(time, &input, &NoopDiagnostics)
            .unwrap();
        assert!(output(&reference).bit_eq(&Boolean(true)), "at {time}");
        same_frame(&checked.live, &reference);
    }
}
