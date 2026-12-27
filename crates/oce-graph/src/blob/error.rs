//! The typed refusals of the blob codec. Plain `Copy` enums carrying static labels, indices, byte
//! offsets and hashes, never formatted text; `Display` exists only under `std`, so a firmware
//! decode path need not link `core::fmt` for its errors.

use oce_blocks::FramePeriod;

use super::EngineVersion;

/// Why [`decode()`](super::decode()) refused a blob, or [`encode()`](super::encode()) refused a
/// source. [`inspect()`](super::inspect()) refuses with the same type: every variant up to
/// [`NonzeroFlags`](Self::NonzeroFlags) as the decoder does, then only
/// [`UnknownClass`](Self::UnknownClass) and [`InstanceMismatch`](Self::InstanceMismatch) with
/// [`InstanceField::ClassIndex`]. Any other refusal of the decoder it reports beside the summary,
/// in [`Summary::decode_refusal`](super::Summary::decode_refusal).
///
/// The variants up to [`NonzeroFlags`](Self::NonzeroFlags) are listed in the decoder's refusal
/// order, so a blob with several header defects reports the first of them in this list.
/// [`Malformed`](Self::Malformed) is listed once although its faults are found at three points:
/// a short input or a wrong magic before the format, a total length that differs from the input
/// after the engine version, and every structural fault after the flags. From
/// [`UnknownClass`](Self::UnknownClass) on, variants are grouped by the
/// [`decode()`](super::decode()) step that raises them (steps 7 to 10), not ordered within a step.
/// Step 7 checks classes one at a time and then blocks one at a time, so of two faults there the
/// one met first wins, whichever is listed first. For example, a duplicated parameter in any
/// block wins over an unused class, which is checked after the last block. Indices are positions
/// in the blob's own lists (class, block, connection, input, output, schedule position); offsets
/// are absolute byte offsets into the blob.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BlobError {
    /// The input is larger than [`MAX_BLOB_BYTES`](super::MAX_BLOB_BYTES).
    #[non_exhaustive]
    TooLarge {
        /// The input length in bytes.
        length: u64,
        /// The limit in bytes.
        limit: u64,
    },
    /// The bytes do not have the blob's structure (see [`MalformedFault`]).
    #[non_exhaustive]
    Malformed {
        /// Byte offset of the field at which the structure failed.
        offset: u32,
        /// What was wrong at that offset.
        fault: MalformedFault,
    },
    /// The format version is not the one this build supports (older or newer alike).
    #[non_exhaustive]
    UnsupportedFormat {
        /// The version in the blob.
        found: u16,
        /// The only version this build accepts.
        supported: u16,
    },
    /// The encoder's engine version differs from this build's. Checked straight after the format,
    /// so a blob another engine version wrote reports this whatever its length, trailer or body
    /// hold; a corrupted version field reports the version it now spells.
    #[non_exhaustive]
    EngineVersionMismatch {
        /// The version in the blob.
        found: EngineVersion,
        /// This build's version.
        expected: EngineVersion,
    },
    /// The CRC-32C trailer does not match the bytes before it: corruption in flash, transfer or
    /// storage. Not tamper evidence; anyone can recompute it.
    #[non_exhaustive]
    IntegrityMismatch {
        /// The trailer value in the blob.
        stored: u32,
        /// The CRC-32C computed over the bytes before the trailer.
        computed: u32,
    },
    /// The execution profile is not the one this build runs.
    #[non_exhaustive]
    UnsupportedProfile {
        /// The profile in the blob.
        found: u16,
        /// The only profile this build accepts.
        supported: u16,
    },
    /// The reserved header flags are not zero.
    #[non_exhaustive]
    NonzeroFlags {
        /// The flags in the blob.
        flags: u16,
    },
    /// The blob records another declared frame period than the caller asked for. Only the entries
    /// that take a period raise it ([`Executable::from_blob_declared`] and
    /// [`CheckedExecutable::from_blob_declared`]): after the whole structural pass, before any
    /// block is built. `None` is "not declared", on either side.
    ///
    /// [`Executable::from_blob_declared`]: super::Executable::from_blob_declared
    /// [`CheckedExecutable::from_blob_declared`]: super::CheckedExecutable::from_blob_declared
    #[non_exhaustive]
    FramePeriodMismatch {
        /// The period in the blob.
        recorded: Option<FramePeriod>,
        /// The period the caller asked for.
        requested: Option<FramePeriod>,
    },
    /// A class path is not registered in this build.
    #[non_exhaustive]
    UnknownClass {
        /// Index into the blob's class list.
        class: u32,
    },
    /// A class's signature hash differs from this build's for the same class path.
    #[non_exhaustive]
    ClassSignatureMismatch {
        /// Index into the blob's class list.
        class: u32,
        /// This build's hash for the class.
        expected: u64,
        /// The hash the blob carries.
        found: u64,
    },
    /// A class in the class list is used by no instance.
    #[non_exhaustive]
    UnusedClass {
        /// Index into the blob's class list.
        class: u32,
    },
    /// An instance carries two parameters with the same name.
    #[non_exhaustive]
    DuplicateParameter {
        /// The block id.
        block: u32,
        /// Index of the second occurrence in the block's parameter list.
        parameter: u32,
    },
    /// A parameter's name is one its block's class does not declare: neither a scalar parameter of
    /// the class nor an element of one of its arrays in the canonical spelling (issue #748). No
    /// block reads such a name, so the value would be dropped and the block built on its default.
    /// Load refuses those; a blob never carries one.
    #[non_exhaustive]
    UndeclaredParameter {
        /// The block id.
        block: u32,
        /// Index in the block's parameter list.
        parameter: u32,
    },
    /// A Real parameter is NaN or infinite (load refuses those; a blob never carries one).
    #[non_exhaustive]
    NonFiniteParameter {
        /// The block id.
        block: u32,
        /// Index in the block's parameter list.
        parameter: u32,
    },
    /// A parameter holds a value its class's catalog type does not admit: a Real on an Integer
    /// parameter, an Integer past 2^53 on a Real one, an enumeration value of another class, an
    /// ordinal naming no member (issue #734). Load refuses those; a blob never carries one.
    #[non_exhaustive]
    ParameterKindMismatch {
        /// The block id.
        block: u32,
        /// Index in the block's parameter list.
        parameter: u32,
    },
    /// A parameter names an array or matrix element outside its class's shape (issue #772): an
    /// index of zero, an element past its vector's resolved length (`k_3` on a `MultiSum` of
    /// `nin = 2`), an offset past its table's output count, or a matrix cell that leaves the
    /// rectangle its largest row and column span unfilled (`table_3_2` on a two-row `TimeTable`).
    /// The load gate refuses such an element by its extent rules; a blob never carries one.
    /// `parameter` is the first such element, judged once every parameter of the block is read
    /// and before the block is built from them.
    #[non_exhaustive]
    ElementOutsideShape {
        /// The block id.
        block: u32,
        /// Index in the block's parameter list.
        parameter: u32,
    },
    /// An Enum value names a class path this build does not know.
    #[non_exhaustive]
    UnknownEnumClass {
        /// Byte offset of the value.
        offset: u32,
    },
    /// An Enum value's ordinal is outside `1..=members` of its class.
    #[non_exhaustive]
    EnumOrdinalOutOfRange {
        /// Byte offset of the value.
        offset: u32,
        /// The ordinal in the blob.
        ordinal: u32,
    },
    /// A constructed instance disagrees with what the blob carries for it.
    #[non_exhaustive]
    InstanceMismatch {
        /// The block id.
        block: u32,
        /// The field that disagrees.
        field: InstanceField,
    },
    /// A connector id in an instance's port lists is not one of `0..C` exactly once.
    #[non_exhaustive]
    InvalidConnector {
        /// The connector id.
        connector: u32,
        /// What was wrong with it.
        fault: ConnectorFault,
    },
    /// A boundary input record is inconsistent with the model.
    #[non_exhaustive]
    InvalidInput {
        /// Index in the input list.
        input: u32,
        /// What was wrong with it.
        fault: InputFault,
    },
    /// A connection is not a well-typed output-to-input edge between two blocks.
    #[non_exhaustive]
    InvalidConnection {
        /// Index in the connection list.
        connection: u32,
        /// What was wrong with it.
        fault: ConnectionFault,
    },
    /// An input connector has neither a connection driver nor a boundary input.
    #[non_exhaustive]
    UndrivenInput {
        /// The connector id.
        connector: u32,
    },
    /// A boundary output record is inconsistent with the model.
    #[non_exhaustive]
    InvalidOutput {
        /// Index in the output list.
        output: u32,
        /// What was wrong with it.
        fault: OutputFault,
    },
    /// The block order is not a permutation of the blocks, or it violates emit-before under this
    /// build's own `feeds_through`.
    #[non_exhaustive]
    InvalidSchedule {
        /// Position in the schedule list.
        position: u32,
        /// What was wrong at that position.
        fault: ScheduleFault,
    },
    /// A feedback loop closes through the state of a continuous block: a cycle of the model's
    /// Real connectors runs through the `u → y` state edge of a `CDL.Reals.IntegratorWithReset`
    /// or a `CDL.Reals.MovingAverage`, with no `CDL.Discrete.*` block on it (issue #1208). The
    /// load refuses such a model with `BuildError::ContinuousLoop`, so no encoder writes one; the
    /// decoder makes the same check after the schedule's. The check reads each block's
    /// [`Block::feedthrough_inputs`](oce_blocks::Block::feedthrough_inputs) description rather
    /// than every input-output pair, so for the registry's classes, the only ones a blob can
    /// name, it costs time linear in the connectors and blocks, however wide a block is.
    #[non_exhaustive]
    ContinuousLoop {
        /// The lowest block id among the state-edge blocks that lie on a continuous loop, when
        /// the model has several loops or one loop through several such blocks (a decoded
        /// block's declaration order is its id, and the load names the block first in
        /// declaration order).
        block: u32,
    },
    /// The model's state regions exceed [`MAX_STATE_WORDS`](crate::MAX_STATE_WORDS) words, or the
    /// allocator refused the in-budget buffer.
    #[non_exhaustive]
    StateTooLarge {
        /// The first block (id order) at which the budget is crossed.
        block: u32,
        /// Words requested through that block, saturated at `u64::MAX`.
        requested: u64,
    },
    /// The constructed blocks hold more than
    /// [`MAX_CONSTRUCTED_WORDS`](crate::MAX_CONSTRUCTED_WORDS) words outside their state regions
    /// (tables, gain matrices, resolved port kinds: whatever their constructors sized from the
    /// blob's parameters). Raised in step 7, the moment the block that crosses the budget is
    /// constructed and before any of its fields is compared, so it wins over that block's kind,
    /// state length, arity and connector faults and over every later block and step.
    #[non_exhaustive]
    ConstructedTooLarge {
        /// The first block (id order) at which the budget is crossed.
        block: u32,
        /// Words held by the blocks through that block, saturated at `u64::MAX`.
        requested: u64,
    },
    /// A stateful block's freshly initialized state words differ from the CRC the encoder carried.
    #[non_exhaustive]
    InitialStateMismatch {
        /// The block id.
        block: u32,
        /// The CRC-32C the blob carries.
        expected: u32,
        /// The CRC-32C of this build's initial state.
        found: u32,
    },
    /// The encoder cannot represent its source (encoder only).
    #[non_exhaustive]
    Unencodable {
        /// The block, connector, input or output index the fault names (0 when none applies).
        index: u32,
        /// What cannot be encoded.
        fault: EncodeFault,
    },
}

