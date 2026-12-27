//! The error that a test expects (issue #1379).
//!
//! A test outside the crate that defines an error can not build one, because the variants are
//! `#[non_exhaustive]`. `expected!` takes the variant and its fields as the construction would, and
//! what it returns compares with an `Option` of the error and with a `Result`; `comparable!` adds
//! the error itself. A field that the test does not name is not compared.
//!
//! Include it with `#[path]` as the module `expected_error` at the root of the test binary, where the
//! macros look for it.

#![allow(dead_code, unused_macros, unused_imports)]

use std::fmt;

/// Whether one part of an error is as expected.
type Check<E> = Box<dyn Fn(&E) -> bool>;

/// What a test expects of an error of the type `E`: made by `expected!`.
pub struct Expected<E> {
    text: String,
    checks: Vec<Check<E>>,
}

impl<E: 'static> Expected<E> {
    /// An error of the variant that `holds` accepts.
    pub fn variant(name: &str, holds: fn(&E) -> bool) -> Self {
        Self {
            text: name.replace(' ', ""),
            checks: vec![Box::new(holds)],
        }
    }

    /// The same, and `holds` accepts `value` for the field `name`.
    pub fn field<V: fmt::Debug + 'static>(
        mut self,
        name: &str,
        value: V,
        holds: fn(&E, &V) -> bool,
    ) -> Self {
        self.text.push_str(&format!(" {name}: {value:?}"));
        self.checks
            .push(Box::new(move |error| holds(error, &value)));
        self
    }

    /// Whether `error` is the variant, with every field that was named.
    pub fn holds(&self, error: &E) -> bool {
        self.checks.iter().all(|check| check(error))
    }
}

impl<E> fmt::Debug for Expected<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl<E: 'static> PartialEq<Expected<E>> for Option<E> {
    fn eq(&self, expected: &Expected<E>) -> bool {
        self.as_ref().is_some_and(|error| expected.holds(error))
    }
}

impl<T, E: 'static> PartialEq<Expected<E>> for Result<T, E> {
    fn eq(&self, expected: &Expected<E>) -> bool {
        self.as_ref().is_err_and(|error| expected.holds(error))
    }
}

/// `expected!(BlobError::InvalidOutput { output: 1, fault: OutputFault::DuplicatePath })`. The
/// name of a field stands alone for a variable of that name, `expected!(OcError::UnknownPoint { path })`,
/// and so does a variant without fields, `expected!(ReplayError::Header)`.
macro_rules! expected {
    (@value $field:ident) => { $field };
    (@value $field:ident $value:expr) => { $value };
    ($variant:path $({ $($field:ident $(: $value:expr)?),* $(,)? })?) => {
        $crate::expected_error::Expected::variant(stringify!($variant), |error| matches!(error, $variant { .. }))
            $($(.field(
                stringify!($field),
                $crate::expected_error::expected!(@value $field $($value)?),
                |error, value| matches!(error, $variant { $field: found, .. } if found == value),
            ))*)?
    };
}
pub(crate) use expected;

/// Compare the error `$error` itself with an expected one, which the orphan rule leaves to the
/// crate that includes this file.
macro_rules! comparable {
    ($($error:ty),+ $(,)?) => {
        $(impl PartialEq<$crate::expected_error::Expected<$error>> for $error {
            fn eq(&self, expected: &$crate::expected_error::Expected<$error>) -> bool {
                expected.holds(self)
            }
        })+
    };
}
pub(crate) use comparable;
