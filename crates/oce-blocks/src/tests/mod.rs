//! Per-block tests for the native catalog: feedthrough classification, algebraic step semantics,
//! the loop-breakers' emit-then-latch cycle, registry resolution, and the kind every registered
//! class emits on each output.

pub(crate) mod clocked_region;
mod common;
mod contract;
mod emitted_output_inputs;
mod emitted_output_kinds;
mod emitted_output_probe_filter;
mod emitted_output_tables;
mod mixed_feedthrough_census;
mod mixed_feedthrough_grid;
mod primitive_contract;
mod routing_typed_contract;
mod sources_and_logical;