/// The structural defects [`BlobError::Malformed`] distinguishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MalformedFault {
    /// The input ends inside a field (or is shorter than a header and trailer).
    Truncated,
    /// The first four bytes are not `OCEB`.
    BadMagic,
    /// The header's total length differs from the input length.
    LengthMismatch,
    /// A section id is not the next one in the fixed order 1 to 5. After section 5 only the
    /// optional section 6 may follow, once; anything else there is
    /// [`TrailingBytes`](Self::TrailingBytes).
    SectionId,
    /// A section's declared payload length runs past the trailer, or section 6's is not the eight
    /// bytes of one period.
    SectionLength,
    /// The frame period in section 6 is not a legal one: zero, negative, infinite or NaN
    /// ([`oce_blocks::FramePeriod`]).
    FramePeriod,
    /// A count is larger than the remaining bytes could hold at the minimum record size.
    CountExceedsInput,
    /// A port list is longer than any registered class can resolve
    /// ([`oce_blocks::MAX_RESOLVED_ARITY`]).
    ArityTooLarge,
    /// A string is not valid UTF-8 (the offset is that of the first invalid byte).
    InvalidUtf8,
    /// A tag byte (value, value type, optional, Boolean, block kind) is not in its table.
    InvalidTag,
    /// A list is out of its canonical order or repeats an entry.
    NotCanonical,
    /// Bytes remain after a section's records, or between the last section and the trailer.
    TrailingBytes,
}

