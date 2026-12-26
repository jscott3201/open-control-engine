//! Tests for the `CDL.Reals.Derivative` filtered-derivative block: the upstream three-input
//! connector contract (`k`, `T`, `u` all live), the exact response to held inputs, the raw-`T`
//! initial equation, the `100*eps` time-constant floor with its one-shot warn, and non-finite
//! input propagation. Expected traces solve `y = (k/T_nonZero)*(u-x)`,
//! `der(x) = (u-x)/T_nonZero` with `u` and `T_nonZero` held from frame to frame
//! (`docs/design/block-wise-hold.md` §2) by hand: a value is either exact in binary64, where the
//! state has reached the input, or the double nearest a closed form in `e`, computed by script
//! with 90 digits. The rules of the frame driver's passes are in `interval_rules`.

use std::cell::RefCell;

use oce_model::{ParamTable, Value};

use super::{Block, BlockKind, Derivative, Diagnostics, NoopDiagnostics};
use crate::held_input_test_support::units_apart;
use crate::tests::clocked_region::Region;

mod interval_rules;

const CANONICAL_NAN: u64 = 0x7ff8_0000_0000_0000;
const T_FLOOR_WARNING: &str = "Derivative: time-constant input T is NaN or below the 100*eps floor; clamping T_nonZero to 1e-13";

#[derive(Default)]
struct CapturingDiagnostics {
    events: RefCell<Vec<(String, String, f64)>>,
}

impl Diagnostics for CapturingDiagnostics {
    fn warn(&self, source: &str, _: u32, code: crate::RuntimeWarningCode, message: &str, t: f64) {
        assert_eq!(
            code,
            crate::RuntimeWarningCode::DerivativeTimeConstantClamped
        );
        self.events
            .borrow_mut()
            .push((source.to_string(), message.to_string(), t));
    }
}

fn init_region(block: &dyn Block) -> Region {
    Region::seeded(block, &ParamTable::default())
}

/// `Derivative` inputs in the upstream connector declaration order `k, T, u`.
fn derivative_inputs(k: f64, t_const: f64, u: f64) -> [Value; 3] {
    [Value::Real(k), Value::Real(t_const), Value::Real(u)]
}

/// The output at `t`, without taking the frame.
fn derivative_emit(
    block: &Derivative,
    region: &Region,
    t: f64,
    k: f64,
    t_const: f64,
    u: f64,
) -> Value {
    let out = region.emitted(block, t, &derivative_inputs(k, t_const, u));
    assert_eq!(out.len(), 1, "Derivative must emit one output");
    out[0].clone()
}

fn derivative_tick_with_diag(
    block: &Derivative,
    region: &mut Region,
    t: f64,
    k: f64,
    t_const: f64,
    u: f64,
    diag: &dyn Diagnostics,
) -> Value {
    let out = region.frame(block, t, &derivative_inputs(k, t_const, u), diag);
    assert_eq!(out.len(), 1, "Derivative must emit one output");
    out[0].clone()
}

fn derivative_tick(
    block: &Derivative,
    region: &mut Region,
    t: f64,
    k: f64,
    t_const: f64,
    u: f64,
) -> Value {
    let diag = NoopDiagnostics;
    derivative_tick_with_diag(block, region, t, k, t_const, u, &diag)
}

/// Drive a `Derivative` across `(t, k, T, u)` ticks — `k`/`T` are live inputs upstream.
fn derivative_drive_with_diag(
    block: &Derivative,
    steps: &[(f64, f64, f64, f64)],
    diag: &dyn Diagnostics,
) -> (Vec<Value>, Region) {
    let mut region = init_region(block);
    let mut trace = Vec::with_capacity(steps.len());
    for &(t, k, t_const, u) in steps {
        trace.push(derivative_tick_with_diag(
            block,
            &mut region,
            t,
            k,
            t_const,
            u,
            diag,
        ));
    }
    (trace, region)
}

fn derivative_drive(block: &Derivative, steps: &[(f64, f64, f64, f64)]) -> (Vec<Value>, Region) {
    let diag = NoopDiagnostics;
    derivative_drive_with_diag(block, steps, &diag)
}

