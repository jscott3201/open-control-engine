//! `CDL.Routing` Boolean-family algebraic blocks.
//!
//! These classes lower CDL Boolean vector and matrix connectors to flattened scalar ports at BUILD
//! time. Matrix outputs use row-major lowering: `y[row, col]` is emitted as `row * nin + col`,
//! with both source dimensions zero-based after lowering.

use alloc::borrow::Cow;
use alloc::vec::Vec;

use oce_model::Value;

use crate::constructed::{buffer_words, index_buffer_words};
use crate::{
    Block, BlockKind, BlockSignature, Ctx, EventSignal, FeedthroughInputs, MAX_RESOLVED_PORT_WIDTH,
    PortKind, PortShape, ResolvedBlockSignature, read_bool, read_int,
};

use crate::warning_budget::EXTRACTOR_WARNING;

fn bool_kinds(width: usize) -> Vec<PortKind> {
    PortShape::new(PortKind::Boolean, width).to_kinds()
}

fn bounded_product_width(left: usize, right: usize) -> usize {
    left.checked_mul(right)
        .filter(|width| *width <= MAX_RESOLVED_PORT_WIDTH)
        .unwrap_or(0)
}

/// `CDL.Routing.BooleanExtractSignal` extracts a parameter-selected Boolean vector.
///
/// The block is stateless `[A]`. Source validation requires every `extract[i]` to be in `1..=nin`
/// and treats out-of-range selectors as a hard initialization error. The hot path still degrades
/// deterministically for direct invalid construction by emitting `false` when no input exists or by
/// falling back to `u1` for an invalid selector. Duplicate selectors and `nout > nin` are valid
/// when all selectors are in range. No method panics.
#[derive(Clone, Debug, Default)]
pub struct BooleanExtractSignal {
    inputs: Vec<PortKind>,
    outputs: Vec<PortKind>,
    extract: Vec<usize>,
}

impl BooleanExtractSignal {
    pub(crate) fn new(nin: usize, nout: usize, extract: Vec<usize>) -> Self {
        let extract = (0..nout)
            .map(|idx| extract.get(idx).copied().unwrap_or(idx + 1))
            .collect();
        Self {
            inputs: bool_kinds(nin),
            outputs: bool_kinds(nout),
            extract,
        }
    }

    fn source_input_index(&self, out_idx: usize) -> Option<usize> {
        let one_based = *self.extract.get(out_idx)?;
        let idx = one_based.checked_sub(1)?;
        (idx < self.inputs.len()).then_some(idx)
    }
}

impl Block for BooleanExtractSignal {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Routing.BooleanExtractSignal",
            inputs: &[PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: false,
        };
        &SIG
    }

    fn resolved_signature(&self) -> ResolvedBlockSignature<'_> {
        ResolvedBlockSignature {
            class_path: self.signature().class_path,
            inputs: Cow::Borrowed(self.inputs.as_slice()),
            outputs: Cow::Borrowed(self.outputs.as_slice()),
        }
    }

    fn constructed_words(&self) -> usize {
        buffer_words(&self.inputs) + buffer_words(&self.outputs) + index_buffer_words(&self.extract)
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Logic
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        self.source_input_index(out_idx) == Some(in_idx)
    }

    fn feedthrough_inputs(&self, out_idx: usize) -> FeedthroughInputs {
        self.source_input_index(out_idx)
            .map_or(FeedthroughInputs::NONE, FeedthroughInputs::single)
    }

    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        for out_idx in 0..self.outputs.len() {
            let y = self
                .source_input_index(out_idx)
                .or_else(|| (!self.inputs.is_empty()).then_some(0))
                .is_some_and(|in_idx| read_bool(inputs, in_idx));
            emit(out_idx, Value::Boolean(y));
        }
    }
}

/// `CDL.Routing.BooleanExtractor` selects one Boolean vector element by runtime integer index.
///
/// The block is stateless `[A]`. Source behavior warns, clamps `index` into `1..=nin`, and emits
/// the selected input. Because the selected Boolean input is runtime-dependent, feedthrough is
/// conservative from `index` and every resolved `u[i]` to `y`. Direct construction with `nin=0`
/// emits `false` and warns instead of panicking; load-time validation rejects that source-invalid
/// shape.
#[derive(Clone, Debug, Default)]
pub struct BooleanExtractor {
    inputs: Vec<PortKind>,
    nin: usize,
}

