//! The typed input readers and the canonicalising Real emit that every block implementation shares
//! on the hot path.
//!
//! Inputs are gathered from typed connector values that `oce-validate` has already type-checked
//! (CDL forbids implicit coercion, §7.10/A.9), so a wrong variant here is a build/validation bug,
//! not a runtime condition. The readers never panic on the tick: they `debug_assert` the type and
//! fall back to the type's zero in release so a mis-wired model degrades rather than aborting.

use oce_model::{Value, determinism::canonicalize_real};

/// Read input `i` as a `Real`, defaulting to `0.0` on a (validation-prevented) type mismatch.
#[must_use]
pub(crate) fn read_real(inputs: &[Value], i: usize) -> f64 {
    match inputs.get(i) {
        Some(Value::Real(x)) => *x,
        other => {
            debug_assert!(false, "expected Real input at {i}, found {other:?}");
            0.0
        }
    }
}

/// Emit a `Real` output after canonicalizing target-dependent NaN encodings.
pub(crate) fn emit_real(port: usize, y: f64, emit: &mut dyn FnMut(usize, Value)) {
    emit(port, Value::Real(canonicalize_real(y)));
}

/// Read input `i` as a `Boolean`, defaulting to `false` on a (validation-prevented) type mismatch.
#[must_use]
pub(crate) fn read_bool(inputs: &[Value], i: usize) -> bool {
    match inputs.get(i) {
        Some(Value::Boolean(b)) => *b,
        other => {
            debug_assert!(false, "expected Boolean input at {i}, found {other:?}");
            false
        }
    }
}

/// Read input `i` as an `Integer`, defaulting to `0` on a (validation-prevented) type mismatch.
#[must_use]
pub(crate) fn read_int(inputs: &[Value], i: usize) -> i64 {
    match inputs.get(i) {
        Some(Value::Integer(n)) => *n,
        other => {
            debug_assert!(false, "expected Integer input at {i}, found {other:?}");
            0
        }
    }
}