fn assert_trace_bits(got: &[Value], want: &[u64]) {
    assert_eq!(got.len(), want.len());
    for (idx, (got, want)) in got.iter().zip(want).enumerate() {
        let want = Value::Real(f64::from_bits(*want));
        assert!(got.bit_eq(&want), "trace[{idx}] got {got:?}, want {want:?}");
    }
}

fn assert_real_bits(got: &Value, want: u64) {
    let want = Value::Real(f64::from_bits(want));
    assert!(got.bit_eq(&want), "got {got:?}, want {want:?}");
}

/// `got` within a few rounding errors of the closed form `want`. The output is a difference from
/// the input times a gain, so the bound is in units of the output itself, and the cases keep that
/// difference of the order of the input.
#[track_caller]
fn assert_near(got: &Value, want: f64) {
    let Value::Real(y) = got else {
        panic!("expected a Real, got {got:?}");
    };
    let units = units_apart(*y, want);
    assert!(units <= 16, "got {y:e}, want {want:e}: {units} units");
}

#[test]
fn derivative_contract_is_three_input_stateful_feedthrough() {
    // Upstream 3-input signature (k, T, u — declaration order); ALL THREE feed through: the
    // gain and time constant are live RealInputs, so a same-tick change to any of them changes y.
    let derivative = Derivative::default();
    assert_eq!(derivative.kind(), BlockKind::Stateful);
    assert_eq!(derivative.signature().inputs.len(), 3);
    assert_eq!(derivative.signature().outputs.len(), 1);
    for input in 0..3 {
        assert!(
            derivative.feeds_through(input, 0),
            "Derivative input {input} must feed through"
        );
    }
    // State: filter word x, the one-shot T-floor warn latch, the held u and the held T_nonZero;
    // no previous time.
    assert_eq!(derivative.state_len(), 4);
}

#[test]
fn derivative_nan_y_start_seed_emits_canonical_nan_bits() {
    let negative_nan = f64::from_bits(0xfff8_0000_0000_0000);
    let derivative = Derivative {
        y_start: negative_nan,
    };
    // First tick: x0 = u - T*y_start/k is NaN, so y = (k/T_nonZero)*(u - x0) is NaN — emitted
    // canonicalized. k=1, T=0.1 are live inputs.
    assert_real_bits(
        &derivative_emit(&derivative, &init_region(&derivative), 0.0, 1.0, 0.1, 1.0),
        CANONICAL_NAN,
    );
}

#[test]
fn derivative_starts_from_y_start_and_decays_as_the_exact_exponential() {
    // Steps are (t, k, T, u): k and T are live inputs held constant here. x(0) = u - T*y_start/k
    // = 0.875, so y(0) = 0.25. Over the first interval the held u is 1, so x = 1 - 0.125 e^-0.5;
    // over the second it is 2.
    let yd = Derivative { y_start: 0.25 };
    let steps = [
        (0.0, 2.0, 1.0, 1.0),
        (0.5, 2.0, 1.0, 2.0),
        (1.0, 2.0, 1.0, 2.0),
    ];
    let (trace, region) = derivative_drive(&yd, &steps);
    assert_real_bits(&trace[0], 0.25f64.to_bits());
    assert_near(&trace[1], 2.151_632_664_928_158_5);
    assert_near(&trace[2], 1.305_031_179_718_127_3);
    // y = 2*(2 - x), so the state is 2 - y/2.
    assert!((f64::from_bits(region[0]) - (2.0 - 1.305_031_179_718_127_3 / 2.0)).abs() < 1e-15);

    // A step of 1 with T a hundredth of the frame: the output is k/T at its own frame, and by the
    // next one the filter has reached the input itself, so the output is zero, bit for bit.
    let fast = Derivative { y_start: 0.0 };
    let steps = [
        (0.0, 1.0, 0.01, 0.0),
        (1.0, 1.0, 0.01, 1.0),
        (2.0, 1.0, 0.01, 1.0),
        (3.0, 1.0, 0.01, 1.0),
    ];
    let (trace, region) = derivative_drive(&fast, &steps);
    assert_trace_bits(&trace, &[0.0, 100.0, 0.0, 0.0].map(f64::to_bits));
    assert_eq!(region[0], 1.0f64.to_bits());
}