/// The instance field [`BlobError::InstanceMismatch`] names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum InstanceField {
    /// The class index is outside the class list.
    ClassIndex,
    /// The carried kind differs from the constructed block's.
    Kind,
    /// The carried state word count differs from the constructed block's.
    StateLen,
    /// A stateless instance carries a nonzero state CRC.
    StateCrc,
    /// The input arity differs from the constructed block's resolved signature.
    InputArity,
    /// The output arity differs from the constructed block's resolved signature.
    OutputArity,
}

/// What [`BlobError::InvalidConnector`] found wrong with a connector id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConnectorFault {
    /// The id is not below the carried connector count.
    OutOfRange,
    /// The id appears in a second port list.
    Duplicated,
    /// The id appears in no port list.
    Missing,
}

/// What [`BlobError::InvalidConnection`] found wrong with a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConnectionFault {
    /// An endpoint id is not below the connector count.
    OutOfRange,
    /// The producer is not an output connector.
    ProducerNotOutput,
    /// The consumer is not an input connector.
    ConsumerNotInput,
    /// Producer and consumer carry different port kinds.
    KindMismatch,
    /// Producer and consumer belong to the same block.
    SameBlock,
    /// The consumer is also a boundary input target.
    ConsumerIsInputTarget,
    /// The consumer already has a driver (consumer ids repeat).
    MultipleDrivers,
}

