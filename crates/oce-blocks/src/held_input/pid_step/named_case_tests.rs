//! Every named regression case of `tools/pid-held-input-step/fuzz.py`, one test each, against the
//! oracle's states (section 11, item 2 of the note): the integrator state to `1e-11` of the scale
//! of section 6, the filter state to `1e-13`, and a NaN for the two cases of rule R.

use super::fixture::{Exact, named, rows};

macro_rules! named_cases {
    ($($test:ident: $case:literal;)*) => {
        const NAMED: &[&str] = &[$($case),*];
        $(
            #[test]
            fn $test() {
                named($case).assert_agrees();
            }
        )*
    };
}

named_cases! {
    quasi_steady_leave_h_2500: "M1 quasi-steady leave, h = 2500";
    quasi_steady_leave_h_3000: "M1 quasi-steady leave, h = 3000";
    rho_rounds_to_1_h_1e16: "M2 ρ rounds to 1, h = 1e16";
    exact_resonance_h_5e307_negative_derivative_term: "M2 exact resonance, h = 5e307, D0 < 0";
    exact_resonance_h_5e307_no_derivative_term: "M2 exact resonance, h = 5e307, D0 = 0";
    exact_resonance_h_5e307_positive_derivative_term: "M2 exact resonance, h = 5e307, D0 > 0";
    step_numbers_at_both_extremes: "round-4 fuzz, a and b extreme";
    zero_error_leave_h_a_quarter: "zero error leave, h = 0.25";
    zero_error_leave_h_5: "zero error leave, h = 5";
    zero_error_leave_h_20: "zero error leave, h = 20";
    zero_error_leave_h_60: "zero error leave, h = 60";
    zero_error_leave_h_900: "zero error leave, h = 900";
    zero_error_leave_h_1e5: "zero error leave, h = 1e5";
    zero_error_leave_h_4_5e5: "zero error leave, h = 4.5e5";
    zero_error_leave_mirrored_h_900: "zero error leave, mirrored, h = 900";
    e_5e_minus_324_h_900: "e = 5e-324, h = 900";
    e_minus_5e_minus_324_h_900: "e = -5e-324, h = 900";
    e_1e_minus_17_h_60: "e = 1e-17, h = 60";
    e_minus_1e_minus_17_h_60: "e = -1e-17, h = 60";
    ti_1e308_ni_10: "Ti = 1e308, Ni = 10";
    ti_ni_1e_minus_13_td_1e300: "Ti = Ni = 1e-13, Td = 1e300";
    defaults_h_1e307: "defaults, h = 1e307";
    defaults_h_at_the_drivers_bound: "defaults, h at the driver's bound";
    td_1e_minus_13_nd_max_subnormal_instant: "Td = 1e-13, Nd = MAX, subnormal instant";
    the_error_difference_overflows: "M4 e − x_D overflows";
    the_excess_overflows: "M4 w − L overflows";
    proportional_term_beyond_the_double_range: "proportional term beyond the double range";
    derivative_term_beyond_the_double_range: "derivative term beyond the double range";
    proportional_term_just_inside_the_double_range: "proportional term just inside the double range";
    tiny_error_beside_a_huge_limit_and_huge_gains: "tiny error beside a huge limit and huge gains";
    pi_leave_and_cross: "PI, leave and cross";
    pi_held_at_a_limit: "PI, held at a limit";
    rho_rounds_to_1_with_e_minus_1e_minus_17_h_60: "ρ rounds to 1 with e = -1e-17, h = 60";
    near_resonance_with_e_minus_1e_minus_17_h_60: "T/τ = 1 − 1e-9 with e = -1e-17, h = 60";
    equality_unit_step_in_the_gain: "equality: a = 1 in G2";
    equality_unit_step_in_the_leave: "equality: a = 1 in L2";
    equality_unit_shape: "equality: z = 1 in H5";
    equality_the_second_phase_starts_at_the_end: "equality: t_σ = h in I11";
    equality_no_excess: "equality: u₀ = 0 in V2";
}

#[test]
fn every_named_case_of_the_fixture_has_its_test() {
    // The named cases come first in the file; a stratum's name stands on 100 rows.
    let labels: Vec<String> = rows().map(|row| row.case).collect();
    let named: Vec<&String> = labels
        .iter()
        .filter(|label| labels.iter().filter(|other| other == label).count() == 1)
        .collect();
    assert_eq!(named, NAMED);
    assert_eq!(labels[..NAMED.len()], *NAMED);
}

#[test]
fn the_named_cases_hold_what_the_note_says_of_them() {
    let rule_r: Vec<&str> = NAMED
        .iter()
        .copied()
        .filter(|case| named(case).exact == Exact::RuleR)
        .collect();
    assert_eq!(
        rule_r,
        [
            "proportional term beyond the double range",
            "derivative term beyond the double range",
        ]
    );
    // Section 8: the state of the M1 input, to the digits the note prints.
    let m1 = named("M1 quasi-steady leave, h = 2500");
    assert_eq!(m1.exact, Exact::Ordinary(-0.804_584_593_327_129_2));
}
