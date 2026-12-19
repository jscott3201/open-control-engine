//! The golden table of instants, compared byte for byte (`fixtures/instants.txt`).
//!
//! Two renderings are held to the file: the crate's, and that of the exact integer arithmetic in
//! `support/exact.rs`. The second is what the file records, so a change to the crate can fail this
//! test but never rewrite the table. No switch writes the file: after a change to the cases, take
//! the left side of the failed assertion of `the_table_is_what_exact_arithmetic_gives`.

#[path = "support/exact.rs"]
mod exact;

use std::fmt::Write as _;

use oce_cadence::Cadence;

const TABLE: &str = include_str!("fixtures/instants.txt");
const HEADER: &str = "\
# Instants `t0 + k * period` as a cadence stamps them: the product rounded once, the sum rounded once.
# Reals are the 16 hexadecimal digits of their bits, most significant first; k is decimal.
# t0 period k instant
";
const THIRD: f64 = 1.0 / 3.0;
/// A run from zero, a phase, a negative clock, UNIX epoch seconds and 2^40 s.
const CADENCES: [(f64, f64); 11] = [
    (0.0, 60.0),
    (30.0, 60.0),
    (0.0, 0.1),
    (0.0, THIRD),
    (-7_200.1, 0.1),
    (1.7e9, 0.1),
    (1.7e9, THIRD),
    (1.7e9, 60.0),
    (1_099_511_627_776.0, 0.1),
    (1_099_511_627_776.0, THIRD),
    (1_099_511_627_776.0, 60.0),
];
const INDICES: [u64; 11] = [
    0,
    1,
    2,
    3,
    7,
    10,
    600,
    86_400,
    1_000_003,
    (1 << 31) + 1,
    (1 << 40) - 1,
];

fn render(instant: impl Fn(f64, f64, u64) -> f64) -> String {
    let mut text = String::from(HEADER);
    for (t0, period) in CADENCES {
        for k in INDICES {
            writeln!(
                text,
                "{:016x} {:016x} {k} {:016x}",
                t0.to_bits(),
                period.to_bits(),
                instant(t0, period, k).to_bits()
            )
            .unwrap();
        }
    }
    text
}

#[test]
fn the_table_is_what_exact_arithmetic_gives() {
    assert_eq!(render(exact::instant), TABLE);
}

#[test]
fn a_cadence_stamps_the_table_byte_for_byte() {
    let stamped = render(|t0, period, k| {
        let horizon = t0.abs() + period * 2.0_f64.powi(40);
        let cadence = Cadence::new(t0, period, horizon).unwrap();
        cadence.instant(k).unwrap()
    });
    assert_eq!(stamped, TABLE);
}