/// What [`BlobError::InvalidInput`] found wrong with a boundary input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum InputFault {
    /// The input's type is Enum, which validation makes unreachable.
    EnumType,
    /// The input has no fan-out target.
    NoTargets,
    /// A target id is not below the connector count.
    TargetOutOfRange,
    /// A target is not an input connector.
    TargetNotInput,
    /// A target's port kind differs from the input's type.
    TargetTypeMismatch,
    /// A target is already the target of another boundary input.
    TargetShared,
    /// A bound's type differs from the input's type, or the type admits no bound.
    BoundTypeMismatch,
    /// A Real bound is NaN or infinite, or the lower bound exceeds the upper bound.
    InvalidBound,
}

/// What [`BlobError::InvalidOutput`] found wrong with a boundary output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OutputFault {
    /// The source id is not below the connector count.
    SourceOutOfRange,
    /// The source is not an output connector.
    SourceNotOutput,
    /// Another output has the same path.
    DuplicatePath,
}

/// What [`BlobError::InvalidSchedule`] found wrong with the block order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScheduleFault {
    /// The schedule's length differs from the block count.
    CountMismatch,
    /// A scheduled id is not a block.
    BlockOutOfRange,
    /// A block is scheduled twice.
    Duplicate,
    /// A block is scheduled before the producer of an input it reads at emit time.
    EmitBefore,
}

/// What [`BlobError::Unencodable`] found the encoder cannot represent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EncodeFault {
    /// A count or length does not fit a `u32`.
    CountOverflow,
    /// The block list and block instances differ in length.
    BlockCountMismatch,
    /// A block or connector id differs from its arena position.
    IdNotDense,
    /// A port names a connector outside the arena.
    ConnectorOutOfRange,
    /// A connector's value type differs from its block's port kind.
    ConnectorTypeMismatch,
    /// A stateful block's state length differs from the one its class gives for the block's
    /// parameters and the source's frame period: the block was built for another period, or from
    /// other parameters.
    StateLengthMismatch,
    /// An Enum value's class has no canonical descriptor.
    UnknownEnumClass,
    /// A Real parameter is NaN or infinite.
    NonFiniteParameter,
    /// Two inputs share a path.
    DuplicateInputPath,
    /// An input bound is a non-finite Real, or its lower bound exceeds its upper bound.
    InvalidInputBound,
}

