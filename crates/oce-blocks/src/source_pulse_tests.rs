use oce_model::determinism::CANONICAL_NAN_BITS;
use oce_model::{ParamTable, Value};

use super::{
    Block, BlockKind, Ctx, IntegerPulse, LogicalPulse, NoopDiagnostics, ParamRule, PortKind,
    RealPulse, Time, lookup,
};
use crate::pulse_lattice_tests::{
    LARGE_STARTS, Lattice, Misreads, NEAR_ZERO_STARTS, TICKS_PER_SECOND, lattices, runs,
};

fn out_at(block: &dyn Block, t: Time) -> Value {
    let diag = NoopDiagnostics;
    let cx = Ctx::new(t, &diag);
    let mut out = None;
    block.step_algebraic(&cx, &[], &mut |idx, val| {
        assert_eq!(idx, 0);
        out = Some(val);
    });
    out.expect("single-output source emits one value")
}

fn bool_trace(block: &dyn Block, times: &[Time]) -> Vec<bool> {
    times
        .iter()
        .map(|t| match out_at(block, *t) {
            Value::Boolean(y) => y,
            other => panic!("expected Boolean output, got {other:?}"),
        })
        .collect()
}

fn assert_real_trace(block: &dyn Block, cases: &[(Time, f64)]) {
    for &(t, want) in cases {
        let got = out_at(block, t);
        assert!(
            got.bit_eq(&Value::Real(want)),
            "t={t}: got {got:?}, want {want:?}"
        );
    }
}

fn assert_integer_trace(block: &dyn Block, cases: &[(Time, i64)]) {
    for &(t, want) in cases {
        match out_at(block, t) {
            Value::Integer(got) => assert_eq!(got, want, "t={t}"),
            other => panic!("t={t}: expected Integer output, got {other:?}"),
        }
    }
}

#[test]
fn source_signatures_are_zero_input_algebraic_sources() {
    let logical = LogicalPulse::default();
    assert_eq!(logical.kind(), BlockKind::Algebraic);
    assert_eq!(logical.state_len(), 0);
    assert!(!logical.feeds_through(0, 0));
    assert_eq!(logical.signature().class_path, "CDL.Logical.Sources.Pulse");
    assert!(logical.signature().inputs.is_empty());
    assert_eq!(logical.signature().outputs, &[PortKind::Boolean]);

    let real = RealPulse::default();
    assert_eq!(real.kind(), BlockKind::Algebraic);
    assert_eq!(real.state_len(), 0);
    assert!(!real.feeds_through(0, 0));
    assert_eq!(real.signature().class_path, "CDL.Reals.Sources.Pulse");
    assert!(real.signature().inputs.is_empty());
    assert_eq!(real.signature().outputs, &[PortKind::Real]);

    let integer = IntegerPulse::default();
    assert_eq!(integer.kind(), BlockKind::Algebraic);
    assert_eq!(integer.state_len(), 0);
    assert!(!integer.feeds_through(0, 0));
    assert_eq!(integer.signature().class_path, "CDL.Integers.Sources.Pulse");
    assert!(integer.signature().inputs.is_empty());
    assert_eq!(integer.signature().outputs, &[PortKind::Integer]);
}

#[test]
fn source_boundaries_are_rising_inclusive_and_falling_exclusive() {
    let block = LogicalPulse {
        width: 0.2,
        period: 2.0,
        shift: 0.6,
    };
    // -1.0 is the exclusive fall of the cell [-1.4, -1.0). Before issue #910 it read true: the
    // source's `t1 = -1.4 + 0.4` is -0.9999999999999999 in f64, a rounding past -1.0.
    let times = [-1.4, -1.0, 0.0, 0.6, 1.0, 2.6, 3.0, 9.0, 10.6];
    assert_eq!(
        bool_trace(&block, &times),
        vec![true, false, false, true, false, true, false, false, true]
    );
}

fn high_at(block: &LogicalPulse, t: Time) -> bool {
    match out_at(block, t) {
        Value::Boolean(y) => y,
        other => panic!("expected Boolean output, got {other:?}"),
    }
}