#[test]
fn derivative_gain_and_time_constant_inputs_act_live() {
    // Upstream declares k and T as RealInput connectors: changing either mid-run changes y on
    // the SAME tick (feedthrough), with no re-initialization, and T governs the filter over the
    // interval that starts at its frame. After the step to 1 at t=0.1, x = 1 - e^-s with s the
    // time constants since: 0.2 at t=0.2, 0.4 at t=0.3, and 0.4 a frame from there on (T=0.25).
    // So y is 2; (2.5/0.5)*e^-0.2; (2.5/0.25)*e^-0.4; 0 (k=0); and (1/0.25)*(-1-x) at s = 1.2.
    let block = Derivative { y_start: 0.0 };
    let steps = [
        (0.0, 1.0, 0.5, 0.0),
        (0.1, 1.0, 0.5, 1.0),
        (0.2, 2.5, 0.5, 1.0),
        (0.3, 2.5, 0.25, 1.0),
        (0.4, 0.0, 0.25, 1.0),
        (0.5, 1.0, 0.25, -1.0),
    ];
    let (trace, _region) = derivative_drive(&block, &steps);
    let want = [
        0.0,
        2.0,
        4.093_653_765_389_909,
        6.703_200_460_356_393,
        0.0,
        -6.795_223_152_351_191,
    ];
    for (got, want) in trace.iter().zip(want) {
        assert_near(got, want);
    }
}

#[test]
fn derivative_feedthrough_perturbation_and_determinism_are_pinned() {
    // All three inputs (k, T, u) feed through: perturbing any one of them on the emit tick
    // changes y without touching state. Baseline: k=1, T=0.1, x=1 after the t=0 tick.
    let block = Derivative { y_start: 0.0 };
    let mut region = init_region(&block);
    derivative_tick(&block, &mut region, 0.0, 1.0, 0.1, 1.0);
    let low = derivative_emit(&block, &region, 1.0, 1.0, 0.1, 1.0);
    let u_perturbed = derivative_emit(&block, &region, 1.0, 1.0, 0.1, 2.0);
    let k_perturbed = derivative_emit(&block, &region, 1.0, 3.0, 0.1, 2.0);
    let t_perturbed = derivative_emit(&block, &region, 1.0, 1.0, 0.2, 2.0);
    assert_real_bits(&low, 0.0f64.to_bits());
    assert_real_bits(&u_perturbed, 10.0f64.to_bits());
    assert_real_bits(&k_perturbed, 30.0f64.to_bits());
    assert_real_bits(&t_perturbed, 5.0f64.to_bits());

    let steps = [
        (0.0, 1.0, 0.1, 0.2),
        (0.1, 1.0, 0.1, 0.3),
        (0.2, 1.0, 0.1, 0.3),
        (0.4, 1.0, 0.1, 0.1),
    ];
    let (trace_a, region_a) = derivative_drive(&block, &steps);
    let (trace_b, region_b) = derivative_drive(&block, &steps);
    for (idx, (a, b)) in trace_a.iter().zip(&trace_b).enumerate() {
        assert!(a.bit_eq(b), "trace[{idx}] {a:?} vs {b:?}");
    }
    assert_eq!(region_a, region_b);
}

