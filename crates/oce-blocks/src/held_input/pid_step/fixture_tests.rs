//! The kernel against the oracle over the whole fixture (section 11, item 4 of the note): the named
//! cases and 100 random steps of each of the 22 strata.

use super::fixture::{Exact, rows};
use super::{PidStates, pid_step};

/// Each group of rows and the largest error of the integrator state seen in it, in units of
/// `1e-16` of the scale of section 6, as a tripwire. The bound is `1e-11`, and every row is held
/// to it; these figures are what the kernel returned with the pinned `libm`, rounded up, and part
/// of each is the reference's own rounding to a double (`1.1e-16` at the most).
const GROUPS: [(&str, usize, f64); 23] = [
    ("named cases", 39, 3.0),
    ("round-1 distribution", 100, 3.5),
    ("log-uniform parameters", 100, 3.0),
    ("Ti·Ni overflows", 100, 3.5),
    ("Td/Nd subnormal", 100, 1.5),
    ("Td/Nd overflows", 100, 4.5),
    ("ρ overflows", 100, 4.5),
    ("ρ underflows", 100, 5.0),
    ("ρ rounds to exactly 1", 100, 3.5),
    ("a, b at 0, subnormal, huge, infinite", 100, 3.5),
    ("near resonance down to 1e-16, and exact", 100, 4.5),
    ("exact resonance with huge h", 100, 3.5),
    ("e zero, subnormal, huge", 100, 3.5),
    ("start on a limit", 100, 5.5),
    ("equal limits", 100, 3.5),
    ("subnormal switch instants", 100, 1.5),
    ("instants within a few ulp of 0 and h", 100, 3.5),
    ("h at the driver's bound", 100, 3.5),
    ("quasi-steady, T/τ 1e-17 to 1e-13", 100, 4.0),
    ("quasi-steady, T/τ wider", 100, 4.0),
    ("overflowing differences", 100, 4.5),
    ("amplitudes beyond 2^900 with extreme gains", 100, 4.0),
    ("own terms near and beyond the double range", 100, 3.5),
];

#[test]
fn every_row_agrees_with_the_exact_response_within_the_bound() {
    let mut seen: Vec<(String, usize, f64)> = Vec::new();
    let mut worst_filter = 0.0f64;
    let (mut ordinary, mut beyond, mut rule_r) = (0, 0, 0);
    for row in rows() {
        let (integrator, filter) = row.assert_agrees();
        worst_filter = worst_filter.max(filter);
        match row.exact {
            Exact::Ordinary(_) => ordinary += 1,
            Exact::BeyondRange(_) => beyond += 1,
            Exact::RuleR => rule_r += 1,
        }
        let group = if GROUPS.iter().any(|(name, _, _)| *name == row.case) {
            row.case
        } else {
            "named cases".to_owned()
        };
        match seen.last_mut() {
            Some((name, count, worst)) if *name == group => {
                *count += 1;
                *worst = worst.max(integrator);
            }
            _ => seen.push((group, 1, integrator)),
        }
    }
    // Pinned with the file: a row lost from it, or a broken include, cannot pass vacuously.
    assert_eq!((ordinary, beyond, rule_r), (2_186, 9, 44));
    assert_eq!(seen.len(), GROUPS.len());
    for ((group, count, worst), (name, rows, tripwire)) in seen.iter().zip(GROUPS) {
        assert_eq!((group.as_str(), *count), (name, rows));
        assert!(
            *worst <= tripwire * 1e-16,
            "{name}: worst error {worst:e}, tripwire {tripwire}e-16"
        );
    }
    assert!(
        worst_filter <= 2.5e-16,
        "worst filter error {worst_filter:e}"
    );
}

#[test]
fn a_class_moves_only_the_states_it_has_and_moves_them_alike() {
    for row in rows() {
        let run = |with_i, with_d| {
            let mut parameters = row.parameters;
            (parameters.with_i, parameters.with_d) = (with_i, with_d);
            pid_step(&parameters, row.e, row.states, row.h)
        };
        let PidStates { x_i, x_d } = row.states;
        // P has neither state.
        let p = run(false, false);
        assert_eq!(p.x_i.to_bits(), x_i.to_bits(), "{row:?}");
        assert_eq!(p.x_d.to_bits(), x_d.to_bits(), "{row:?}");
        // The filter state of PD is PID's, and the integrator does not touch it.
        let (pd, pid) = (run(false, true), run(true, true));
        assert_eq!(pd.x_i.to_bits(), x_i.to_bits(), "{row:?}");
        assert_eq!(pd.x_d.to_bits(), pid.x_d.to_bits(), "{row:?}");
        // PI does not read `x_D`.
        let pi = run(true, false);
        assert_eq!(pi.x_d.to_bits(), x_d.to_bits(), "{row:?}");
        let mut parameters = row.parameters;
        (parameters.with_i, parameters.with_d) = (true, false);
        let other = PidStates { x_i, x_d: f64::NAN };
        let blind = pid_step(&parameters, row.e, other, row.h);
        assert!(blind.x_d.is_nan());
        assert_eq!(pi.x_i.to_bits(), blind.x_i.to_bits(), "{row:?}");
    }
}
