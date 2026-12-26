//! The inputs one output of a resolved block feeds through from, described in constant space
//! ([`FeedthroughInputs`], answered by [`Block::feedthrough_inputs`]).
//!
//! [`Block::feeds_through`] answers one `(input, output)` pair. A search over a model's
//! dependence graph that asked it of every pair would cost the block's inputs times its outputs,
//! which for a width-driven routing class is quadratic in its ports while its edges are linear:
//! `CDL.Routing.RealExtractSignal` with `nin = nout = n` has `n²` pairs and `n` edges. A
//! description lets such a search follow each edge once, and lets it pass the edges of an output
//! every input feeds through to ([`FeedthroughInputs::All`]) through one shared vertex per block
//! instead of one edge per pair.

use crate::Block;

/// The inputs output `out_idx` of a resolved block feeds through from, as
/// [`Block::feedthrough_inputs`] describes them: always exactly the inputs `i` below the resolved
/// input count for which [`Block::feeds_through`]`(i, out_idx)` is true, in a form whose size does
/// not grow with the block's width.
///
/// `#[non_exhaustive]`: a reader treats a variant it does not know as [`FeedthroughInputs::Scan`].
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedthroughInputs {
    /// Every input of the block, the empty set when it has none.
    All,
    /// The `count` inputs `first`, `first + step`, …, `first + (count - 1) × step`, ascending:
    /// `step` is at least 1 whenever `count` exceeds 1, and every listed input is below the
    /// resolved input count. `count == 0` is no input.
    Strided {
        /// The lowest input index listed.
        first: usize,
        /// The distance between two consecutive listed inputs.
        step: usize,
        /// How many inputs are listed.
        count: usize,
    },
    /// Not described: the caller asks [`Block::feeds_through`] of each input. What the trait's
    /// default answers, right for every class whose port count is fixed.
    Scan,
}

impl FeedthroughInputs {
    /// No input: the output feeds through from nothing.
    pub const NONE: Self = Self::Strided {
        first: 0,
        step: 1,
        count: 0,
    };

    /// Exactly the one input `input`.
    #[must_use]
    pub const fn single(input: usize) -> Self {
        Self::Strided {
            first: input,
            step: 1,
            count: 1,
        }
    }

    /// The inputs this description lists, in ascending order, for a block with `inputs` resolved
    /// inputs, asking `block` itself for a [`FeedthroughInputs::Scan`]. Read as `oce-graph`'s
    /// continuous-loop search reads it: a [`FeedthroughInputs::Strided`] with a zero step lists
    /// `first` once, however large `count` is, and the list ends at the first input at or past
    /// `inputs`, which is never yielded.
    ///
    /// BUILD draws the edges of an output through this, and tests and audits read a description
    /// through it. Bounded whatever the description: it yields at most `inputs` items and takes at
    /// most `inputs + 1` steps, so a hostile `count` costs nothing. For
    /// [`FeedthroughInputs::All`] that is every input for each output that answers it, so a search
    /// that wants the description's cost bound reads that variant itself. Never panics.
    pub fn listed<'a>(
        self,
        block: &'a dyn Block,
        out_idx: usize,
        inputs: usize,
    ) -> impl Iterator<Item = usize> + 'a {
        let (first, step, count, scan) = match self {
            Self::All => (0, 1, inputs, false),
            Self::Strided { first, step, count } => {
                // A zero step names one input, as the search reads it; any other step makes the
                // list strictly ascending, so the `inputs` cut below ends it within `inputs + 1`.
                let count = if step == 0 { count.min(1) } else { count };
                (first, step, count, false)
            }
            Self::Scan => (0, 1, inputs, true),
        };
        (0..count)
            .map_while(move |k| {
                k.checked_mul(step)
                    .and_then(|offset| first.checked_add(offset))
            })
            .take_while(move |&input| input < inputs)
            .filter(move |&input| !scan || block.feeds_through(input, out_idx))
    }
}
