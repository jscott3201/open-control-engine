//! The ring of a window built with a declared frame period (`docs/design/declared-frame-period.md`
//! §2 and §6): its size, its state length, the validator that follows them, and which of the two
//! warning texts it gives. `declared_period_histories` drives frames through these rings.

use super::{
    CapturingDiagnostics, HEAD_WORD, LEN_WORD, META_WORDS, drive, init_region, tick_with_diag,
};
use crate::reals_moving_average::{COALESCED_WARNING, DECLARED_PERIOD_WARNING};
use crate::{Block, FramePeriod, MovingAverage};

/// A window of `delta` seconds built for frames `period` seconds apart.
pub(super) fn declared(delta: f64, period: f64) -> MovingAverage {
    let mut block = MovingAverage::new(delta);
    block.declare_frame_period(FramePeriod::from_seconds(period).unwrap());
    block
}

/// The slot count of a ring, read back from its state length.
pub(super) fn slots(block: &MovingAverage) -> usize {
    let ring = block.state_len() - META_WORDS;
    assert_eq!(ring % 2, 0);
    ring / 2 - 4
}

#[test]
fn the_slot_count_follows_the_window_and_the_declared_period() {
    for (delta, period, want) in [
        // ceil(2*delta/period) + 1, for the windows of five library rules.
        (900.0, 150.0, 13),
        (7200.0, 150.0, 97),
        (1800.0, 60.0, 61),
        (3600.0, 60.0, 121),
        (900.0, 60.0, 31),
        (60.0, 0.2, 601),
        (604_800.0, 60.0, 20_161),
        // A quotient that is not whole rounds up.
        (100.0, 7.0, 30),
        // The floor of 8: a window of three periods, one shorter than its period, and any window
        // with a very long period.
        (210.0, 60.0, 8),
        (180.0, 60.0, 8),
        (45.0, 60.0, 8),
        (1e-5, 60.0, 8),
        (604_800.0, 1e12, 8),
        (604_800.0, f64::MAX, 8),
        // One slot above the floor.
        (211.0, 60.0, 9),
        // A period too short for the count without one keeps that count.
        (1800.0, 1.0, 3600),
        (1800.0, 1e-3, 3600),
        (300.0, 0.2, 2048),
        (300.0, f64::MIN_POSITIVE, 2048),
        (604_800.0, 1.0, 131_072),
        (604_800.0, f64::from_bits(1), 131_072),
    ] {
        let block = declared(delta, period);
        assert_eq!(slots(&block), want, "delta {delta}, period {period}");
        let geometry = block.geometry();
        assert_eq!(geometry.capacity, want + 4);
        assert_eq!(
            geometry.resolution.to_bits(),
            (delta / want as f64).to_bits(),
            "delta {delta}, period {period}"
        );
    }
}

#[test]
fn the_state_words_of_five_library_rules_are_those_of_the_design() {
    // AHU-0022, HW-0011, SYS-0006, VFD-0004 and VAV-0005: the frame period, the windows, and the
    // words of all windows together without and with the period.
    for (period, windows, undeclared_words, declared_words) in [
        (150.0, &[900.0, 900.0, 7200.0, 7200.0][..], 65_848, 496),
        (60.0, &[1800.0; 6][..], 43_284, 816),
        (60.0, &[3600.0; 2][..], 28_828, 512),
        (60.0, &[900.0; 6][..], 24_660, 456),
        (60.0, &[1800.0; 3][..], 21_642, 408),
    ] {
        let words = |build: &dyn Fn(f64) -> MovingAverage| -> usize {
            windows.iter().map(|&delta| build(delta).state_len()).sum()
        };
        assert_eq!(words(&MovingAverage::new), undeclared_words);
        assert_eq!(words(&|delta| declared(delta, period)), declared_words);
    }
    // A week at one frame a minute, in bytes.
    assert_eq!(8 * declared(604_800.0, 60.0).state_len(), 322_688);
    assert_eq!(8 * MovingAverage::new(604_800.0).state_len(), 2_097_264);
}

#[test]
fn a_ring_made_smaller_resolves_two_frames_within_one_declared_period() {
    // Windows and periods with one decimal, counted in tenths: the oracle is integer arithmetic.
    let (mut smaller, mut floored) = (0, 0);
    for window in 1..=1500_usize {
        for period in (1..=1500).step_by(7) {
            let block = declared(window as f64 / 10.0, period as f64 / 10.0);
            let n = slots(&block);
            let whole = (2 * window).is_multiple_of(period);
            let need = (2 * window).div_ceil(period) + 1;
            // Every window here is far below 1024 s, so its count without a period is 2048.
            if need > 2048 {
                assert_eq!(n, 2048, "{window}/{period} tenths");
                continue;
            }
            // A whole quotient may round up past itself and take one slot more.
            assert!(
                n == need.max(8) || (whole && n == (need + 1).clamp(8, 2048)),
                "{window}/{period} tenths: {n} slots, need {need}"
            );
            if n < 2048 {
                let two_slots = 2.0 * block.geometry().resolution;
                assert!(
                    two_slots < period as f64 / 10.0,
                    "{window}/{period} tenths: two checkpoints of an allowed host could coalesce"
                );
                smaller += 1;
                floored += usize::from(n == 8);
            }
        }
    }
    assert!(smaller > 200_000 && floored > 10_000 && smaller > floored);
}

