//! Checked refusal and retry against the private Stage image.
use super::divide_stage::{frame, loaded};
use oce_api::{
    ExecutionMode, NumericFault, NumericKind, NumericOrigin, NumericPass, NumericSite, OcError,
};
#[test]
fn divide_at_the_stage_deadline_is_retryable_and_both_capture_paths_keep_the_last_acceptance() {
    for named in [false, true] {
        let mut checked = loaded(ExecutionMode::Checked);
        let mut reference = loaded(ExecutionMode::Reference);
        let initial = frame(&mut checked, named, 0.0, 0.0, 1.0).unwrap();
        assert_eq!(initial, (1, 0, vec!["first".into(), "second".into()]));
        assert_eq!(
            initial,
            frame(&mut reference, named, 0.0, 0.0, 1.0).unwrap()
        );
        let before = checked.state_snapshot().unwrap();
        let words = checked.verification_words().to_vec();
        assert_eq!(words.len(), 8);
        assert_eq!(words[1], 1.0_f64.to_bits(), "Stage's deadline");
        assert!(matches!(frame(&mut checked, named, 1.0, 1.0, 0.0),
            Err(OcError::Numeric { subject: Some(subject), fault: NumericFault {
                kind: NumericKind::PositiveInfinity, origin: NumericOrigin::Block {
                    class: "CDL.Reals.Divide", pass: NumericPass::Emit, site: NumericSite::Output(0), ..
                }, ..
            }}) if &*subject == "urn:seq#divide"));
        assert_eq!(checked.verification_words(), words);
        assert_eq!(
            checked.state_snapshot().unwrap().as_bytes(),
            before.as_bytes()
        );
        let checkpoint = checked.checkpoint().unwrap();
        let expected = frame(&mut reference, named, 1.0, 0.8, 1.0).unwrap();
        assert_eq!(expected.0, 2);
        assert_eq!(frame(&mut checked, named, 1.0, 0.8, 1.0).unwrap(), expected);
        let mut rewind = loaded(ExecutionMode::Reference);
        rewind.restore_checkpoint(&checkpoint).unwrap();
        assert_eq!(
            rewind.state_snapshot().unwrap().as_bytes(),
            before.as_bytes()
        );
        assert_eq!(checked.verification_words(), reference.verification_words());
    }
}
