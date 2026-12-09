//! The first full-window frame: observable quotients, integer clock oracle, and state continuation.

use super::{Block, MovingAverage, drive, emit_real, init_region, real, tick};
use crate::pulse_lattice_tests::{Clock, TICKS_PER_SECOND};

#[test]
fn rounded_tenth_second_frame_uses_the_full_divisor_after_restore() {
    let block = MovingAverage { delta: 0.1 };
    let mut live = init_region(&block);
    tick(&block, &mut live, 0.2, 1.0);
    // Capture before the rounded switch. A newly constructed block receives only these words.
    let resumed = MovingAverage { delta: 0.1 };
    let mut restored = live.clone();
    resumed.validate_state(&restored, 0.2, 0.2).unwrap();
    for t in [0.3, 0.4, 0.5] {
        let y = tick(&block, &mut live, t, 1.0);
        assert!(y.bit_eq(&tick(&resumed, &mut restored, t, 1.0)));
        if t == 0.3 {
            assert_eq!(real(&y).to_bits(), 0x3fef_ffff_ffff_fffe);
        }
        assert_eq!(restored, live);
    }
}

#[test]
fn full_divisor_stays_selected_across_a_negative_power_of_two() {
    let boundary = -1_073_741_824.0_f64;
    let unit = boundary - boundary.next_down();
    let start = boundary - 1.0 + 3.0 * unit;
    let before = boundary - 2.0 * unit;
    let block = MovingAverage { delta: 1.0 };
    let mut region = init_region(&block);
    tick(&block, &mut region, start, 1.0);
    let warm = (before - start) / (before - start + 1e-3);
    assert_eq!(
        real(&tick(&block, &mut region, before, 1.0)).to_bits(),
        warm.to_bits()
    );

    // Four units of |t| alone would halve just after `boundary` and switch back to warm-up.
    let dwell = |t| crate::dwell::dwell_reached(t - start, 1.0, 1.0, t);
    assert!(dwell(boundary) && !dwell(boundary.next_up()) && dwell(start + 1.0));
    assert_eq!(
        real(&tick(&block, &mut region, boundary, 1.0)).to_bits(),
        (boundary - start).to_bits()
    );
    let resumed = MovingAverage { delta: 1.0 };
    let mut restored = region.clone();
    resumed
        .validate_state(&restored, boundary, boundary)
        .unwrap();
    for t in [boundary.next_up(), start + 1.0] {
        let y = tick(&block, &mut region, t, 1.0);
        assert_eq!(real(&y).to_bits(), (t - start).to_bits(), "t={t}");
        assert!(y.bit_eq(&tick(&resumed, &mut restored, t, 1.0)));
        assert_eq!(restored, region);
    }
}

#[test]
fn relative_allowance_covers_a_frame_more_than_four_clock_units_short() {
    let block = MovingAverage { delta: 1.0 };
    let mut region = init_region(&block);
    tick(&block, &mut region, 0.0, 1.0);
    let before = 1.0 - 2e-9;
    let inside = 1.0 - 0.5e-9;
    assert_eq!(
        real(&tick(&block, &mut region, before, 1.0)).to_bits(),
        (before / (before + 1e-3)).to_bits()
    );
    assert_eq!(
        real(&tick(&block, &mut region, inside, 1.0)).to_bits(),
        inside.to_bits()
    );
}

#[test]
fn coarse_clock_cannot_select_the_full_divisor_before_three_quarters() {
    // At 2^49 the clock unit is 1/8 s, so four units would admit a half-full 1 s window.
    let start = (1_u64 << 49) as f64;
    let block = MovingAverage { delta: 1.0 };
    let mut region = init_region(&block);
    tick(&block, &mut region, start, 1.0);
    for elapsed in [0.5, 0.625, 0.75, 1.0] {
        let y = real(&tick(&block, &mut region, start + elapsed, 1.0));
        let expected = if elapsed < 0.75 {
            elapsed / (elapsed + 1e-3)
        } else {
            elapsed
        };
        assert_eq!(y.to_bits(), expected.to_bits(), "elapsed={elapsed}");
    }
    // A cap of 0.3 would switch at 1.25 / 1.75; the quarter-window cap must not.
    let block = MovingAverage { delta: 1.75 };
    let mut region = init_region(&block);
    tick(&block, &mut region, start, 1.0);
    let y = real(&tick(&block, &mut region, start + 1.25, 1.0));
    assert_eq!(y.to_bits(), (1.25_f64 / (1.25 + 1e-3)).to_bits());
}