#[test]
fn derivative_time_constant_at_or_below_floor_clamps_and_warns_once() {
    // T at/below the 100*eps floor: zero (the upstream-documented "ideal derivative" wiring),
    // negative, and subnormal all clamp T_nonZero to exactly 1e-13 while the INITIAL equation
    // still uses RAW T. Tick 0 (T=0, y_start=0.5): x0 = u - 0*y_start/k = u exactly, so y must
    // be exactly +0.0 — a mutant that fed the CLAMPED T into the initial equation would emit
    // 0x3fdff973cafa8000 (~0.4996) instead. Tick 1 (T=-1): y = (2/1e-13)*(2-1) = 2e13. Tick 2
    // (T=5e-324 subnormal): the held floor has brought x to the held 2 itself, so y is +0.0. A
    // filter one unit in the last place short of it would emit (1/1e-13)*4.4e-16 = 0.0044.
    let block = Derivative { y_start: 0.5 };
    let diag = CapturingDiagnostics::default();
    let steps = [
        (0.0, 2.0, 0.0, 1.0),
        (1.0, 2.0, -1.0, 2.0),
        (2.0, 1.0, 5e-324, 2.0),
    ];
    let (trace, region) = derivative_drive_with_diag(&block, &steps, &diag);
    assert_trace_bits(
        &trace,
        &[
            0x0000_0000_0000_0000,
            0x42b2_309c_e540_0000,
            0x0000_0000_0000_0000,
        ],
    );
    assert_eq!(region[0], 2.0f64.to_bits());

    // Three consecutive clamped ticks warn exactly ONCE (per-instance latch), at the first one.
    let events = diag.events.borrow();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "CDL.Reals.Derivative");
    assert_eq!(events[0].1, T_FLOOR_WARNING);
    assert_eq!(events[0].2.to_bits(), 0.0f64.to_bits());
}

#[test]
fn derivative_time_constant_at_floor_boundary_does_not_warn() {
    // Upstream annotates T(min=100*eps): T EQUAL to the floor is legal, must not warn, and
    // passes through the clamp unchanged.
    let block = Derivative { y_start: 0.0 };
    let mut region = init_region(&block);
    let diag = CapturingDiagnostics::default();
    let floor = 100.0 * 1e-15;
    let y = derivative_tick_with_diag(&block, &mut region, 0.0, 1.0, floor, 1.0, &diag);
    // y_start=0 seeds x0 = u, so y = (1/1e-13)*(u - u) = +0.0.
    assert_real_bits(&y, 0.0f64.to_bits());
    assert!(
        diag.events.borrow().is_empty(),
        "T == 100*eps must not warn"
    );
}

#[test]
fn derivative_first_tick_zero_gain_seeds_state_from_u() {
    // The |k| < eps branch of the initial equation is the divide-by-zero guard: with k=0 and
    // y_start != 0 it seeds x0 = u (deleting the guard gives x0 = u - inf = -inf, so y0 = NaN
    // and every later tick is poisoned). k=0 at startup is legitimate autotuner wiring.
    let block = Derivative { y_start: 0.5 };
    let steps = [
        (0.0, 0.0, 0.5, 2.0),
        (0.5, 1.0, 0.5, 2.0),
        (1.0, 1.0, 0.5, 3.0),
    ];
    let mut region = init_region(&block);
    let mut trace = Vec::new();
    for &(t, k, t_const, u) in &steps {
        trace.push(derivative_tick(&block, &mut region, t, k, t_const, u));
    }
    // x0 = 2 (guard), and the held u is 2 over both intervals, so x stays 2: t=0.5 emits
    // 2*(2-2)=0 and t=1.0 emits (1/0.5)*(3-2) = 2.0 — finite, exact.
    assert_trace_bits(
        &trace,
        &[
            0x0000_0000_0000_0000,
            0x0000_0000_0000_0000,
            2.0f64.to_bits(),
        ],
    );

    // Signed-zero pin (TESTING.md boundary): at t=1.5 x = 3 - e^-1, so a k=0 emit
    // with u-x < 0 is +0.0 * negative = MINUS zero, bit-exact.
    let neg_zero = derivative_emit(&block, &region, 1.5, 0.0, 0.5, 1.0);
    assert_real_bits(&neg_zero, 0x8000_0000_0000_0000);
}

