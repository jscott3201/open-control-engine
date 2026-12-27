//! The text of each error case whose field had no name before issue #1387, as it was recorded
//! before it got one. A host logs these texts, so a name must not change them.
//!
//! None of these errors implements `Error`, so none reports a cause, and the two of a blob have no
//! text of their own: a host prints the error in the field.

use crate::blob::{BlobError, CheckedBlobError, CheckedStateWordsError, StateWordsRefusal};
use crate::frame::{
    CheckedFrameError, CheckedLoadError, FrameRefusal, NumericFault, NumericKind, NumericOrigin,
};

const FAULT: NumericFault = NumericFault {
    kind: NumericKind::Nan,
    origin: NumericOrigin::BoundaryInput { slot: 3 },
};
const FAULT_TEXT: &str = "NaN at boundary input 3";

#[test]
fn a_checked_error_keeps_the_text_of_the_error_in_it() {
    let admission = CheckedFrameError::Admission {
        source: FrameRefusal::InputType { slot: 2 },
    };
    assert_eq!(admission.to_string(), "input slot 2: type mismatch");
    assert_eq!(
        CheckedFrameError::Numeric { source: FAULT }.to_string(),
        FAULT_TEXT
    );
    assert_eq!(
        CheckedLoadError::Numeric { source: FAULT }.to_string(),
        FAULT_TEXT
    );
}

#[test]
fn a_host_reads_the_error_in_a_checked_error_of_a_blob() {
    let blob = |error: &CheckedBlobError| match error {
        CheckedBlobError::Decode { source: cause } => cause.to_string(),
        CheckedBlobError::Checked { source: cause } => cause.to_string(),
    };
    let too_large = BlobError::TooLarge {
        length: 9,
        limit: 8,
    };
    assert_eq!(
        blob(&CheckedBlobError::Decode { source: too_large }),
        "blob of 9 bytes exceeds the 8-byte limit"
    );
    assert_eq!(
        blob(&CheckedBlobError::Checked {
            source: CheckedLoadError::Reservation,
        }),
        "could not reserve checked execution storage"
    );

    let words = |error: &CheckedStateWordsError| match error {
        CheckedStateWordsError::Structural { source: cause } => cause.to_string(),
        CheckedStateWordsError::Numeric { source: cause } => cause.to_string(),
    };
    assert_eq!(
        words(&CheckedStateWordsError::Structural {
            source: StateWordsRefusal::NoStateContract { block: 4 },
        }),
        "block 4 has no registered state contract"
    );
    assert_eq!(
        words(&CheckedStateWordsError::Numeric { source: FAULT }),
        FAULT_TEXT
    );
}
