//! The bits of the kernel over the fixture, and the work it does for them, as one digest of each
//! for each group of rows.
//!
//! The bound of `fixture_tests.rs` is `1e-11`; this file holds the kernel to the last bit, which
//! does two things. It shows that every cell that runs the suite, on either architecture and in
//! debug and release codegen, returns the same states. And it holds the kernel to its
//! transcription: a sum regrouped or a factor moved changes a few last bits and nothing else, and a
//! threshold read the wrong way at equality often changes the path alone, which the work shows.
//!
//! **The digests do not come from the kernel.** They are those of `listing.py`, the reference
//! transcription under `tools/pid-held-input-step/`, run over the fixture with its three maths
//! functions replaced by `exp`, `expm1` and `log` of the pinned `libm` 0.2.16 (its own are the
//! platform's). The work is what its `CALLS` counts. So a digest that moves means one of two
//! things: the pinned functions changed, or the kernel is no longer the listing. Do not take a new
//! value from the kernel; run the listing again.

use oce_model::determinism::canonicalize_real;

use super::fixture::rows;
use super::trace::{Trace, traced};
use super::{PidStates, PidStepParameters, pid_step};

/// FNV-1a-64 over 64-bit little-endian words for each group: the bits of `x_I` and `x_D` of each
/// row, a NaN as the canonical one; then the row's calls of `exp`, `expm1` and `log`, its products
/// and its evaluations of `LEFT` and `CROSSED`.
const DIGESTS: [(&str, u64, u64); 23] = [
    ("named cases", 0x743f_e9b3_47b9_8359, 0xa50e_441d_ba84_d232),
    (
        "round-1 distribution",
        0x0f44_49dd_ef64_6805,
        0xedd6_7a1a_f7f5_7284,
    ),
    (
        "log-uniform parameters",
        0xfb00_eb45_78e3_f713,
        0xf39e_89da_4fdc_785f,
    ),
    (
        "Ti·Ni overflows",
        0xb5ab_6622_a17a_23b3,
        0x9e8d_33b6_b21c_84d7,
    ),
    (
        "Td/Nd subnormal",
        0xdf76_4549_b5cb_7af7,
        0xb675_5f7f_51a0_ea94,
    ),
    (
        "Td/Nd overflows",
        0xdb75_6edf_b97c_d1be,
        0x99e0_1762_2d09_ee51,
    ),
    ("ρ overflows", 0x91b7_d066_4e62_f6c4, 0xd33b_ee27_d23d_96b4),
    ("ρ underflows", 0xc552_e1c5_c185_82fc, 0x2810_41af_1dfb_50c2),
    (
        "ρ rounds to exactly 1",
        0x6010_232d_13ec_f7b4,
        0xfaa4_a45b_e686_a33d,
    ),
    (
        "a, b at 0, subnormal, huge, infinite",
        0xbde3_4218_8c3a_0bed,
        0xda00_e9d6_2d72_d9c9,
    ),
    (
        "near resonance down to 1e-16, and exact",
        0x3776_9900_8594_db00,
        0x0dc8_59a6_bfa8_8ed9,
    ),
    (
        "exact resonance with huge h",
        0x4dbe_8758_1ce6_ed28,
        0x5faa_9bbc_4769_6926,
    ),
    (
        "e zero, subnormal, huge",
        0x39e9_e016_4f40_06c5,
        0xba6b_3362_0842_495c,
    ),
    (
        "start on a limit",
        0xfe63_cb3e_e636_cb56,
        0x7672_ed9b_d064_8eaa,
    ),
    ("equal limits", 0xbb50_8bb1_3044_6c6e, 0xa9e1_bf83_1813_9020),
    (
        "subnormal switch instants",
        0x81ce_f4db_8ca6_8570,
        0x9102_34ad_352b_9290,
    ),
    (
        "instants within a few ulp of 0 and h",
        0x36c7_c982_b31d_ad0b,
        0x863f_de8e_d84e_9f8a,
    ),
    (
        "h at the driver's bound",
        0xede9_c5d4_b00f_a5f8,
        0xb372_3e71_b6e2_6bad,
    ),
    (
        "quasi-steady, T/τ 1e-17 to 1e-13",
        0xa1a6_7f60_4896_85ec,
        0x575e_f9cd_14b5_1891,
    ),
    (
        "quasi-steady, T/τ wider",
        0xc2d2_e478_4129_dbac,
        0x95f6_ec49_22c2_85e9,
    ),
    (
        "overflowing differences",
        0xb773_2f2d_bc28_cefd,
        0x9cc5_d777_9339_0fd1,
    ),
    (
        "amplitudes beyond 2^900 with extreme gains",
        0x1912_0c6d_b8fa_7bda,
        0x12b0_50a8_9af0_d490,
    ),
    (
        "own terms near and beyond the double range",
        0x27d7_742c_5c71_d3dc,
        0x1dd4_bb98_cd47_51fb,
    ),
];