#[test]
fn a_window_without_a_valid_delta_stays_bounded_with_a_period() {
    // Unvalidated direct constructions, as without a period: the floor and the cap still hold.
    for delta in [f64::NAN, 0.0, -5.0, f64::NEG_INFINITY] {
        assert_eq!(slots(&declared(delta, 60.0)), 8, "{delta}");
        assert_eq!(slots(&declared(delta, 1e-9)), 2048, "{delta}");
    }
    // 2*delta overflows for the last two, and the quotient is infinite.
    for delta in [1e9, f64::MAX, f64::INFINITY] {
        assert_eq!(slots(&declared(delta, 60.0)), 131_072, "{delta}");
    }
    assert_eq!(slots(&declared(f64::MAX, f64::MAX)), 131_072);
}

#[test]
fn no_declared_period_keeps_the_length_the_layout_and_the_text() {
    for (delta, words) in [
        (1e-5, 4110),
        (300.0, 4110),
        (1024.0, 4110),
        (1024.5, 4114),
        (1800.0, 7214),
        (3600.0, 14_414),
        (604_800.0, 262_158),
    ] {
        let block = MovingAverage::new(delta);
        assert_eq!(block.state_len(), words, "delta {delta}");
        assert_eq!(block.geometry().coalesced_warning, COALESCED_WARNING);
        // A period that changes no count changes nothing else either.
        assert_eq!(declared(delta, 1e-9).geometry(), block.geometry());
    }
}

#[test]
fn only_a_ring_the_period_made_smaller_names_the_declared_period() {
    let text = |period: f64| {
        let block = declared(1024.0, period);
        (slots(&block), block.geometry().coalesced_warning)
    };
    // 2*1024 s over these periods is 2045.5, 2046.5 and 2048: one slot fewer than the 2048 of no
    // period, the same count through the rule, and the same count because the quotient reaches it.
    assert_eq!(text(2048.0 / 2045.5), (2047, DECLARED_PERIOD_WARNING));
    assert_eq!(text(2048.0 / 2046.5), (2048, COALESCED_WARNING));
    assert_eq!(text(1.0), (2048, COALESCED_WARNING));
    assert_eq!(
        DECLARED_PERIOD_WARNING,
        "MovingAverage: frames closer than the declared frame period allows; checkpoints \
         coalesced (window still spans delta)"
    );
}

#[test]
fn a_week_at_one_second_frames_keeps_the_undeclared_ring_and_its_warning() {
    let week = 604_800.0;
    let block = declared(week, 1.0);
    assert_eq!(block.geometry(), MovingAverage::new(week).geometry());
    // Two slots are 9.2 s, so the host coalesces at its declared period, as it does without one:
    // the third frame is the first with a checkpoint two before it.
    let diag = CapturingDiagnostics::default();
    let mut region = init_region(&block);
    for k in 0..200 {
        tick_with_diag(&block, &mut region, f64::from(k), 1.0, &diag);
    }
    let events = diag.events.borrow();
    assert_eq!(events.len(), 1);
    assert_eq!(
        (events[0].1.as_str(), events[0].2),
        (COALESCED_WARNING, 2.0)
    );
}

#[test]
fn the_validator_follows_the_declared_ring() {
    let block = declared(1800.0, 60.0);
    let steps: Vec<(f64, f64)> = (0..200).map(|k| (60.0 * f64::from(k), 1.0)).collect();
    let (_, region) = drive(&block, &steps);
    let last = 60.0 * 199.0;
    block.validate_state(&region, last, last).unwrap();
    // The state of a ring sized for another period, or for none, is refused.
    for other in [declared(1800.0, 30.0), MovingAverage::new(1800.0)] {
        assert!(other.validate_state(&region, last, last).is_err());
        let (_, foreign) = drive(&other, &steps);
        other.validate_state(&foreign, last, last).unwrap();
        assert!(block.validate_state(&foreign, last, last).is_err());
    }
    // So are a head and a length outside the 65 entries.
    for (word, value) in [(HEAD_WORD, 65), (LEN_WORD, 66)] {
        let mut broken = region.clone();
        broken[word] = value;
        assert!(block.validate_state(&broken, last, last).is_err());
    }
}
