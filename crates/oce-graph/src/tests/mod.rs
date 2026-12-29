//! BUILD and TICK tests for `oce-graph`.

mod build_schedule;
mod checked_frames;
mod checked_held_inputs;
mod common;
mod constructed_budget;
mod continuous_loop;
mod continuous_loop_oracle;
mod continuous_loop_work;
mod edge_counter_feedthrough;
mod error_texts;
mod event_plan;
mod feedthrough_stateful;
mod frame_driver;
mod integrator_loop_cut;
mod mixed_feedthrough_block_loop;
mod numeric_corpus;
mod numeric_faults;
mod overflowed_period_blob;
mod pid_feedthrough;
mod schedule_forms;
mod schedule_work;
mod state_budget;
mod tick_eval;
mod topo_oracle;

use common::*;
