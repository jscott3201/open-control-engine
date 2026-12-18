//! The one place `oce-blocks` gets floating-point math that `core` lacks (issue #399).
//!
//! The crate builds `no_std + alloc`, and on the pinned Rust 1.97.1 toolchain `core` carries only
//! the exact sign/compare/scale `f64` methods. Every other `f64` operation is a `std` method there,
//! so this module re-exports the pinned pure-Rust `libm` 0.2.16 implementation instead, and every
//! block calls `math::<fn>`. The strict-bit evidence (`docs/strict-bit-evidence.md`) is bound to
//! these exact `libm` functions, so changing one here is a numerics change, not a refactor.
//! `clippy.toml` lists the `std` methods and the crate root denies `clippy::disallowed_methods`, so
//! a `std` float method anywhere in the crate's `src/` tree, unit tests included, fails clippy.
//! Files under `tests/` are separate crates outside the lint, deliberately: that is where the `std`
//! methods serve as the oracle (`crates/oce-blocks/tests/libm_std_parity.rs`).
//!
//! What `core` provides on 1.97.1, probed per method with a `no_std` build for
//! `thumbv7em-none-eabihf` (`scripts/ci/test-math-lint.sh` repeats the probe):
//!
//! | Source | `f64` methods |
//! | --- | --- |
//! | `core` (call the method) | `abs`, `signum`, `copysign`, `min`, `max`, `clamp`, `recip`, `to_degrees`, `to_radians`, `total_cmp`, `midpoint`, the `is_*` classifiers, `to_bits`/`from_bits` |
//! | `std` only (`math` exposes the subset the blocks use, and four they are about to) | `floor`, `ceil`, `round`, `round_ties_even`, `trunc`, `fract`, `sqrt`, `cbrt`, `mul_add`, `powi`, `powf`, `div_euclid`, `rem_euclid`, `hypot`, `exp`, `exp2`, `exp_m1`, `ln`, `ln_1p`, `log`, `log2`, `log10`, the trigonometric and hyperbolic functions |
//!
//! The parity suite covers `floor`, `ceil`, `round`, `trunc` and `sqrt`, including functions
//! these blocks do not re-export. `crates/oce-blocks/tests/libm_std_parity.rs` compares their
//! `libm` and `std` results on a
//! boundary table and a 2^20 bit-pattern sweep. `sqrt` stays on `libm` in `std` builds too: it is
//! currently software there (the `libm` `arch` feature is off), about 2.3 ns slower per call on
//! Apple M5, which no tick measurement could separate from run-to-run noise (`docs/benchmarks.md`).
//! Feature unification by a future dependency could turn `arch` on and route `sqrt` to the
//! hardware instruction; that changes speed only, since `sqrt` is correctly rounded either way.
//!
//! `expm1` and `log1p` are here for the held-input kernels of the continuous classes, and `frexp`
//! and `scalbn` for the exact held-input PID step (issue #1209; decision D3 of
//! `docs/design/block-wise-hold.md`). No block calls them yet, so each carries an `unused_imports`
//! expectation outside the crate's tests; the first caller removes it, since an expectation that
//! is no longer met is a warning the gate's `-D warnings` refuses. `expm1` and `log1p` are not
//! exactly specified, so the parity suite holds them to a stated per-target bound of the `std`
//! methods (two units, more on Windows) rather than to the bit. Their bits are pinned instead by the strict-bit table
//! `crates/oce-conformance/tests/fixtures/strict_bits/functions.tsv`, which every native Linux
//! strict-bit cell reproduces exactly, and `math_tests.rs` holds them within one unit of the
//! table's decimal references on every target the suite runs on. `frexp` and `scalbn` are exact:
//! `math_exact_tests.rs` holds them to an integer definition of their bits.

/// IEEE 754 functions `core` lacks, from the pinned `libm`. Names match `libm` (C `math.h`):
/// `pow` is `f64::powf`, `log` is `f64::ln`.
pub(crate) use libm::{
    acos, asin, atan, atan2, ceil, cos, exp, floor, log, log10, pow, sin, sqrt, tan,
};