impl BooleanExtractor {
    pub(crate) fn new(nin: usize) -> Self {
        let mut inputs = Vec::with_capacity(nin.saturating_add(1));
        inputs.push(PortKind::Integer);
        PortShape::new(PortKind::Boolean, nin).extend_kinds(&mut inputs);
        Self { inputs, nin }
    }
}

impl Block for BooleanExtractor {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Routing.BooleanExtractor",
            inputs: &[PortKind::Integer, PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: false,
        };
        &SIG
    }

    fn resolved_signature(&self) -> ResolvedBlockSignature<'_> {
        static OUTPUTS: [PortKind; 1] = [PortKind::Boolean];
        ResolvedBlockSignature {
            class_path: self.signature().class_path,
            inputs: Cow::Borrowed(self.inputs.as_slice()),
            outputs: Cow::Borrowed(&OUTPUTS),
        }
    }

    fn constructed_words(&self) -> usize {
        buffer_words(&self.inputs)
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Logic
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        out_idx == 0 && in_idx < self.inputs.len()
    }

    fn feedthrough_inputs(&self, out_idx: usize) -> FeedthroughInputs {
        if out_idx == 0 {
            FeedthroughInputs::All
        } else {
            FeedthroughInputs::NONE
        }
    }

    fn step_algebraic(&self, ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let index = read_int(inputs, 0);
        if self.nin == 0 {
            ctx.warn(
                self.signature().class_path,
                crate::RuntimeWarningCode::ExtractorEmpty,
                EXTRACTOR_WARNING,
            );
            emit(0, Value::Boolean(false));
            return;
        }

        let clamped = if index < 1 {
            1
        } else {
            usize::try_from(index)
                .ok()
                .filter(|idx| *idx <= self.nin)
                .unwrap_or(self.nin)
        };
        if usize::try_from(index).ok() != Some(clamped) {
            ctx.warn(
                self.signature().class_path,
                crate::RuntimeWarningCode::ExtractorIndexClamped,
                EXTRACTOR_WARNING,
            );
        }
        emit(0, Value::Boolean(read_bool(inputs, clamped)));
    }
}

/// `CDL.Routing.BooleanScalarReplicator` fills a Boolean vector with one scalar input.
///
/// The block is stateless `[A]`, feeds the scalar input through to every resolved output, and emits
/// no outputs when `nout=0`. No method panics.
#[derive(Clone, Debug, Default)]
pub struct BooleanScalarReplicator {
    outputs: Vec<PortKind>,
}

impl BooleanScalarReplicator {
    pub(crate) fn new(nout: usize) -> Self {
        Self {
            outputs: bool_kinds(nout),
        }
    }
}

impl Block for BooleanScalarReplicator {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Routing.BooleanScalarReplicator",
            inputs: &[PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: false,
        };
        &SIG
    }

    fn resolved_signature(&self) -> ResolvedBlockSignature<'_> {
        ResolvedBlockSignature {
            class_path: self.signature().class_path,
            inputs: Cow::Borrowed(self.signature().inputs),
            outputs: Cow::Borrowed(self.outputs.as_slice()),
        }
    }

    fn constructed_words(&self) -> usize {
        buffer_words(&self.outputs)
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Logic
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        in_idx == 0 && out_idx < self.outputs.len()
    }

    fn feedthrough_inputs(&self, out_idx: usize) -> FeedthroughInputs {
        if out_idx < self.outputs.len() {
            FeedthroughInputs::single(0)
        } else {
            FeedthroughInputs::NONE
        }
    }

    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let u = read_bool(inputs, 0);
        for out_idx in 0..self.outputs.len() {
            emit(out_idx, Value::Boolean(u));
        }
    }
}

/// `CDL.Routing.BooleanVectorFilter` emits Boolean vector elements whose structural mask is true.
///
/// Source validation requires `nout == count_true(msk)`. Missing `msk_i` values default to `true`.
/// The block preserves input declaration order and feeds only the selected `u[i]` through to each
/// corresponding output. Direct invalid construction emits `false` for outputs without a selected
/// source input rather than panicking.
#[derive(Clone, Debug, Default)]
pub struct BooleanVectorFilter {
    inputs: Vec<PortKind>,
    outputs: Vec<PortKind>,
    selected: Vec<usize>,
}