fn fnv_1a(digest: u64, word: u64) -> u64 {
    word.to_le_bytes().iter().fold(digest, |digest, &byte| {
        (digest ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn state_bits(states: PidStates) -> [u64; 2] {
    [states.x_i, states.x_d].map(|state| canonicalize_real(state).to_bits())
}

fn work(trace: &Trace) -> [u64; 3] {
    [trace.maths_calls, trace.products, trace.predicates].map(u64::from)
}

#[test]
fn the_states_and_the_work_are_the_listings_over_the_pinned_maths_functions() {
    const START: u64 = 0xcbf2_9ce4_8422_2325;
    let mut digests: Vec<(&str, u64, u64)> = Vec::new();
    for row in rows() {
        let group = DIGESTS
            .iter()
            .map(|(name, _, _)| *name)
            .find(|name| *name == row.case)
            .unwrap_or("named cases");
        if digests.last().is_none_or(|(name, _, _)| *name != group) {
            digests.push((group, START, START));
        }
        let (after, trace) = traced(|| row.run());
        let (_, states, path) = digests.last_mut().unwrap();
        *states = state_bits(after).into_iter().fold(*states, fnv_1a);
        *path = work(&trace).into_iter().fold(*path, fnv_1a);
    }
    let spelled = |digests: &[(&str, u64, u64)]| -> Vec<String> {
        digests
            .iter()
            .map(|(name, states, work)| format!("{name}: {states:#018x} {work:#018x}"))
            .collect()
    };
    assert_eq!(spelled(&digests), spelled(&DIGESTS));
}

/// A PID step that a rule of the leave test decides at a rounding tie, which no row of the fixture
/// meets. States and work are the listing's, as above.
struct Tie {
    /// `k`, `Ti`, `Td`, `Ni`, `Nd`, `yMin`, `yMax`, `e`, `x_I`, `x_D` and `h`, by their bits.
    inputs: [u64; 11],
    states: [u64; 2],
    work: [u64; 3],
}

const TIES: [Tie; 2] = [
    // L4 with `ρ > 1`: the extremum is past, and the sum rounds to an output still at the limit.
    Tie {
        inputs: [
            0x3ff7_68c1_fb79_4e23,
            0x4034_d1d1_a80c_a9d7,
            0x3dee_bf58_611e_c95b,
            0x4061_1f46_bcff_882d,
            0x4050_8043_a413_002b,
            0x0000_0000_0000_0000,
            0x3ff0_0000_0000_0000,
            0x3f21_b582_d6eb_2b2b,
            0x3fef_fe61_723c_2c90,
            0xbfa4_e255_9ed4_d6f5,
            0x3df5_330f_0e2d_5cba,
        ],
        states: [0x3fef_fe61_723c_2c81, 0x3f21_b582_d6eb_2b2b],
        work: [389, 337, 126],
    },
    // L5 with `W` rounded below zero: the output has left from the first instant on.
    Tie {
        inputs: [
            0x3fd8_c572_6811_35d5,
            0x3f60_69bd_65b3_7fe7,
            0x3f5d_5b63_c872_0e59,
            0x3fe1_fd48_0666_1790,
            0x3ff9_7413_3908_4d3b,
            0xbfef_e66c_c50e_e922,
            0x3f69_933a_f116_ddce,
            0x3fb9_ef58_1676_8f71,
            0xbfad_c39c_9058_64db,
            0x3fb0_c524_8ef6_b9aa,
            0x3ef6_5d1f_f689_1249,
        ],
        states: [0xbfad_8ce7_8ba1_95a4, 0x3fb0_f126_cfd4_f554],
        work: [344, 331, 125],
    },
];

#[test]
fn a_leave_decided_at_a_rounding_tie_takes_the_path_of_the_listing() {
    for tie in &TIES {
        let [k, ti, td, ni, nd, y_min, y_max, e, x_i, x_d, h] = tie.inputs.map(f64::from_bits);
        let parameters = PidStepParameters {
            with_i: true,
            with_d: true,
            k,
            ti,
            td,
            ni,
            nd,
            y_min,
            y_max,
        };
        let (after, trace) = traced(|| pid_step(&parameters, e, PidStates { x_i, x_d }, h));
        assert_eq!(state_bits(after), tie.states);
        assert_eq!(work(&trace), tie.work);
    }
}