/// `e^x - 1` (C `expm1`, `f64::exp_m1`), from the pinned `libm`. Where `exp(x) - 1` cancels, this
/// keeps every digit: `-expm1(-a)` is the fraction of a first-order decay completed after `a` time
/// constants, exact to rounding for small `a` (at `a = 1e-8` the difference form loses half its
/// digits).
///
/// Defined for every `f64`. `expm1(+0) = +0` and `expm1(-0) = -0`; `|x| < 2^-54` returns `x`
/// itself, subnormals included. `expm1(+inf) = +inf`; above `709.782712893384` (bits
/// `0x40862e42fefa39ef`, where the result is still finite) it overflows to `+inf`. `expm1(-inf)`
/// is `-1`, as is every `x` at or below `-56 ln 2` (high word `0x4043687a`), returned without the
/// polynomial. A NaN gives a NaN carrying the input's payload: this module does not canonicalise
/// (the engine canonicalises a NaN where it stores or emits one). Within one unit in the last
/// place of `e^x - 1` on the pinned table; that, and the bits being the same on every native Linux
/// cell, are observations over that table, not promises of `libm`.
#[cfg_attr(
    not(test),
    expect(
        unused_imports,
        reason = "the held-input decay kernels call it (issue #1165)"
    )
)]
pub(crate) use libm::expm1;

/// `ln(1 + x)` (C `log1p`, `f64::ln_1p`), from the pinned `libm`. Where forming `1 + x` would
/// drop the digits of a small `x`, this keeps them.
///
/// Its domain is `x >= -1`. `log1p(+0) = +0` and `log1p(-0) = -0`; `|x| < 2^-53` returns `x`
/// itself, subnormals included. `log1p(-1) = -inf`; any `x < -1`, `-inf` included, gives a NaN.
/// `log1p(+inf) = +inf`, and `log1p(f64::MAX)` is finite (about `709.78`). A NaN gives a NaN
/// (not canonicalised here, as for [`expm1`]). Within one unit in the last place of `ln(1 + x)`
/// on the same pinned table, with the same reach as for [`expm1`].
#[cfg_attr(
    not(test),
    expect(
        unused_imports,
        reason = "the held-input kernels call it (issue #1165)"
    )
)]
pub(crate) use libm::log1p;

/// The significand and exponent of `x` (C `frexp`): `(f, p)` with `x = f * 2^p` exactly and
/// `0.5 <= |f| < 1` for every finite non-zero `x`, subnormals included, and `f` carrying `x`'s
/// sign. Exact: nothing is rounded. `frexp(+-0)` is `(+-0, 0)`; an infinity or a NaN comes back
/// unchanged with exponent `0`.
#[cfg_attr(
    not(test),
    expect(
        unused_imports,
        reason = "the held-input PID step calls it (issue #1214)"
    )
)]
pub(crate) use libm::frexp;

/// `x * 2^n` (C `scalbn`), without forming `2^n`: exact whenever the result is a normal number,
/// rounded once (to nearest, ties to even) when it is subnormal, an infinity of `x`'s sign when it
/// overflows and a zero of `x`'s sign when it underflows. `scalbn(+-0, n) = +-0`,
/// `scalbn(+-inf, n) = +-inf`, and a NaN gives a NaN.
#[cfg_attr(
    not(test),
    expect(
        unused_imports,
        reason = "the held-input PID step calls it (issue #1214)"
    )
)]
pub(crate) use libm::scalbn;

/// `f64::rem_euclid` without `std`: the expression the 1.97 standard library evaluates
/// (`core::f64::math::rem_euclid`), so the result is bit-identical to the method it replaces.
/// `%` and `abs` are `core` operations. Never panics; a zero or NaN `rhs` gives NaN, as the
/// method does.
pub(crate) fn rem_euclid(x: f64, rhs: f64) -> f64 {
    let r = x % rhs;
    if r < 0.0 { r + rhs.abs() } else { r }
}
