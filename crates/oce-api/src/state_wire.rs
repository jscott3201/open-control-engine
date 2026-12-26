//! Checked little-endian primitives for the bytes of a state snapshot and of a program manifest.

use std::cell::Cell;
use std::ops::RangeInclusive;
use std::rc::Rc;

use sha2::{Digest, Sha256};

use crate::state::EngineStateError;

const MAX_DECODE_ALLOCATION_BYTES: usize =
    crate::state::MAX_SNAPSHOT_BYTES as usize * 2 + 8 * 1024 * 1024;
const DECODE_INPUT_EXPANSION: usize = 16;

#[derive(Clone)]
pub(crate) struct DecodeBudget {
    remaining: Rc<Cell<usize>>,
}

impl DecodeBudget {
    pub(crate) fn for_input(input_bytes: usize) -> Self {
        Self {
            remaining: Rc::new(Cell::new(
                input_bytes
                    .saturating_mul(DECODE_INPUT_EXPANSION)
                    .min(MAX_DECODE_ALLOCATION_BYTES),
            )),
        }
    }

    fn claim(&self, bytes: usize, offset: u64, detail: &str) -> Result<(), EngineStateError> {
        let remaining = self.remaining.get();
        let Some(next) = remaining.checked_sub(bytes) else {
            return Err(EngineStateError::MalformedSnapshot {
                offset,
                detail: format!("{detail} exceeds the snapshot decode-allocation budget"),
            });
        };
        self.remaining.set(next);
        Ok(())
    }
}

/// Where a [`Writer`] sends what it writes. The writer counts every byte, whatever the sink does
/// with it.
pub(crate) trait Sink {
    /// Take `bytes`, which follow the `position` bytes written before them.
    fn take(&mut self, position: usize, bytes: &[u8]);
}

/// Counted, and nothing else.
pub(crate) struct Count;

impl Sink for Count {
    fn take(&mut self, _position: usize, _bytes: &[u8]) {}
}

/// Held up to `MAX_SNAPSHOT_BYTES`. What lies past the cap goes nowhere, and
/// [`Writer::finish`] refuses the total.
impl Sink for Vec<u8> {
    fn take(&mut self, position: usize, bytes: &[u8]) {
        // The position only grows, so once one write is dropped every later one is.
        if position.saturating_add(bytes.len()) <= crate::state::MAX_SNAPSHOT_BYTES as usize {
            self.extend_from_slice(bytes);
        }
    }
}

/// Hashed and not held. **Every byte counts, however many there are**: a cap here would give one
/// digest to two texts that differ past it.
impl Sink for Sha256 {
    fn take(&mut self, _position: usize, bytes: &[u8]) {
        self.update(bytes);
    }
}

/// Copied into a buffer the caller lends. What does not fit goes nowhere, and the caller compares
/// [`Writer::position`] with the length it lent.
impl Sink for &mut [u8] {
    fn take(&mut self, position: usize, bytes: &[u8]) {
        let end = position.saturating_add(bytes.len());
        if let Some(target) = self.get_mut(position..end) {
            target.copy_from_slice(bytes);
        }
    }
}

pub(crate) struct Writer<S> {
    sink: S,
    logical_len: usize,
}

impl Writer<Vec<u8>> {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self::over(Vec::with_capacity(
            capacity.min(crate::state::MAX_SNAPSHOT_BYTES as usize),
        ))
    }

    /// The bytes written.
    ///
    /// # Errors
    /// [`EngineStateError::SnapshotTooLarge`] with the whole length past `MAX_SNAPSHOT_BYTES`.
    pub(crate) fn finish(self) -> Result<Vec<u8>, EngineStateError> {
        crate::state::enforce_size(self.logical_len)?;
        Ok(self.sink)
    }
}

impl<S: Sink> Writer<S> {
    /// A writer into `sink`, which holds nothing yet.
    pub(crate) fn over(sink: S) -> Self {
        Self {
            sink,
            logical_len: 0,
        }
    }

    /// The bytes written so far, those a sink dropped included.
    pub(crate) fn position(&self) -> usize {
        self.logical_len
    }

    /// The sink, with everything it took.
    pub(crate) fn into_sink(self) -> S {
        self.sink
    }

    pub(crate) fn u8(&mut self, value: u8) {
        self.bytes(&[value]);
    }

    pub(crate) fn u16(&mut self, value: u16) {
        self.bytes(&value.to_le_bytes());
    }

    pub(crate) fn u32(&mut self, value: u32) {
        self.bytes(&value.to_le_bytes());
    }

    pub(crate) fn i64(&mut self, value: i64) {
        self.bytes(&value.to_le_bytes());
    }

    pub(crate) fn u64(&mut self, value: u64) {
        self.bytes(&value.to_le_bytes());
    }

