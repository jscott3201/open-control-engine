//! The `oce-vocab` integration suite, one binary: the generator of `data/generated.json` and its
//! regenerate-and-diff test, coverage against the catalog in both directions, the curation
//! rules, the strict-JSON and agent-text properties of both files and what bounds a read of
//! them, the unit cross-check against the vendored Modelica sources, and the curated notes and
//! the rendered parameter ranges held against the engine.

#[path = "../../../../../tests/expected_error.rs"]
mod expected_error;
expected_error::comparable!(oce_vocab::VocabError);
mod generator;
mod support;
mod widths;

mod agent_text;
mod coverage;
mod curation;
mod declared_units;
mod derivative_time_range;
mod engine_agreement;
mod freshness;
mod ranges;
mod reader_bounds;
mod strict_json;