#[test]
fn a_frame_a_rounding_short_of_a_cell_start_opens_the_pulse() {
    // Issue #910: 6 * 0.3 is 1.7999999999999998, a rounding short of the fourth cell's start at
    // 1.8 s. The predicate before compared the frame time raw against that start rounded to six
    // decimals, 1.8, and read the frame as in the third cell's false stretch.
    let frame = 6.0 * 0.3;
    assert!(frame < 1.8);
    let block = LogicalPulse {
        width: 0.5,
        period: 0.6,
        shift: 0.0,
    };
    assert!(high_at(&block, frame));
    let frames: Vec<f64> = (0..12).map(|k| f64::from(k) * 0.3).collect();
    let expected: Vec<bool> = (0..12).map(|k| k % 2 == 0).collect();
    assert_eq!(bool_trace(&block, &frames), expected);
    // The Real and Integer pulses read the same predicate.
    let real = RealPulse {
        width: 0.5,
        period: 0.6,
        ..RealPulse::default()
    };
    assert_real_trace(&real, &[(frame, 1.0), (7.0 * 0.3, 0.0)]);
    let integer = IntegerPulse {
        width: 0.5,
        period: 0.6,
        ..IntegerPulse::default()
    };
    assert_integer_trace(&integer, &[(frame, 1), (7.0 * 0.3, 0)]);
}

/// The shifts that put a lattice's cells on tick `cell_start`, folded to `anchor` seconds: the
/// folded phase itself, then (for a period of whole tenths of a second, which a six-decimal
/// rounding cannot move off the lattice when a fold lands a period off) the phase five periods
/// back and the cell's own instant, at any magnitude.
fn shifts(lattice: Lattice, anchor: f64, cell_start: i64) -> Vec<f64> {
    let mut shifts = vec![anchor];
    if lattice.cell_ticks % 3 == 0 {
        shifts.push(anchor - 5.0 * lattice.period());
        shifts.push(cell_start as f64 / TICKS_PER_SECOND as f64);
    }
    shifts
}

/// Drives `Sources.Pulse` over every run from `starts`, with cells starting at each of the
/// lattice's offsets and each shift that puts them there, and requires every frame to read as the
/// oracle names it. Answers what the rejected rules would have misread on the same frames.
fn pulse_sweep(starts: &[i64]) -> Misreads {
    let mut misreads = Misreads::default();
    for run in runs(starts) {
        let lattice = run.lattice;
        for offset in lattice.offsets() {
            let cell_start = run.start + offset * lattice.frame_ticks;
            let anchor_ticks = cell_start.rem_euclid(lattice.cell_ticks);
            // A phase off the microsecond grid would be moved by the source's rounding.
            if anchor_ticks % 3 != 0 {
                continue;
            }
            let anchor = anchor_ticks as f64 / TICKS_PER_SECOND as f64;
            for shift in shifts(lattice, anchor, cell_start) {
                let block = LogicalPulse {
                    width: lattice.width(),
                    period: lattice.period(),
                    shift,
                };
                for (k, &t) in (0_i64..).zip(&run.times) {
                    let expected = lattice.oracle(k, offset);
                    assert_eq!(
                        high_at(&block, t),
                        expected,
                        "{lattice:?} on the {:?} clock from tick {}, shift {shift}: frame {k} at {t}",
                        run.clock,
                        run.start
                    );
                    misreads.count(t, anchor, lattice, expected);
                }
            }
        }
    }
    misreads
}

#[test]
fn pulse_edges_fall_on_the_frames_they_name_near_time_zero() {
    let misreads = pulse_sweep(&NEAR_ZERO_STARTS);
    assert!(misreads.is_a_share(misreads.exact_floor), "{misreads:?}");
}

#[test]
fn pulse_edges_fall_on_the_frames_they_name_at_large_magnitudes_of_time() {
    let misreads = pulse_sweep(&LARGE_STARTS);
    assert!(
        misreads.is_a_share(misreads.index_tolerance_alone),
        "{misreads:?}"
    );
}

#[test]
fn a_summed_clock_from_time_zero_reads_every_frame_as_named_for_six_thousand_frames() {
    // A host that adds its period drifts with every frame; near time zero the drift stays inside
    // the tolerance for 6000 frames (it leaves it after about 1500 s at 0.1 s frames, which is the
    // host's to prevent: `docs/host-responsibilities.md`).
    for lattice in lattices() {
        let block = LogicalPulse {
            width: lattice.width(),
            period: lattice.period(),
            shift: 0.0,
        };
        let dt = lattice.frame_ticks as f64 / TICKS_PER_SECOND as f64;
        let mut t = 0.0;
        for k in 0..6000 {
            assert_eq!(
                high_at(&block, t),
                lattice.oracle(k, 0),
                "{lattice:?}: frame {k} at {t}"
            );
            t += dt;
        }
    }
}

