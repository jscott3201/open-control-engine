//! Frame schedules for the catalog corpus and the Stage clock-boundary fixture.

use oce_model::{Value, ValueType};

use crate::{STAGE_HOLDS, frame_schedule};

#[derive(Clone, Copy)]
pub enum Schedule {
    Catalog,
    StageHolds,
}

impl Schedule {
    pub fn for_fixture(name: &str) -> Self {
        if name == STAGE_HOLDS {
            Self::StageHolds
        } else {
            Self::Catalog
        }
    }

    pub fn frames(self) -> u32 {
        match self {
            Self::Catalog => frame_schedule::TICKS,
            Self::StageHolds => 9,
        }
    }

    pub fn time(self, k: u32) -> f64 {
        match self {
            Self::Catalog => frame_schedule::time_at(k),
            Self::StageHolds => (0..k).fold(0.0, |t, _| t + 0.1),
        }
    }

    pub fn input(
        self,
        ty: ValueType,
        min: Option<&Value>,
        max: Option<&Value>,
        slot: usize,
        k: u32,
    ) -> Value {
        match self {
            Self::Catalog => frame_schedule::input_value(ty, min, max, slot, k),
            Self::StageHolds => Value::Real(if k < 6 { 0.8 } else { 0.2 }),
        }
    }
}

#[test]
fn the_recorded_firings_cover_both_sides_of_the_summed_clock_boundary() {
    #[cfg(oce_state_verification)]
    use crate::{artifact, determinism_dir};
    use crate::{fixture_bytes, trace};

    let schedule = Schedule::StageHolds;
    let (mut facade, blob, inputs) =
        trace::run_facade(&fixture_bytes(STAGE_HOLDS), schedule).unwrap();
    let (entry, run_digest) = trace::run_entry(&mut facade, &blob, &inputs, schedule).unwrap();
    trace::compare_facade(STAGE_HOLDS, &facade, &entry).unwrap();

    // The 0.3 s hold first fires one ulp past expiry. Re-arming there sets a deadline one
    // ulp *after* frame 6; the tolerance makes the output fall on frame 6 rather than 7.
    let time = |k: usize| f64::from_bits(entry.frames[k].time);
    assert_eq!(time(3), 0.3_f64.next_up());
    assert_eq!(time(6).next_up(), time(3) + 0.3);
    for (block, expected) in [
        ("onGrid", [0, 0, 0, 2, 2, 2, 1, 1, 1]),
        ("offGrid", [0, 0, 0, 0, 2, 2, 2, 2, 1]),
    ] {
        let path = format!("http://example.org#stage_holds.{block}Y");
        let slot = entry
            .outputs
            .iter()
            .position(|p| *p == path)
            .unwrap_or_else(|| panic!("missing boundary output {path}: {:?}", entry.outputs));
        let actual: Vec<_> = entry
            .frames
            .iter()
            .map(|f| f.outputs[slot].as_integer().unwrap())
            .collect();
        assert_eq!(actual, expected, "{block}");
    }

    #[cfg(not(oce_state_verification))]
    let _ = run_digest;

    // Only the local blessing run writes these two Stage pins. The full round trip always
    // reads them, including when replaying another architecture's recording.
    if oce_bless::enabled("OCE_BLESS_FRAME_DIGESTS") {
        #[cfg(not(oce_state_verification))]
        panic!("blessing requires private state verification");
        #[cfg(oce_state_verification)]
        {
            let dir = determinism_dir();
            std::fs::write(
                dir.join(format!("{STAGE_HOLDS}.trace.tsv")),
                artifact::render(STAGE_HOLDS, &blob, &entry),
            )
            .unwrap();
            std::fs::write(
                dir.join(format!("{STAGE_HOLDS}.digest.tsv")),
                format!("{STAGE_HOLDS}\t{run_digest}\n"),
            )
            .unwrap();
        }
    }
}