    pub(crate) fn string(&mut self, value: &str) -> Result<(), EngineStateError> {
        let length =
            u32::try_from(value.len()).map_err(|_| EngineStateError::SnapshotTooLarge {
                actual_bytes: u64::try_from(value.len()).unwrap_or(u64::MAX),
                max_bytes: crate::state::MAX_SNAPSHOT_BYTES,
            })?;
        self.u32(length);
        self.bytes(value.as_bytes());
        Ok(())
    }

    pub(crate) fn bytes(&mut self, value: &[u8]) {
        self.sink.take(self.logical_len, value);
        self.logical_len = self.logical_len.saturating_add(value.len());
    }
}

/// The budget of a reader that may not allocate. It has no `claim`, and the methods of [`Reader`]
/// that allocate exist only with a [`DecodeBudget`], so a walk that only borrows cannot start to
/// allocate without changing its type.
pub(crate) struct NoAllocation;

/// Checked reads of one byte range. Every length is compared with what is left before anything is
/// read, and an offset in a refusal counts from the start of the whole input.
pub(crate) struct Reader<'a, B = DecodeBudget> {
    bytes: &'a [u8],
    position: usize,
    base_offset: u64,
    budget: B,
}

impl<'a> Reader<'a, NoAllocation> {
    /// A reader that borrows from `bytes` and allocates nothing but the text of a refusal.
    pub(crate) fn borrowing(bytes: &'a [u8], base_offset: u64) -> Self {
        Self::new(bytes, base_offset, NoAllocation)
    }
}

impl<'a, B> Reader<'a, B> {
    pub(crate) fn new(bytes: &'a [u8], base_offset: u64, budget: B) -> Self {
        Self {
            bytes,
            position: 0,
            base_offset,
            budget,
        }
    }

    pub(crate) fn offset(&self) -> u64 {
        self.base_offset
            .saturating_add(u64::try_from(self.position).unwrap_or(u64::MAX))
    }

    pub(crate) fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.position)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.position == self.bytes.len()
    }

    pub(crate) fn u8(&mut self) -> Result<u8, EngineStateError> {
        Ok(self.take(1)?[0])
    }

    pub(crate) fn u16(&mut self) -> Result<u16, EngineStateError> {
        let bytes: [u8; 2] = self.take(2)?.try_into().expect("fixed-size slice");
        Ok(u16::from_le_bytes(bytes))
    }

    pub(crate) fn u32(&mut self) -> Result<u32, EngineStateError> {
        let bytes: [u8; 4] = self.take(4)?.try_into().expect("fixed-size slice");
        Ok(u32::from_le_bytes(bytes))
    }

    pub(crate) fn i64(&mut self) -> Result<i64, EngineStateError> {
        let bytes: [u8; 8] = self.take(8)?.try_into().expect("fixed-size slice");
        Ok(i64::from_le_bytes(bytes))
    }

    pub(crate) fn u64(&mut self) -> Result<u64, EngineStateError> {
        let bytes: [u8; 8] = self.take(8)?.try_into().expect("fixed-size slice");
        Ok(u64::from_le_bytes(bytes))
    }

    pub(crate) fn u128(&mut self) -> Result<u128, EngineStateError> {
        let bytes: [u8; 16] = self.take(16)?.try_into().expect("fixed-size slice");
        Ok(u128::from_le_bytes(bytes))
    }

    /// A text, borrowed. Its length is compared with `bounds`, and with what is left, before any
    /// of it is read.
    pub(crate) fn text(
        &mut self,
        bounds: RangeInclusive<usize>,
        what: &str,
    ) -> Result<&'a str, EngineStateError> {
        let length_offset = self.offset();
        let length = usize::try_from(self.u32()?).unwrap_or(usize::MAX);
        if !bounds.contains(&length) {
            return Err(EngineStateError::MalformedSnapshot {
                offset: length_offset,
                detail: format!(
                    "{what} is {length} bytes long, outside {} to {}",
                    bounds.start(),
                    bounds.end()
                ),
            });
        }
        let text_offset = self.offset();
        std::str::from_utf8(self.take(length)?).map_err(|error| {
            EngineStateError::MalformedSnapshot {
                offset: text_offset.saturating_add(error.valid_up_to() as u64),
                detail: "string is not valid UTF-8".into(),
            }
        })
    }

    pub(crate) fn slice(&mut self, length: usize) -> Result<&'a [u8], EngineStateError> {
        self.take(length)
    }

    pub(crate) fn bounded_count(
        &self,
        count: u64,
        minimum_bytes: usize,
        detail: &str,
    ) -> Result<usize, EngineStateError> {
        let count = usize::try_from(count).map_err(|_| EngineStateError::MalformedSnapshot {
            offset: self.offset(),
            detail: format!("{detail} does not fit usize"),
        })?;
        let minimum = count.checked_mul(minimum_bytes).ok_or_else(|| {
            EngineStateError::MalformedSnapshot {
                offset: self.offset(),
                detail: format!("{detail} byte count overflows"),
            }
        })?;
        if minimum > self.remaining() {
            return Err(EngineStateError::MalformedSnapshot {
                offset: self.offset(),
                detail: format!("{detail} exceeds remaining input"),
            });
        }
        Ok(count)
    }

    pub(crate) fn malformed<T>(&self, detail: impl Into<String>) -> Result<T, EngineStateError> {
        Err(EngineStateError::MalformedSnapshot {
            offset: self.offset(),
            detail: detail.into(),
        })
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], EngineStateError> {
        let end = self.position.checked_add(length).ok_or_else(|| {
            EngineStateError::MalformedSnapshot {
                offset: self.offset(),
                detail: "byte range overflows".into(),
            }
        })?;
        let value = self.bytes.get(self.position..end).ok_or_else(|| {
            EngineStateError::MalformedSnapshot {
                offset: self.offset(),
                detail: "unexpected end of snapshot".into(),
            }
        })?;
        self.position = end;
        Ok(value)
    }
}