#[test]
fn a_fall_at_large_time_is_not_read_as_still_high() {
    // At 1.7e9 s one unit of the clock is 2.4e-7 s, 1.6e-7 of a 1.5 s period: 1e-9 alone puts
    // the frame on the fall a rounding short of it and reads it high.
    let block = LogicalPulse {
        width: 1.0 / 3.0,
        period: 1.5,
        shift: 0.0,
    };
    assert!(high_at(&block, 1.7e9 - 0.5));
    assert!(!high_at(&block, 1.7e9));
    assert!(high_at(&block, 1.7e9 + 1.0));
    // Its mirror: the cell from -1699999999.5 s falls at -1699999999 s.
    assert!(high_at(&block, -1.7e9 + 0.5));
    assert!(!high_at(&block, -1.7e9 + 1.0));
}

#[test]
fn the_phase_is_the_folded_shift_rounded_to_six_decimals() {
    // A shift that is not a whole number of microseconds: Pulse.mo rounds its first instant to six
    // decimals, and the lattice is anchored there.
    for shift in [0.300_000_4, 1.300_000_4, -0.699_999_6, -1.699_999_6] {
        let block = LogicalPulse {
            width: 0.5,
            period: 1.0,
            shift,
        };
        assert_eq!(
            bool_trace(&block, &[0.299_999_9, 0.3, 0.300_000_1, 0.799_999_9, 0.8]),
            vec![false, true, true, true, false],
            "shift {shift}"
        );
    }
    let block = LogicalPulse {
        width: 0.5,
        period: 1.0,
        shift: 0.300_000_6,
    };
    assert_eq!(
        bool_trace(&block, &[0.300_000_8, 0.300_001, 0.800_000_9, 0.800_001]),
        vec![false, true, true, false]
    );
}

#[test]
fn cells_before_the_phase_and_at_negative_time_keep_their_edges() {
    let block = LogicalPulse {
        width: 0.25,
        period: 2.0,
        shift: 1.5,
    };
    let times = [-2.6, -2.5, -2.0, -0.5, -0.25, 0.0, 1.0, 1.499_999, 1.5, 2.0];
    assert_eq!(
        bool_trace(&block, &times),
        vec![
            false, true, false, true, true, false, false, false, true, false
        ]
    );
    // A shift far beyond the period folds to the same phase, on either side of zero.
    for shift in [1.5 + 2.0 * 1_000_000.0, 1.5 - 2.0 * 1_000_000.0, -0.5] {
        let folded = LogicalPulse {
            width: 0.25,
            period: 2.0,
            shift,
        };
        assert_eq!(bool_trace(&folded, &times), bool_trace(&block, &times));
    }
}

#[test]
fn the_lattice_is_not_rounded_cell_by_cell() {
    // Pulse.mo's later `sample` instants are `t0 + k * period`, not rounded one by one: with a
    // period of 1/3 s the second cell starts at 1/3 s and its true stretch ends at 0.5 s, where
    // rounding the cell start to 0.333333 would end it 3.3e-7 s early.
    let block = LogicalPulse {
        width: 0.5,
        period: 1.0 / 3.0,
        shift: 0.0,
    };
    assert_eq!(
        bool_trace(&block, &[0.333_333, 1.0 / 3.0, 0.499_999_9, 0.5, 2.0 / 3.0]),
        vec![false, true, true, false, true]
    );
}

#[test]
fn narrow_widths_take_a_quarter_of_themselves_as_tolerance() {
    // The narrowest validated width is true only on a frame at a cell start.
    let narrowest = LogicalPulse {
        width: 1e-37,
        period: 2.0,
        shift: 0.0,
    };
    assert_eq!(
        bool_trace(
            &narrowest,
            &[-2.0, 0.0, 2.0, 2.0_f64.next_up(), 1.0, 2.0_f64.next_down()]
        ),
        vec![true, true, true, false, false, false]
    );
    // A false stretch one unit wide: the frame on it is false, the next start true.
    let widest = LogicalPulse {
        width: 1.0_f64.next_down(),
        period: 1.0,
        shift: 0.0,
    };
    assert_eq!(
        bool_trace(&widest, &[0.0, 0.5, 1.0_f64.next_down(), 1.0]),
        vec![true, true, false, true]
    );
    // A true stretch of 2^-48 s at 1.5 s: a quarter of it before the start reads as on it, and a
    // quarter of it before the fall as on the fall.
    let stretch: f64 = 1.0 / 281_474_976_710_656.0;
    let narrow = LogicalPulse {
        width: stretch,
        period: 1.0,
        shift: 0.5,
    };
    let quarter = stretch / 4.0;
    assert_eq!(
        bool_trace(
            &narrow,
            &[
                (1.5 - quarter).next_down(),
                1.5 - quarter,
                1.5 + stretch - quarter,
                (1.5 + stretch - quarter).next_down(),
            ]
        ),
        vec![false, true, false, true]
    );
}