#[test]
fn derivative_mid_run_nan_gain_is_transient_and_state_recovers() {
    // The state update never reads k after the first tick, so a NaN on the k wire yields a
    // canonical-NaN y for THAT tick only; x keeps filtering toward u and the next finite-k tick
    // emits the value of the untainted walk: x = 1 - e^-1, y = (1/0.5)*e^-1.
    let block = Derivative { y_start: 0.0 };
    let diag = CapturingDiagnostics::default();
    let steps = [
        (0.0, 1.0, 0.5, 0.0),
        (0.5, f64::NAN, 0.5, 1.0),
        (1.0, 1.0, 0.5, 1.0),
    ];
    let (trace, _region) = derivative_drive_with_diag(&block, &steps, &diag);
    assert_trace_bits(&trace[..2], &[0x0000_0000_0000_0000, CANONICAL_NAN]);
    assert_near(&trace[2], 0.735_758_882_342_884_7);
    // The warn channel is for the T floor only; a NaN gain is plain IEEE propagation.
    assert!(diag.events.borrow().is_empty());

    // Infinite gain feeds through as IEEE infinity (u != x), not a clamp or a panic.
    let block = Derivative { y_start: 0.0 };
    let mut region = init_region(&block);
    derivative_tick(&block, &mut region, 0.0, 1.0, 0.5, 0.0);
    let inf_gain = derivative_emit(&block, &region, 0.5, f64::INFINITY, 0.5, 1.0);
    assert_real_bits(&inf_gain, 0x7ff0_0000_0000_0000);
}

#[test]
fn derivative_first_tick_non_finite_seed_poisons_state() {
    // Whenever the |k| < eps guard is NOT taken (NaN k included — |NaN| < eps is false), the
    // initial equation x = u - T*y_start/k reads both wires on the first tick: a NaN k or a
    // NaN T seeds x = NaN, and the filter keeps NaN forever — later finite inputs do
    // not recover. This is deliberate IEEE propagation, pinned here as canonical-NaN emits.
    let nan_gain = Derivative { y_start: 0.5 };
    let (trace, _region) = derivative_drive(
        &nan_gain,
        &[(0.0, f64::NAN, 0.5, 1.0), (0.5, 1.0, 0.5, 1.0)],
    );
    assert_trace_bits(&trace, &[CANONICAL_NAN, CANONICAL_NAN]);

    // NaN T on the first tick additionally crosses the clamp in update_state, so the one-shot
    // T-floor warn fires at t=0 even though the emitted y is already NaN.
    let nan_time_constant = Derivative { y_start: 0.5 };
    let diag = CapturingDiagnostics::default();
    let (trace, _region) = derivative_drive_with_diag(
        &nan_time_constant,
        &[(0.0, 1.0, f64::NAN, 1.0), (0.5, 1.0, 0.5, 1.0)],
        &diag,
    );
    assert_trace_bits(&trace, &[CANONICAL_NAN, CANONICAL_NAN]);
    let events = diag.events.borrow();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "CDL.Reals.Derivative");
    assert_eq!(events[0].1, T_FLOOR_WARNING);
    assert_eq!(events[0].2.to_bits(), 0.0f64.to_bits());
}

#[test]
fn derivative_mid_run_nan_time_constant_floors_deterministically_and_warns() {
    // Mid-run NaN T is dropped by det_max on EVERY arch (raw f64::max diverges between aarch64
    // fmaxnm and x86_64 for signaling NaN): T_nonZero = 1e-13, so y = (1/1e-13)*(2-0) = 2e13 —
    // huge but finite and bit-pinned — and the same tick's warn makes the fault visible. Over the
    // interval it starts, the floored T brings x to the held 2 itself, so the recovered T=0.5 tick
    // emits +0.0.
    let block = Derivative { y_start: 0.0 };
    let diag = CapturingDiagnostics::default();
    let steps = [
        (0.0, 1.0, 0.5, 0.0),
        (0.5, 1.0, f64::NAN, 2.0),
        (1.0, 1.0, 0.5, 2.0),
    ];
    let (trace, region) = derivative_drive_with_diag(&block, &steps, &diag);
    assert_trace_bits(
        &trace,
        &[
            0x0000_0000_0000_0000,
            0x42b2_309c_e540_0000,
            0x0000_0000_0000_0000,
        ],
    );
    assert_eq!(region[0], 2.0f64.to_bits());

    let events = diag.events.borrow();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "CDL.Reals.Derivative");
    assert_eq!(events[0].1, T_FLOOR_WARNING);
    assert_eq!(events[0].2.to_bits(), 0.5f64.to_bits());
}