#[test]
fn invalid_windows_keep_the_effective_floor_or_infinite_warm_up() {
    let steps = [(0.0, 1.0), (5e-6, 1.0), (1e-5, 1.0), (2e-5, 1.0)];
    let (floor, _) = drive(&MovingAverage { delta: 1e-5 }, &steps);
    for delta in [f64::NAN, f64::NEG_INFINITY, -1.0, 0.0, 1e-6] {
        let (actual, _) = drive(&MovingAverage { delta }, &steps);
        assert!(
            actual.iter().zip(&floor).all(|(a, b)| a.bit_eq(b)),
            "delta={delta}"
        );
    }
    let (infinite, _) = drive(
        &MovingAverage {
            delta: f64::INFINITY,
        },
        &steps,
    );
    for ((t, _), y) in steps.iter().zip(infinite) {
        assert_eq!(real(&y).to_bits(), (t / (t + 1e-3)).to_bits());
    }
    let block = MovingAverage { delta: 1.0 };
    let mut state = init_region(&block);
    tick(&block, &mut state, 0.0, 1.0);
    assert!(real(&emit_real(&block, &state, f64::NAN, 1.0)).is_nan());
}

#[derive(Default)]
struct Sweep {
    region: Vec<u64>,
    starts: usize,
    frames: usize,
    exact_early: usize,
    exact_late: usize,
    anchored_early: usize,
    anchored_late: usize,
}

impl Sweep {
    fn check_window(&mut self, times: &[f64], frame_ticks: i64, delta_ticks: i64) {
        let delta = delta_ticks as f64 / TICKS_PER_SECOND as f64;
        let block = MovingAverage { delta };
        self.region.resize(block.state_len(), 0);
        block.init_state(&mut self.region, &Default::default());
        let start = times[0];
        self.starts += 1;
        for (k, &t) in times.iter().enumerate() {
            let full = k as i64 * frame_ticks >= delta_ticks;
            let exact = t >= start + delta;
            self.exact_early += usize::from(exact && !full);
            self.exact_late += usize::from(!exact && full);
            self.frames += 1;

            // Unit input: the independently integrated area is the window's available span.
            // Allow rounding of the k Euler additions and interpolation; even at k=9000 this
            // is below 4e-11 in the mean, against >1e-6 between divisors at a missed switch.
            let area = t - start.max(t - delta);
            let warm_mean = area / (t - start + 1e-3);
            let full_mean = area / delta;
            let expected = if full { full_mean } else { warm_mean };
            let actual = real(&tick(&block, &mut self.region, t, 1.0));
            // Only frame zero has zero area and therefore indistinguishable quotients.
            if k > 0 {
                assert_ne!(warm_mean, full_mean);
                let chose_full = (actual - full_mean).abs() < (actual - warm_mean).abs();
                self.anchored_early += usize::from(chose_full && !full);
                self.anchored_late += usize::from(!chose_full && full);
            }
            assert!(
                (actual - expected).abs() <= 16.0 * f64::EPSILON * (k + 1) as f64,
                "frame_ticks={frame_ticks} start={start} delta={delta} frame={k} t={t}: {actual} vs {expected}"
            );
        }
    }
}

