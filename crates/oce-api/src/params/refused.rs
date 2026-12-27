//! Why a list of parameter changes was refused: every cause, each with its parameters
//! (issue #1370).

use std::fmt;

use oce_diag::{Diagnostic, MAX_DIAGNOSTIC_TEXT_BYTES, quoted_identifier};

use crate::error::{OcError, first_finding};

/// What one parameter named in a [`RefusedParams`] is charged against its limit beside the bytes
/// of its path, so a list of short paths has a limit too.
const PATH_CHARGE: usize = 128;

/// Why [`Engine::set_params`](crate::Engine::set_params) refused a list of two or more changes:
/// every cause that can be told, each with the parameters it is about. The payload of
/// [`OcError::ParamsRefused`].
///
/// None of the changes was made, whichever of them a cause names.
///
/// **What is not told.** A change that no cause names is not always in order. These show only once
/// the causes named here are corrected:
///
/// - the values of a block of which the list names a parameter twice, with another type, or one
///   that needs a reload whatever its value (such as `nin`). No value of such a block is judged;
/// - what the value given for an unknown path would have done, because the path belongs to no
///   block;
/// - what a load does not report at once. For example, it applies no class rule to a block while
///   one of its values is not finite, and in a time table it names only the first row whose time
///   is before that of the row above.
///
/// A needed reload is always told for a block whose values are judged, also beside values that a
/// load would refuse: the block is then compared with the held values in place of the refused
/// ones, so the reload is needed whatever those are corrected to.
///
/// **Order.** The paths that name no parameter come first, in the order of the list, and then the
/// causes block by block in the order of the model, as a load orders its findings. So the order of
/// a list never decides which cause is first, except among unknown paths.
///
/// **Size.** Once the paths and findings listed reach 8 MiB of text, the budget of a load's
/// diagnostics, nothing further is listed and [`Self::omitted`] counts the changes left out. The
/// first cause is always listed.
///
/// Only an engine makes one. A host that needs one in its own tests gives an engine a list that it
/// refuses.
#[derive(Debug)]
pub struct RefusedParams {
    listed: Vec<Listed>,
    paths: Vec<String>,
    findings: Vec<Diagnostic>,
    omitted: usize,
}

/// One listed cause. Its paths and findings are those from the end of the cause before it.
#[derive(Debug)]
struct Listed {
    cause: ParamRefusalCause,
    paths_end: usize,
    findings_end: usize,
}

/// One cause in a [`RefusedParams`], with the parameters it is about.
///
/// Its text says what is wrong in one line and names the first parameter; the text of a path and
/// of a finding is cut at 512 bytes each.
///
/// ```compile_fail,E0639
/// use oce_api::ParamRefusal;
/// fn rebuild(row: ParamRefusal<'_>) { let _ = ParamRefusal { ..row }; }
/// ```
///
/// ```
/// use oce_api::ParamRefusal;
/// fn inspect(row: ParamRefusal<'_>) { let ParamRefusal { .. } = row; }
/// ```
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct ParamRefusal<'a> {
    /// What is wrong.
    pub cause: ParamRefusalCause,
    /// The parameters of the list that the cause is about, by the paths the list gave, in the
    /// order of the list. Never empty. More than one only for [`ParamRefusalCause::Range`] and
    /// [`ParamRefusalCause::Structural`], where the values of one block are judged together.
    pub paths: &'a [String],
    /// For [`ParamRefusalCause::Range`], the errors that a load of the model with the final values
    /// reports about the block, with the same code, subject and text. Empty for every other cause.
    pub findings: &'a [Diagnostic],
}

/// What is wrong with a change that [`Engine::set_params`](crate::Engine::set_params) refuses.
///
/// ```compile_fail,E0004
/// use oce_api::ParamRefusalCause::{self, *};
/// fn inspect(value: ParamRefusalCause) {
///     match value {
///         UnknownPath | Type | Structural | Repeated | Range => (),
///     }
/// }
/// ```
///
/// ```
/// use oce_api::ParamRefusalCause::{self, *};
/// fn inspect(value: ParamRefusalCause) {
///     match value {
///         UnknownPath | Type | Structural | Repeated | Range => (),
///         _ => (),
///     }
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParamRefusalCause {
    // Adding a variant: add it to the `compile_fail` pin above and its compiling counterpart.
    /// The path names no parameter of the loaded model ([`OcError::UnknownPoint`] from
    /// [`Engine::set_param`](crate::Engine::set_param)).
    UnknownPath,
    /// The value has another type than the parameter ([`OcError::ParamType`]).
    Type,
    /// The change needs a reload, because it changes what the frozen schedule was built from
    /// ([`OcError::ParamStructural`]). Either every change of the parameter does, or this value
    /// does. The path is that parameter's; where no change does it without the others, the paths
    /// are the list's changes to the block, without those that a [`Self::Range`] cause names.
    Structural,
    /// The list gives the parameter more than once, with the same value or another.
    Repeated,
    /// A load would refuse the values that hold at the end ([`OcError::ParamRange`]). The paths
    /// are the list's changes to the block that the violated rules read, and all of its changes to
    /// the block where no rule reads one of them directly, as with a value that the block works
    /// out for itself.
    Range,
}