#[cfg(feature = "std")]
impl core::fmt::Display for BlobError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TooLarge { length, limit } => {
                write!(f, "blob of {length} bytes exceeds the {limit}-byte limit")
            }
            Self::Malformed { offset, fault } => {
                write!(f, "malformed blob at byte {offset}: {fault:?}")
            }
            Self::UnsupportedFormat { found, supported } => write!(
                f,
                "unsupported blob format version {found}; this build supports only {supported}"
            ),
            Self::EngineVersionMismatch { found, expected } => write!(
                f,
                "blob encoded by engine {}.{}.{}; this build is {}.{}.{}",
                found.major,
                found.minor,
                found.patch,
                expected.major,
                expected.minor,
                expected.patch
            ),
            Self::IntegrityMismatch { stored, computed } => write!(
                f,
                "blob CRC-32C mismatch: trailer {stored:#010x}, computed {computed:#010x}"
            ),
            Self::UnsupportedProfile { found, supported } => write!(
                f,
                "unsupported execution profile {found}; this build runs only {supported}"
            ),
            Self::NonzeroFlags { flags } => {
                write!(f, "reserved blob flags {flags:#06x} are not zero")
            }
            Self::FramePeriodMismatch {
                recorded,
                requested,
            } => {
                f.write_str("the blob's frame period is ")?;
                period(f, *recorded)?;
                f.write_str("; the requested one is ")?;
                period(f, *requested)
            }
            Self::UnknownClass { class } => write!(f, "class {class} is not registered"),
            Self::ClassSignatureMismatch {
                class,
                expected,
                found,
            } => write!(
                f,
                "class {class} signature hash {found:#018x} differs from this build's {expected:#018x}"
            ),
            Self::UnusedClass { class } => write!(f, "class {class} is used by no instance"),
            Self::DuplicateParameter { block, parameter } => {
                write!(f, "block {block} parameter {parameter} repeats a name")
            }
            Self::UndeclaredParameter { block, parameter } => write!(
                f,
                "block {block} parameter {parameter} has a name its class does not declare"
            ),
            Self::NonFiniteParameter { block, parameter } => {
                write!(f, "block {block} parameter {parameter} is not finite")
            }
            Self::ParameterKindMismatch { block, parameter } => write!(
                f,
                "block {block} parameter {parameter} holds a value its catalog type does not admit"
            ),
            Self::ElementOutsideShape { block, parameter } => write!(
                f,
                "block {block} parameter {parameter} names an element outside its class's shape"
            ),
            Self::UnknownEnumClass { offset } => {
                write!(f, "enum value at byte {offset} names an unknown class")
            }
            Self::EnumOrdinalOutOfRange { offset, ordinal } => write!(
                f,
                "enum value at byte {offset} has ordinal {ordinal} outside its class"
            ),
            Self::InstanceMismatch { block, field } => {
                write!(
                    f,
                    "block {block} disagrees with its constructed instance: {field:?}"
                )
            }
            Self::InvalidConnector { connector, fault } => {
                write!(f, "connector {connector}: {fault:?}")
            }
            Self::InvalidInput { input, fault } => write!(f, "input {input}: {fault:?}"),
            Self::InvalidConnection { connection, fault } => {
                write!(f, "connection {connection}: {fault:?}")
            }
            Self::UndrivenInput { connector } => {
                write!(
                    f,
                    "input connector {connector} has no driver and no boundary input"
                )
            }
            Self::InvalidOutput { output, fault } => write!(f, "output {output}: {fault:?}"),
            Self::InvalidSchedule { position, fault } => {
                write!(f, "schedule position {position}: {fault:?}")
            }
            Self::ContinuousLoop { block } => write!(
                f,
                "a feedback loop closes through the state of continuous block {block}; this \
                 build does not run loops closed through continuous blocks"
            ),
            Self::StateTooLarge { block, requested } => write!(
                f,
                "run state of {requested} words through block {block} exceeds the supported maximum"
            ),
            Self::ConstructedTooLarge { block, requested } => write!(
                f,
                "constructed blocks hold {requested} words through block {block}, over the supported maximum"
            ),
            Self::InitialStateMismatch {
                block,
                expected,
                found,
            } => write!(
                f,
                "block {block} initial state CRC {found:#010x} differs from the carried {expected:#010x}"
            ),
            Self::Unencodable { index, fault } => {
                write!(f, "cannot encode (index {index}): {fault:?}")
            }
        }
    }
}

/// A declared period in seconds, or that there is none. `{:?}` keeps an extreme period short
/// (`1e300`), and prints the number that reads back to the same bits.
#[cfg(feature = "std")]
fn period(f: &mut core::fmt::Formatter<'_>, period: Option<FramePeriod>) -> core::fmt::Result {
    match period {
        Some(period) => write!(f, "{:?} s", period.seconds()),
        None => f.write_str("not declared"),
    }
}

#[cfg(feature = "std")]
impl core::error::Error for BlobError {}