#[test]
fn non_finite_times_and_parameters_degrade_without_panicking() {
    let block = LogicalPulse::default();
    assert_eq!(
        bool_trace(&block, &[f64::NAN, f64::INFINITY, f64::NEG_INFINITY]),
        vec![false; 3]
    );
    let width_one = LogicalPulse {
        width: 1.0,
        ..LogicalPulse::default()
    };
    assert_eq!(
        bool_trace(&width_one, &[f64::NAN, f64::INFINITY]),
        vec![false; 2]
    );
    // A period that is not finite is 1 s, a shift that is not finite 0, a width that is not
    // finite 0.5 and a negative width the narrowest.
    let degraded = [
        (0.5, f64::INFINITY, 0.0),
        (0.5, f64::NAN, 0.0),
        (0.5, 1.0, f64::NAN),
        (0.5, 1.0, f64::NEG_INFINITY),
        (f64::INFINITY, 1.0, 0.0),
        (f64::NEG_INFINITY, 1.0, 0.0),
    ];
    for (width, period, shift) in degraded {
        let block = LogicalPulse {
            width,
            period,
            shift,
        };
        assert_eq!(
            bool_trace(&block, &[0.0, 0.25, 0.5, 0.75, 1.0]),
            vec![true, true, false, false, true],
            "width {width}, period {period}, shift {shift}"
        );
    }
    let narrowest = LogicalPulse {
        width: -1.0,
        period: 1.0,
        shift: 0.0,
    };
    assert_eq!(
        bool_trace(&narrowest, &[0.0, 1.0, 0.5]),
        vec![true, true, false]
    );
    // A fold that overflows (a shift past period * 1.8e308) leaves no phase: false throughout.
    let overflowed = LogicalPulse {
        width: 0.5,
        period: 1e-37,
        shift: 1e300,
    };
    assert_eq!(bool_trace(&overflowed, &[0.0, 1.0, -1.0]), vec![false; 3]);
    // So does a folded phase whose rounding to six decimals overflows: 5e304 * 1e6 is +inf. A
    // phase of 1e302 s still rounds, and its lattice opens at the phase.
    let rounding_overflowed = LogicalPulse {
        width: 0.5,
        period: 1e305,
        shift: 5e304,
    };
    assert_eq!(5e304 * 1e6, f64::INFINITY);
    assert_eq!(
        bool_trace(&rounding_overflowed, &[0.0, 5e304, 1e305, 1.5e305, -1.0]),
        vec![false; 5]
    );
    let rounded = LogicalPulse {
        shift: 1e302,
        ..rounding_overflowed
    };
    assert_eq!(
        bool_trace(&rounded, &[0.0, 1e302, 5e304, 1e305, 1.5e305]),
        vec![false, true, true, false, true]
    );
}

#[test]
fn source_shift_folds_positive_and_negative_period_offsets() {
    let times = [0.0, 0.1, 0.49, 0.5, 2.1, 2.5, 4.1, 4.5];
    let expected = vec![false, true, true, false, true, false, true, false];
    for shift in [0.1, 2.1, 4.1, -1.9, -3.9] {
        let block = LogicalPulse {
            width: 0.2,
            period: 2.0,
            shift,
        };
        assert_eq!(bool_trace(&block, &times), expected, "shift={shift}");
    }
}

#[test]
fn source_width_one_stays_true_at_all_boundaries() {
    let block = LogicalPulse {
        width: 1.0,
        period: 2.0,
        shift: 0.6,
    };
    let times = [-10.0, -1.4, -1.0, 0.0, 0.6, 1.0, 2.6, 9.0];
    assert_eq!(bool_trace(&block, &times), vec![true; times.len()]);
}

