//! The tune-at-rest guard for value-dependent structure: an edit whose value changes what the frozen
//! schedule was derived from is refused (issue #768).
//!
//! `resume` re-instantiates the edited blocks but never recomputes the schedule (R-PARAM-3), so a
//! parameter whose *value* changes a block's dependence on its inputs would leave a schedule built
//! for the old shape. `ParamRule::Structural` covers parameters whose every edit does that (`nin`,
//! `rowMax`); this guard covers a parameter that does it only for some values, such as
//! `PIDWithReset.controllerType`: in the PI and PID modes `trigger` feeds through to `y`, in the P
//! and PD modes it does not (design note `reset-timing.md`, decision 10), and P mode, holding no
//! state, reads it when it fires while PD reads it never.
//!
//! A list with values that a load refuses is judged as well, with the held values in place of the
//! refused ones (issue #1370). What that says holds for every correction of the refused values
//! because one parameter alone decides the shape of a class that has such a parameter. A class
//! where two decide it together needs another rule there; `params_schedule_shape_tests.rs` fails
//! for such a class.

use oce_blocks::{Block, BlockKind, lookup};
use oce_model::{BlockId, ParamTable};

use crate::engine::Engine;

/// What a block's place in the frozen schedule is derived from: its port counts, which inputs
/// feed through to which outputs (the connector feedthrough DAG), which inputs it reads when it
/// fires (the block-level emit-before order: every input of an `[A]` block, the feeding-through
/// inputs of an `[S]` block), each input's event role (the loop diagnostic's remedy), and what the
/// event plan was derived from (issue #800): the inputs that take the settled-value rule and what
/// the block's outputs are to an event input's cone.
/// `kind()` and `state_len` enter only through the reads-at-emit set: `resume` re-allocates state.
#[derive(PartialEq, Eq)]
struct ScheduleShape {
    inputs: usize,
    outputs: usize,
    feeds_through: Vec<bool>,
    reads_at_emit: Vec<bool>,
    event_roles: Vec<Option<oce_blocks::EventInputRole>>,
    settled_inputs: Vec<usize>,
    event_signal: oce_blocks::EventSignal,
}

impl ScheduleShape {
    /// Derive the shape of `block`. `O(inputs × outputs)` calls of `feeds_through`.
    fn of(block: &dyn Block) -> Self {
        let signature = block.resolved_signature();
        let (inputs, outputs) = (signature.inputs.len(), signature.outputs.len());
        let mut feeds_through = Vec::with_capacity(inputs.saturating_mul(outputs));
        let mut reads_at_emit = Vec::with_capacity(inputs);
        let mut event_roles = Vec::with_capacity(inputs);
        let algebraic = block.kind() == BlockKind::Algebraic;
        for input in 0..inputs {
            let mut any = false;
            for output in 0..outputs {
                let feeds = block.feeds_through(input, output);
                any |= feeds;
                feeds_through.push(feeds);
            }
            reads_at_emit.push(algebraic || any);
            event_roles.push(block.event_input_role(input));
        }
        Self {
            inputs,
            outputs,
            feeds_through,
            reads_at_emit,
            event_roles,
            settled_inputs: block.settled_event_inputs().to_vec(),
            event_signal: block.event_signal(),
        }
    }
}

impl Engine {
    /// Whether `params`, the table of `block` with every pending edit and the new values in place,
    /// would change the block's [`ScheduleShape`] from the one the frozen schedule was built for.
    /// For new values that a load refuses, `params` has the held ones in their place.
    ///
    /// The reference is the block instance the engine runs now. Every accepted edit keeps that
    /// shape (this guard refuses the others), so it is the shape of the instance the schedule was
    /// built from. The candidate is the block as `resume` would instantiate it, through the same
    /// registry constructor. The constructed budget is not charged here: no parameter `set_param`
    /// accepts sizes a block's buffers (the sizing parameters are `Structural`), and `resume`
    /// still charges the whole model. Cost per call, and one call covers every edit that a list
    /// makes to the block: one constructor call (`O(table size)` for a
    /// class with settable table elements) and `O(inputs × outputs)` `feeds_through` calls for
    /// each of the two instances.
    /// The trial instance is no larger than the live one: the parameters that size a block are
    /// `Structural`, so `set_param` never stages a different size. Never panics: a constructor
    /// accepts any parameter table, a value that a load refuses included, and degrades an invalid
    /// value to its documented default. `hostile_parameters.rs` in `oce-blocks` holds that for
    /// every class, because the blob decoder builds blocks from values nobody validated.
    pub(super) fn changes_schedule_shape(&self, block: BlockId, params: &ParamTable) -> bool {
        let BlockId(block_index) = block;
        let (Some(instance), Some(current)) = (
            self.model.blocks.get(block_index as usize),
            self.blocks.get(block_index as usize),
        ) else {
            return false;
        };
        let Some(entry) = lookup(&instance.class_iri) else {
            return false;
        };
        let candidate = entry.build(params, self.frame_period);
        ScheduleShape::of(current.as_ref()) != ScheduleShape::of(candidate.as_ref())
    }
}