/// What only a reader with a budget may do: allocate.
impl Reader<'_, DecodeBudget> {
    pub(crate) fn string(&mut self) -> Result<String, EngineStateError> {
        let length_offset = self.offset();
        let value = self.text(0..=crate::state::MAX_SNAPSHOT_BYTES as usize, "string")?;
        self.claim_allocation(value.len(), "string allocation")?;
        let mut owned = String::new();
        owned
            .try_reserve_exact(value.len())
            .map_err(|_| EngineStateError::MalformedSnapshot {
                offset: length_offset,
                detail: "string allocation exceeds available resources".into(),
            })?;
        owned.push_str(value);
        Ok(owned)
    }

    pub(crate) fn bounded_vec<T>(
        &self,
        count: usize,
        minimum_encoded_bytes: usize,
        detail: &str,
    ) -> Result<Vec<T>, EngineStateError> {
        let allocation = count.checked_mul(std::mem::size_of::<T>()).ok_or_else(|| {
            EngineStateError::MalformedSnapshot {
                offset: self.offset(),
                detail: format!("{detail} allocation size overflows"),
            }
        })?;
        let minimum_input = count.checked_mul(minimum_encoded_bytes).ok_or_else(|| {
            EngineStateError::MalformedSnapshot {
                offset: self.offset(),
                detail: format!("{detail} input size overflows"),
            }
        })?;
        if minimum_input > self.remaining() {
            return Err(EngineStateError::MalformedSnapshot {
                offset: self.offset(),
                detail: format!("{detail} exceeds remaining input"),
            });
        }
        let allocation_ratio = std::mem::size_of::<T>()
            .max(1)
            .div_ceil(minimum_encoded_bytes.max(1));
        let allocation_budget = self
            .remaining()
            .saturating_mul(allocation_ratio)
            .min(crate::state::MAX_SNAPSHOT_BYTES as usize);
        if allocation > allocation_budget {
            return Err(EngineStateError::MalformedSnapshot {
                offset: self.offset(),
                detail: format!("{detail} allocation exceeds its bounded input budget"),
            });
        }
        self.claim_allocation(allocation, detail)?;
        let mut values = Vec::new();
        values
            .try_reserve_exact(count)
            .map_err(|_| EngineStateError::MalformedSnapshot {
                offset: self.offset(),
                detail: format!("{detail} allocation failed"),
            })?;
        Ok(values)
    }

    pub(crate) fn claim_allocation(
        &self,
        bytes: usize,
        detail: &str,
    ) -> Result<(), EngineStateError> {
        self.budget.claim(bytes, self.offset(), detail)
    }

    pub(crate) fn push<T>(
        &self,
        values: &mut Vec<T>,
        value: T,
        detail: &str,
    ) -> Result<(), EngineStateError> {
        if values.len() == values.capacity() {
            return Err(EngineStateError::MalformedSnapshot {
                offset: self.offset(),
                detail: format!("{detail} exceeded its bounded allocation"),
            });
        }
        values.push(value);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoded_vector_allocation_cannot_exceed_the_snapshot_cap() {
        let reader = Reader::new(&[], 0, DecodeBudget::for_input(0));
        let count = crate::state::MAX_SNAPSHOT_BYTES as usize / 1024 + 1;
        assert!(matches!(
            reader.bounded_vec::<[u8; 1024]>(count, 1, "hostile vector"),
            Err(EngineStateError::MalformedSnapshot { .. })
        ));
    }

    #[test]
    fn readers_share_one_input_scaled_allocation_budget() {
        let bytes = [0; 256];
        let budget = DecodeBudget::for_input(bytes.len());
        for _ in 0..DECODE_INPUT_EXPANSION {
            let reader = Reader::new(&bytes, 0, budget.clone());
            reader
                .bounded_vec::<[u8; 256]>(1, 256, "shared vector")
                .unwrap();
        }
        let reader = Reader::new(&bytes, 0, budget);
        assert!(matches!(
            reader.bounded_vec::<[u8; 256]>(1, 256, "shared vector"),
            Err(EngineStateError::MalformedSnapshot { .. })
        ));
    }
}