impl BooleanVectorFilter {
    pub(crate) fn new(nin: usize, nout: usize, mask: Vec<bool>) -> Self {
        // Counted first, so the kept buffer is allocated once at its exact length.
        let is_selected = |idx: &usize| mask.get(*idx).copied().unwrap_or(true);
        let mut selected = Vec::with_capacity((0..nin).filter(is_selected).count());
        selected.extend((0..nin).filter(is_selected));
        Self {
            inputs: bool_kinds(nin),
            outputs: bool_kinds(nout),
            selected,
        }
    }
}

impl Block for BooleanVectorFilter {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Routing.BooleanVectorFilter",
            inputs: &[],
            outputs: &[],
            stateful: false,
        };
        &SIG
    }

    fn resolved_signature(&self) -> ResolvedBlockSignature<'_> {
        ResolvedBlockSignature {
            class_path: self.signature().class_path,
            inputs: Cow::Borrowed(self.inputs.as_slice()),
            outputs: Cow::Borrowed(self.outputs.as_slice()),
        }
    }

    fn constructed_words(&self) -> usize {
        buffer_words(&self.inputs)
            + buffer_words(&self.outputs)
            + index_buffer_words(&self.selected)
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Logic
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        self.selected.get(out_idx).copied() == Some(in_idx)
    }

    fn feedthrough_inputs(&self, out_idx: usize) -> FeedthroughInputs {
        match self.selected.get(out_idx) {
            Some(&input) if input < self.inputs.len() => FeedthroughInputs::single(input),
            _ => FeedthroughInputs::NONE,
        }
    }

    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        for out_idx in 0..self.outputs.len() {
            let y = self
                .selected
                .get(out_idx)
                .filter(|idx| **idx < self.inputs.len())
                .is_some_and(|idx| read_bool(inputs, *idx));
            emit(out_idx, Value::Boolean(y));
        }
    }
}

/// `CDL.Routing.BooleanVectorReplicator` fills each output matrix row with the input vector.
///
/// The block is stateless `[A]`. `y[nout,nin]` is flattened row-major, so output port
/// `row * nin + col` depends on input `u[col]`. `nin=0` or `nout=0` resolves to no outputs.
/// Product widths above [`MAX_RESOLVED_PORT_WIDTH`] resolve to zero outputs for direct construction;
/// load-time validation rejects those parameters before scheduling.
#[derive(Clone, Debug, Default)]
pub struct BooleanVectorReplicator {
    inputs: Vec<PortKind>,
    outputs: Vec<PortKind>,
    nin: usize,
}

impl BooleanVectorReplicator {
    pub(crate) fn new(nin: usize, nout: usize) -> Self {
        let output_width = bounded_product_width(nin, nout);
        Self {
            inputs: bool_kinds(nin),
            outputs: bool_kinds(output_width),
            nin,
        }
    }
}

impl Block for BooleanVectorReplicator {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Routing.BooleanVectorReplicator",
            inputs: &[PortKind::Boolean],
            outputs: &[PortKind::Boolean],
            stateful: false,
        };
        &SIG
    }

    fn resolved_signature(&self) -> ResolvedBlockSignature<'_> {
        ResolvedBlockSignature {
            class_path: self.signature().class_path,
            inputs: Cow::Borrowed(self.inputs.as_slice()),
            outputs: Cow::Borrowed(self.outputs.as_slice()),
        }
    }

    fn constructed_words(&self) -> usize {
        buffer_words(&self.inputs) + buffer_words(&self.outputs)
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn event_signal(&self) -> EventSignal {
        EventSignal::Logic
    }

    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        self.nin != 0 && out_idx < self.outputs.len() && out_idx % self.nin == in_idx
    }

    fn feedthrough_inputs(&self, out_idx: usize) -> FeedthroughInputs {
        match out_idx.checked_rem(self.nin) {
            Some(input) if out_idx < self.outputs.len() && input < self.inputs.len() => {
                FeedthroughInputs::single(input)
            }
            _ => FeedthroughInputs::NONE,
        }
    }

    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        if self.nin == 0 {
            return;
        }
        for out_idx in 0..self.outputs.len() {
            emit(
                out_idx,
                Value::Boolean(read_bool(inputs, out_idx % self.nin)),
            );
        }
    }
}
