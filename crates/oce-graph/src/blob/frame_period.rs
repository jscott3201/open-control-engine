//! Section 6, the one optional section: the frame period a program was compiled for
//! (`docs/design/declared-frame-period.md`, section 3).
//!
//! A declared period can change how many state words a `CDL.Reals.MovingAverage` holds. The blob
//! records it, so every decoder builds the blocks for the period the encoder's blocks were built
//! for. The blob of a program with no declared period has no section 6.

use oce_blocks::FramePeriod;

use super::Decoded;
use super::decode::build;
use super::error::{BlobError, MalformedFault};
use super::sections::{self, FRAME_PERIOD, section};
use super::wire::Reader;

/// The only payload length: one `u64`, the bits of the period in seconds.
const PAYLOAD_BYTES: usize = 8;

/// Read section 6 if it is what `body` holds next. Other bytes are left unread, and the caller
/// refuses them: nothing else may follow the I/O section.
///
/// # Errors
/// [`MalformedFault::SectionLength`] at the length field when the payload is not eight bytes or
/// runs past the trailer; [`MalformedFault::FramePeriod`] at the payload when its bits are not a
/// legal period; [`MalformedFault::Truncated`] when the length field itself is cut off.
pub(super) fn read(body: &mut Reader<'_>) -> Result<Option<FramePeriod>, BlobError> {
    let mut ahead = body.clone();
    if !matches!(ahead.u32(), Ok(FRAME_PERIOD)) {
        return Ok(None);
    }
    let length_at = ahead;
    let found = section(body, FRAME_PERIOD)?;
    if found.payload.len() != PAYLOAD_BYTES {
        return length_at.malformed(MalformedFault::SectionLength);
    }
    let bits_at = found.reader();
    match FramePeriod::from_seconds(f64::from_bits(found.reader().u64()?)) {
        Ok(period) => Ok(Some(period)),
        Err(_) => bits_at.malformed(MalformedFault::FramePeriod),
    }
}

/// [`decode()`](super::decode()) for a caller that knows which period it needs: refuse a blob that
/// records another one than `requested`, `None` being "not declared" on either side.
///
/// The comparison comes after the structural pass, so a malformed blob still reports
/// [`BlobError::Malformed`], and before any block is built.
pub(super) fn decode_declared(
    bytes: &[u8],
    requested: Option<FramePeriod>,
) -> Result<Decoded<'_>, BlobError> {
    let layout = sections::frame(bytes)?;
    let counts = sections::check_structure(&layout)?;
    let recorded = layout.frame_period;
    if recorded != requested {
        return Err(BlobError::FramePeriodMismatch {
            recorded,
            requested,
        });
    }
    build(&layout, &counts)
}
