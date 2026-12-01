use std::borrow::Cow;

use super::WindowTime;

#[test]
fn a_window_at_zero_of_either_sign_is_not_shifted_and_borrows_its_times() {
    // Owner ruling 4: the code before the shift, bit for bit, a `-0.0` sample included.
    let times = [-0.0, 0.0, 1.5, 30.0];
    for start in [0.0, -0.0] {
        let time = WindowTime::new(start);
        assert!(!time.shifts());
        let axis = time.relative_all(&times);
        assert!(matches!(axis, Cow::Borrowed(_)));
        let bits: Vec<u64> = axis.iter().map(|t| t.to_bits()).collect();
        assert_eq!(bits, times.map(f64::to_bits));
        assert_eq!(time.relative(-0.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(time.recorded(6.25), 6.25);
    }
}

#[test]
fn far_from_zero_every_shift_is_exact_and_round_trips() {
    // Sterbenz: `x - start` is exact for `start / 2 <= x <= 2 start` (`start` above zero), so a
    // window whose start is at least its length shifts every instant exactly, decimal epoch
    // seconds included. Below zero the condition is `|stop| >= |start| / 2`.
    let start = 1_700_000_000.1_f64;
    let time = WindowTime::new(start);
    assert!(time.shifts());
    for x in [
        start,
        1_700_000_000.4,
        1_700_000_000.1 + 86_400.0,
        2.0 * start,
    ] {
        let relative = time.relative(x);
        assert_eq!(time.recorded(relative), x, "{x}");
    }
    assert_eq!(time.relative(start).to_bits(), 0.0_f64.to_bits());
}

/// A time `x` in a window from `start` whose shift rounds, so that `start ⊕ (x ⊖ start)` is not
/// `x`: one of `k / 10` for `k` in 1 to 99 (a window crossing zero).
fn a_time_whose_shift_rounds(start: f64) -> f64 {
    (1..100)
        .map(|k| f64::from(k) / 10.0)
        .find(|x| start + (x - start) != *x)
        .expect("a decimal time whose shift rounds")
}

#[test]
fn an_instant_is_reported_at_its_recorded_time_even_where_its_shift_rounded() {
    // A window crossing zero, `start < L`: here `x ⊖ start` rounds, and recomputing the instant
    // from it would move the reported time; read by index it never moves.
    let start = -0.7;
    let time = WindowTime::new(start);
    let x = a_time_whose_shift_rounds(start);
    let instants = [start, x, 10.0];
    let axis = time.relative_all(&instants).into_owned();
    assert_ne!(time.recorded(axis[1]), x, "the round trip moves it");
    // A corner between the last two instants is reported as `start ⊕ c'`.
    let corner = (axis[1] + axis[2]) / 2.0;
    let points = [axis[0], axis[1], corner, axis[2]];
    let reported = time.reported(&points, &[0, 1, 1, 2], &instants, &axis);
    assert_eq!(reported, [start, x, start + corner, 10.0]);
}

#[test]
fn two_instants_closer_than_the_shift_rounds_keep_their_own_times() {
    // Rounding never reverses two times but may make two into one: both are still reported at
    // their own recorded times.
    let start = -1e6;
    let time = WindowTime::new(start);
    let a = 1.0_f64;
    let b = a.next_up();
    let instants = [start, a, b];
    let axis = time.relative_all(&instants).into_owned();
    assert_eq!(axis[1], axis[2], "one value on the axis");
    let reported = time.reported(&axis, &[0, 1, 2], &instants, &axis);
    assert_eq!(reported, instants);
}
