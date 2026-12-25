//! Compiled-schedule blobs of programs compiled for a declared frame period (issue #1313).
//!
//! [`compiled_for`] needs no engine that declares one: it takes a blob the facade wrote, builds the
//! same blocks again for a period with `RegistryEntry::build` and encodes them. The rest of the
//! program does not depend on the period. `declared_frame_period.rs` holds what an engine with a
//! period writes to it.
//!
//! One such blob is checked in, at [`golden_path`], outside the 46 catalog goldens and the
//! determinism matrix. `blob_goldens.rs` owns and blesses it, and `oce-graph`'s `blob_execution`
//! test runs it against the `no_std` build.

#![allow(dead_code)]

use std::path::PathBuf;

use oce_blocks::{Block, FramePeriod, lookup};
use oce_graph::blob::{BlobSource, Decoded, decode, encode};

/// The class whose state length depends on the declared period.
pub(crate) const WINDOW: &str = "CDL.Reals.MovingAverage";

/// The catalog fixtures that hold a [`WINDOW`], smallest blob first.
pub(crate) const WINDOWED: [&str; 3] = [
    "multizone_vav_relief_fan",
    "multizone_vav_return_fan_direct_pressure",
    "multizone_vav_relief_fan_group",
];

/// The fixture of the checked-in declared blob: one window of 300 s.
pub(crate) const GOLDEN_FIXTURE: &str = WINDOWED[0];

/// The period of the checked-in declared blob, in seconds.
pub(crate) const GOLDEN_SECONDS: f64 = 10.0;

pub(crate) fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/blob_declared_period.oceb")
}

pub(crate) fn period(seconds: f64) -> FramePeriod {
    FramePeriod::from_seconds(seconds).unwrap()
}

/// The blocks of `decoded`, built again for `frame_period`.
pub(crate) fn blocks_for(
    decoded: &Decoded<'_>,
    frame_period: Option<FramePeriod>,
) -> Vec<Box<dyn Block>> {
    decoded
        .model
        .blocks
        .iter()
        .map(|block| {
            lookup(&block.class_iri)
                .unwrap()
                .build(&block.params, frame_period)
        })
        .collect()
}

/// The blob of the program in `blob`, compiled for `frame_period` instead.
pub(crate) fn compiled_for(blob: &[u8], frame_period: Option<FramePeriod>) -> Vec<u8> {
    let decoded = decode(blob).unwrap();
    encode(&BlobSource {
        blocks: &blocks_for(&decoded, frame_period),
        frame_period,
        ..decoded.source()
    })
    .unwrap()
}