#[test]
fn derivative_signaling_nan_time_constant_floors_identically_across_arches() {
    // Pins the det_max clamp itself: a SIGNALING NaN (0x7ff0_0000_0000_0001) is constructible
    // in safe Rust and reaches the T wire uncanonicalized through the host input path. Raw
    // f64::max would return the quieted NaN on aarch64 (fmaxnm) but the floor on x86_64 —
    // a cross-arch bit divergence; det_max drops the NaN before any intrinsic, so BOTH arches
    // must emit the same 2e13 the quiet-NaN test pins. A mutant reverting positive() to raw
    // .max fails this test on the arm64 determinism-matrix leg (y becomes NaN).
    let signaling_nan = f64::from_bits(0x7ff0_0000_0000_0001);
    assert!(signaling_nan.is_nan());

    let block = Derivative { y_start: 0.0 };
    let diag = CapturingDiagnostics::default();
    let steps = [
        (0.0, 1.0, 0.5, 0.0),
        (0.5, 1.0, signaling_nan, 2.0),
        (1.0, 1.0, 0.5, 2.0),
    ];
    let (trace, region) = derivative_drive_with_diag(&block, &steps, &diag);
    assert_trace_bits(
        &trace,
        &[
            0x0000_0000_0000_0000,
            0x42b2_309c_e540_0000,
            0x0000_0000_0000_0000,
        ],
    );
    assert_eq!(region[0], 2.0f64.to_bits());
    assert_eq!(
        diag.events.borrow().len(),
        1,
        "sNaN T must warn like quiet NaN"
    );
}

#[test]
fn derivative_first_tick_sub_eps_gain_seeds_from_u_without_reading_t() {
    // The seed guard is |k| < eps (eps = 1e-15), not k == 0: a sub-eps nonzero gain takes the
    // guard branch, which never touches T — so even a first-tick NaN T seeds x = u and the
    // block stays fully recoverable (the T-floor warn still fires). A mutant tightening the
    // guard to k == 0.0 would run u - NaN*y_start/k, poison x, and fail every row below.
    let block = Derivative { y_start: 0.5 };
    let diag = CapturingDiagnostics::default();
    let steps = [
        (0.0, 5e-16, f64::NAN, 2.0),
        (0.5, 1.0, 0.5, 2.0),
        (1.0, 1.0, 0.5, 3.0),
    ];
    let (trace, _region) = derivative_drive_with_diag(&block, &steps, &diag);
    // x0 = u = 2 (guard); y0 = (5e-16/1e-13)*(2-2) = +0.0; then the same recovery walk as the
    // k=0 seed test: 0.0 at t=0.5 (u == x) and exactly 2.0 at t=1.0.
    assert_trace_bits(
        &trace,
        &[
            0x0000_0000_0000_0000,
            0x0000_0000_0000_0000,
            2.0f64.to_bits(),
        ],
    );
    let events = diag.events.borrow();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].1, T_FLOOR_WARNING);
    assert_eq!(events[0].2.to_bits(), 0.0f64.to_bits());
}