// Across the four periods: 18,048 starts and 12,280,736 frames. The exact rule is
// late 366 + 459 + 435 + 459 = 1,719 times; the anchored rule is never early or late.
fn check_integer_frames(frame: i64, starts: usize, frames: usize, exact_late: usize) {
    let mut sweep = Sweep::default();
    let mut windows = vec![9, 30, 1800, 9000, 27000]; // 0.3, 1, 60, 300, 900 s
    windows.extend([1, 2, 3, 4, 7, 16].map(|n| n * frame));
    windows.sort_unstable();
    windows.dedup();
    for base in [0, 30_000_000, 51_000_000_000, -225, -51_000_000_000] {
        for clock in [Clock::Product, Clock::Nearest, Clock::Grid] {
            let Some(times) = clock.times(base, frame, 27000 / frame + 35) else {
                continue; // the base must lie on a grid from time zero
            };
            for &window in &windows {
                let boundary = ((window + frame - 1) / frame) as usize;
                for offset in 0..32 {
                    sweep.check_window(&times[offset..=offset + boundary + 1], frame, window);
                }
            }
        }
    }
    assert_eq!((sweep.starts, sweep.frames), (starts, frames));
    assert_eq!((sweep.exact_early, sweep.exact_late), (0, exact_late));
    assert_eq!((sweep.anchored_early, sweep.anchored_late), (0, 0));
}

#[test]
fn tenth_second_frames_switch_at_the_integer_boundary() {
    check_integer_frames(3, 4_800, 6_078_240, 366);
}

#[test]
fn fifth_second_frames_switch_at_the_integer_boundary() {
    check_integer_frames(6, 4_928, 2_850_176, 459);
}

#[test]
fn three_tenths_second_frames_switch_at_the_integer_boundary() {
    check_integer_frames(9, 3_840, 1_634_688, 435);
}

#[test]
fn third_second_frames_switch_at_the_integer_boundary() {
    check_integer_frames(10, 4_480, 1_717_632, 459);
}

#[test]
fn warm_up_and_window_boundary_edges_follow_the_upstream_quotients() {
    let delta = 100.0;
    let block = MovingAverage { delta };
    let mut region = init_region(&block);
    let steps: Vec<(f64, f64)> = (0..=250)
        .map(|k| (f64::from(k), f64::from(k % 7)))
        .collect();
    for (k, &(t, u)) in steps.iter().enumerate() {
        let y = real(&tick(&block, &mut region, t, u));
        let integral = steps[1..=k].iter().map(|s| s.1).fold(0.0, |acc, x| acc + x);
        if t < delta {
            // Warm-up: mu over (t - tStart + 1e-3), including t=99, the last warm-up tick.
            assert_eq!(y.to_bits(), (integral / (t + 1e-3)).to_bits(), "t={t}");
        } else {
            // t=100 is the first full window: its target t-delta=0 is exactly the start
            // checkpoint, and every later target lands exactly on a retained checkpoint.
            let window = steps[k + 1 - 100..=k]
                .iter()
                .map(|s| s.1)
                .fold(0.0, |acc, x| acc + x);
            assert_eq!(y.to_bits(), (window / delta).to_bits(), "t={t}");
        }
    }

    // A target strictly between two checkpoints interpolates linearly in mu.
    let block = MovingAverage { delta: 2.5 };
    let steps = [(0.0, 0.0), (1.0, 4.0), (2.0, 8.0), (3.0, 2.0), (4.0, 6.0)];
    let (trace, _) = drive(&block, &steps);
    // t=3: window [0.5, 3] -> 4*0.5 + 8 + 2 = 12; t=4: window [1.5, 4] -> 8*0.5 + 2 + 6 = 12.
    assert_eq!(real(&trace[3]).to_bits(), (12.0f64 / 2.5).to_bits());
    assert_eq!(real(&trace[4]).to_bits(), (12.0f64 / 2.5).to_bits());

    // A gap longer than the window: the target falls between the previous tick and now.
    let block = MovingAverage { delta: 2.0 };
    let steps = [(0.0, 1.0), (1.0, 1.0), (10.0, 5.0)];
    let (trace, region) = drive(&block, &steps);
    // mu(8) interpolates (1, 1)..(10, 46) to 36, so y = (46 - 36)/2 = 5 up to rounding.
    assert!((real(&trace[2]) - 5.0).abs() <= 1e-12);
    block.validate_state(&region, 10.0, 10.0).unwrap();
}