#[test]
fn source_direct_invalid_timing_parameters_degrade_deterministically() {
    let invalid_period = LogicalPulse {
        width: 0.5,
        period: 0.0,
        shift: 0.25,
    };
    assert_eq!(
        bool_trace(&invalid_period, &[0.25, 0.75, 1.25, 1.75]),
        vec![true, false, true, false]
    );

    let invalid_width = LogicalPulse {
        width: f64::NAN,
        period: 1.0,
        shift: 0.0,
    };
    assert_eq!(
        bool_trace(&invalid_width, &[0.0, 0.5, 1.0]),
        vec![true, false, true]
    );

    let clamped_width = LogicalPulse {
        width: 2.0,
        period: 1.0,
        shift: 0.0,
    };
    assert_eq!(
        bool_trace(&clamped_width, &[0.0, 0.25, 0.5, 0.75, 1.0]),
        vec![true; 5]
    );
}

#[test]
fn real_source_maps_logical_false_to_offset_and_true_to_offset_plus_amplitude() {
    let block = RealPulse {
        amplitude: 2.0,
        width: 0.5,
        period: 1.0,
        shift: 0.0,
        offset: 0.2,
    };
    assert_real_trace(&block, &[(0.0, 2.2), (0.5, 0.2), (1.0, 2.2), (1.5, 0.2)]);

    let negative = RealPulse {
        amplitude: -3.0,
        width: 0.5,
        period: 1.0,
        shift: 0.0,
        offset: 1.0,
    };
    assert_real_trace(&negative, &[(0.0, -2.0), (0.5, 1.0)]);
}

#[test]
fn real_source_canonicalizes_nan_outputs() {
    let block = RealPulse {
        amplitude: f64::from_bits(0x7ff0_0000_0000_0001),
        width: 0.5,
        period: 1.0,
        shift: 0.0,
        offset: 0.0,
    };
    assert!(out_at(&block, 0.0).bit_eq(&Value::Real(f64::from_bits(CANONICAL_NAN_BITS))));
}

#[test]
fn integer_source_maps_logical_pulse_exactly_and_wraps_high_sum() {
    let block = IntegerPulse {
        amplitude: 3,
        width: 0.5,
        period: 1.0,
        shift: -1.25,
        offset: -2,
    };
    assert_integer_trace(&block, &[(0.0, 1), (0.25, -2), (0.75, 1), (1.25, -2)]);

    let wrapping = IntegerPulse {
        amplitude: 1,
        width: 0.5,
        period: 1.0,
        shift: 0.0,
        offset: i64::MAX,
    };
    assert_integer_trace(&wrapping, &[(0.0, i64::MIN), (0.5, i64::MAX)]);
}

#[test]
fn source_pulse_registry_rules_and_constructors_are_pinned() {
    let expected_rules = &[
        ParamRule::Required {
            name: "period",
            kind: oce_model::ValueType::Real,
        },
        ParamRule::RealGreaterOrEqual {
            name: "period",
            min: 1e-37,
        },
        ParamRule::RealGreaterOrEqual {
            name: "width",
            min: 1e-37,
        },
        ParamRule::RealLessOrEqualConstant {
            name: "width",
            max: 1.0,
        },
    ];
    for path in [
        "CDL.Logical.Sources.Pulse",
        "CDL.Reals.Sources.Pulse",
        "CDL.Integers.Sources.Pulse",
    ] {
        assert_eq!(
            lookup(path).unwrap().param_rules(),
            expected_rules,
            "{path}"
        );
    }

    let logical = (lookup("CDL.Logical.Sources.Pulse").unwrap().make)(&ParamTable {
        values: vec![
            ("width".into(), Value::Real(0.2)),
            ("period".into(), Value::Real(2.0)),
            ("shift".into(), Value::Real(0.6)),
        ],
    });
    assert!(out_at(logical.as_ref(), 0.6).bit_eq(&Value::Boolean(true)));

    let real = (lookup("CDL.Reals.Sources.Pulse").unwrap().make)(&ParamTable {
        values: vec![
            ("amplitude".into(), Value::Real(2.0)),
            ("width".into(), Value::Real(0.5)),
            ("period".into(), Value::Real(1.0)),
            ("offset".into(), Value::Real(0.2)),
        ],
    });
    assert!(out_at(real.as_ref(), 0.0).bit_eq(&Value::Real(2.2)));

    let integer = (lookup("CDL.Integers.Sources.Pulse").unwrap().make)(&ParamTable {
        values: vec![
            ("amplitude".into(), Value::Integer(3)),
            ("width".into(), Value::Real(0.5)),
            ("period".into(), Value::Real(1.0)),
            ("shift".into(), Value::Real(-1.25)),
            ("offset".into(), Value::Integer(-2)),
        ],
    });
    assert!(out_at(integer.as_ref(), 0.0).bit_eq(&Value::Integer(1)));
}