#[test]
fn derivative_infinite_gain_and_time_constant_follow_ieee_propagation() {
    // The four Inf cells, each pinned bit-exactly (independent IEEE walk). None of them warns:
    // +inf T is ABOVE the floor, and the warn channel is for the T floor only.
    let diag = CapturingDiagnostics::default();

    // Inf k on the FIRST tick is TRANSIENT here (asymmetric with NaN k, which poisons): with
    // these pinned magnitudes T*y_start = 0.25 stays finite, so T*y_start/inf == 0 and x seeds
    // to u exactly; only that tick's y is NaN (inf * 0), and the next finite-k tick emits from
    // clean state. (Were T*y_start to overflow to inf, inf/inf = NaN would poison instead —
    // the documented poison invariant, not this transient cell.)
    let inf_gain_seed = Derivative { y_start: 0.5 };
    let (trace, _region) = derivative_drive_with_diag(
        &inf_gain_seed,
        &[(0.0, f64::INFINITY, 0.5, 1.0), (0.5, 1.0, 0.5, 1.0)],
        &diag,
    );
    assert_trace_bits(&trace, &[CANONICAL_NAN, 0x0000_0000_0000_0000]);

    // Inf T on the FIRST tick with y_start != 0 poisons: x seeds to u - inf = -inf, so the first
    // emit is inf*0 = NaN. Over the interval the held T is infinite too, and an infinite x with a
    // decay that is not complete is NaN (inf*0 again), so every later emit is NaN.
    let inf_time_constant_seed = Derivative { y_start: 0.5 };
    let (trace, _region) = derivative_drive_with_diag(
        &inf_time_constant_seed,
        &[(0.0, 1.0, f64::INFINITY, 1.0), (0.5, 1.0, 0.5, 1.0)],
        &diag,
    );
    assert_trace_bits(&trace, &[CANONICAL_NAN, CANONICAL_NAN]);

    // Inf T on the FIRST tick with y_start == 0 poisons with NaN instead: inf * 0 = NaN inside
    // the initial equation.
    let inf_time_constant_zero_start = Derivative { y_start: 0.0 };
    let (trace, _region) = derivative_drive_with_diag(
        &inf_time_constant_zero_start,
        &[(0.0, 1.0, f64::INFINITY, 1.0), (0.5, 1.0, 0.5, 1.0)],
        &diag,
    );
    assert_trace_bits(&trace, &[CANONICAL_NAN, CANONICAL_NAN]);

    // Inf T MID-run zeroes y, (1/inf)*(2-0) = +0.0, and freezes the state over the interval it
    // starts: h/inf = 0 keeps x at 0. The recovered tick emits (1/0.5)*(2-0) = 4.0 — a floored-T
    // mutant would have brought x to 2 and emitted 0 instead.
    let inf_time_constant_mid_run = Derivative { y_start: 0.0 };
    let (trace, _region) = derivative_drive_with_diag(
        &inf_time_constant_mid_run,
        &[
            (0.0, 1.0, 0.5, 0.0),
            (0.5, 1.0, f64::INFINITY, 2.0),
            (1.0, 1.0, 0.5, 2.0),
        ],
        &diag,
    );
    assert_trace_bits(
        &trace,
        &[
            0x0000_0000_0000_0000,
            0x0000_0000_0000_0000,
            4.0f64.to_bits(),
        ],
    );

    assert!(
        diag.events.borrow().is_empty(),
        "infinite k/T must never trip the T-floor warn"
    );
}

#[test]
fn derivative_mid_run_non_finite_input_poisons_state_without_warning() {
    // The u wire has no guard at all: a mid-run non-finite u enters the filter over the interval
    // it starts and poisons x, with a NaN permanently — the OPPOSITE of the mid-run non-finite-k transience — and
    // the T-floor warn channel stays silent (T is finite and legal). Pinned so the documented
    // policy stays honest about the undiagnosed cell.
    let block = Derivative { y_start: 0.0 };
    let diag = CapturingDiagnostics::default();
    let steps = [
        (0.0, 1.0, 0.5, 0.0),
        (0.5, 1.0, 0.5, f64::NAN),
        (1.0, 1.0, 0.5, 1.0),
    ];
    let (trace, region) = derivative_drive_with_diag(&block, &steps, &diag);
    assert_trace_bits(
        &trace,
        &[0x0000_0000_0000_0000, CANONICAL_NAN, CANONICAL_NAN],
    );
    assert!(f64::from_bits(region[0]).is_nan());

    // Infinite u poisons through the same route, but as ±inf rather than NaN: the poisoned
    // state emits (1/0.5)*(1 - inf) = -inf on the recovery tick (emit_real canonicalizes only
    // NaN, so the inf bits pass through unchanged). What the next interval makes of it depends on
    // its length: `interval_rules`.
    let block = Derivative { y_start: 0.0 };
    let steps = [
        (0.0, 1.0, 0.5, 0.0),
        (0.5, 1.0, 0.5, f64::INFINITY),
        (1.0, 1.0, 0.5, 1.0),
    ];
    let (trace, region) = derivative_drive_with_diag(&block, &steps, &diag);
    assert_trace_bits(
        &trace,
        &[
            0x0000_0000_0000_0000,
            0x7ff0_0000_0000_0000,
            0xfff0_0000_0000_0000,
        ],
    );
    assert_eq!(region[0], f64::INFINITY.to_bits());

    assert!(diag.events.borrow().is_empty());
}
