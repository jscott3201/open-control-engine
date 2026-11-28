//! The emit-before check `resume` runs against the blocks it re-instantiates (issue #791).
//!
//! `resume` re-instantiates every block after `set_param` edits but keeps the frozen schedule
//! (R-PARAM-3), which is sound only while no edit changes which inputs a block reads when it
//! fires. `set_param` refuses the edits known to do that (`ParamRule::Structural`, and the
//! schedule-shape guard of issue #768), so this is defence in depth: a parameter whose value
//! changes a block's feedthrough and that neither of those knows about would otherwise run the
//! block before the producer of an input it now reads at emit, a stale read one frame late, or
//! run a feedback loop a fresh load refuses with `algebraic-loop`.
//!
//! The rule is the blob decoder's (`oce_graph::blob`, `InvalidSchedule { fault: EmitBefore }`):
//! for every connection into an input its consumer reads at emit time (every input of an `[A]`
//! block, the inputs of an `[S]` block that feed through to one of its outputs), the producer is
//! scheduled strictly earlier.

use oce_blocks::{Block, BlockKind};
use oce_model::{BlockId, ModelGraph};

/// The first block, in connection order, that `blocks` would run before the producer of an input
/// it reads at emit time under the block order `order`, or `None` when the order respects
/// emit-before for every connection.
///
/// `blocks` are indexed by block id, as the engine holds them, and `order` is a permutation of the
/// block ids (the frozen schedule's). A consumer `order` does not place, or a connector or block a
/// connection names out of range, is not judged (the load gate refuses such a model, and the
/// schedule was built from it); a producer `order` does not place never runs before anything.
/// Allocates one position per block and one flag per connector.
///
/// Cost: `O(blocks + connectors + connections)`, plus one
/// [`Block::feeds_through`] call for each input and output pair of every non-`[A]` block (the
/// sum over blocks of inputs × outputs), the work `oce_graph::compile` did for the same blocks.
/// Never panics.
pub(super) fn first_emit_before_violation(
    model: &ModelGraph,
    order: &[BlockId],
    blocks: &[Box<dyn Block>],
) -> Option<BlockId> {
    let mut position_of = vec![usize::MAX; model.blocks.len()];
    for (position, block) in order.iter().enumerate() {
        if let Some(slot) = position_of.get_mut(block.0 as usize) {
            *slot = position;
        }
    }
    // Whether each input connector is read when its block fires.
    let mut read_at_emit = vec![false; model.connectors.len()];
    for (instance, block) in model.blocks.iter().zip(blocks) {
        let algebraic = block.kind() == BlockKind::Algebraic;
        let outputs = instance.outputs.len();
        for (port, input) in instance.inputs.iter().enumerate() {
            let reads = algebraic || (0..outputs).any(|output| block.feeds_through(port, output));
            if reads && let Some(flag) = read_at_emit.get_mut(input.0 as usize) {
                *flag = true;
            }
        }
    }
    model.connections.iter().find_map(|connection| {
        if !read_at_emit
            .get(connection.to.0 as usize)
            .copied()
            .unwrap_or(false)
        {
            return None;
        }
        let owner =
            |id: oce_model::ConnectorId| model.connectors.get(id.0 as usize).map(|c| c.block);
        let (producer, consumer) = (owner(connection.from)?, owner(connection.to)?);
        let (Some(&from), Some(&to)) = (
            position_of.get(producer.0 as usize),
            position_of.get(consumer.0 as usize),
        ) else {
            return None;
        };
        (to != usize::MAX && from >= to).then_some(consumer)
    })
}