impl RefusedParams {
    /// The causes, in the order the type documents. At least one.
    pub fn refusals(&self) -> impl ExactSizeIterator<Item = ParamRefusal<'_>> {
        let mut start = (0, 0);
        self.listed.iter().map(move |listed| {
            let (paths, findings) = start;
            start = (listed.paths_end, listed.findings_end);
            ParamRefusal {
                cause: listed.cause,
                paths: &self.paths[paths..listed.paths_end],
                findings: &self.findings[findings..listed.findings_end],
            }
        })
    }

    /// How many changes that take part in a cause are not listed, because the text listed before
    /// them reached the limit. 0 for any refusal of ordinary size.
    #[must_use]
    pub fn omitted(&self) -> usize {
        self.omitted
    }

    /// The findings of every listed cause, in order.
    pub(crate) fn findings(&self) -> &[Diagnostic] {
        &self.findings
    }

    /// The error of [`Engine::set_param`](crate::Engine::set_param) for the first cause: the whole
    /// refusal of a list of one change, which has one cause about one parameter.
    pub(super) fn into_single(self) -> OcError {
        let Some(first) = self.refusals().next() else {
            return OcError::ParamsRefused { source: self };
        };
        let path = first.paths.first().cloned().unwrap_or_default();
        match first.cause {
            ParamRefusalCause::UnknownPath => OcError::UnknownPoint { path },
            ParamRefusalCause::Type => OcError::ParamType { path },
            ParamRefusalCause::Structural => OcError::ParamStructural { path },
            ParamRefusalCause::Range => OcError::ParamRange {
                path,
                findings: self.findings,
            },
            // A list of one change repeats nothing.
            ParamRefusalCause::Repeated => OcError::ParamsRefused { source: self },
        }
    }
}

/// The first cause, and how many follow it. Of a bounded length, whatever the list held.
impl fmt::Display for RefusedParams {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("no parameter was changed")?;
        if let Some(first) = self.refusals().next() {
            write!(f, ": {first}")?;
        }
        match self.listed.len() {
            0 | 1 => Ok(()),
            2 => f.write_str("; and 1 more cause"),
            causes => write!(f, "; and {} more causes", causes - 1),
        }
    }
}

impl fmt::Display for ParamRefusal<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let first = self.paths.first().map_or("", String::as_str);
        let parameters = match self.paths.len() {
            0 | 1 => format!("'{}'", quoted_identifier(first)),
            named => format!("'{}' and {} more", quoted_identifier(first), named - 1),
        };
        match self.cause {
            ParamRefusalCause::UnknownPath => write!(f, "{parameters} is not a parameter"),
            ParamRefusalCause::Type => {
                write!(
                    f,
                    "the value of {parameters} has another type than the parameter"
                )
            }
            ParamRefusalCause::Structural => write!(
                f,
                "the change of {parameters} changes the structure the schedule was built from; \
                 reload required (CDL §7.7.4)"
            ),
            ParamRefusalCause::Repeated => write!(f, "{parameters} is given more than once"),
            ParamRefusalCause::Range => write!(
                f,
                "a load would refuse the values of {parameters}{}",
                first_finding(self.findings)
            ),
        }
    }
}

/// The causes that refuse a list, collected in the order they are listed in.
#[derive(Default)]
pub(super) struct Refusals {
    listed: Vec<Listed>,
    paths: Vec<String>,
    findings: Vec<Diagnostic>,
    omitted: usize,
    /// The text listed so far, in bytes.
    spent: usize,
}

impl Refusals {
    /// Record that `cause` refuses the changes that `entries`, in ascending order, point to in
    /// `list`. Lists nothing further once the text listed has reached the limit, so what is held
    /// passes it by one path or by the findings of one block, which have the same limit.
    pub(super) fn push(
        &mut self,
        cause: ParamRefusalCause,
        list: &[(&str, oce_model::Value)],
        entries: &[usize],
        findings: Vec<Diagnostic>,
    ) {
        if self.is_full() {
            self.omitted += entries.len();
            return;
        }
        for finding in &findings {
            let subject = finding.subject.as_deref().map_or(0, str::len);
            self.spent += finding.message.len() + subject;
        }
        self.findings.extend(findings);
        for (named, &entry) in entries.iter().enumerate() {
            // The first path of a listed cause is listed whatever its findings took.
            if named > 0 && self.is_full() {
                self.omitted += entries.len() - named;
                break;
            }
            let path = list[entry].0;
            self.spent += path.len() + PATH_CHARGE;
            self.paths.push(path.to_owned());
        }
        self.listed.push(Listed {
            cause,
            paths_end: self.paths.len(),
            findings_end: self.findings.len(),
        });
    }

    fn is_full(&self) -> bool {
        self.spent >= MAX_DIAGNOSTIC_TEXT_BYTES
    }

    /// The refusal, or `None` when nothing refuses the list.
    pub(super) fn finish(self) -> Option<RefusedParams> {
        (!self.listed.is_empty()).then_some(RefusedParams {
            listed: self.listed,
            paths: self.paths,
            findings: self.findings,
            omitted: self.omitted,
        })
    }
}
