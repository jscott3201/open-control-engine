//! Validation orders findings by the complete model identity, even when two subjects display alike.
//! The text budget charges displayed messages and subjects. Per-record storage and the `sources`
//! map used for sorting are uncharged; the map holds handles to the original subject allocations.

use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::sync::Arc;

use oce_blocks::ParamRule;
use oce_diag::{Diagnostic, DiagnosticList};

#[derive(Debug, Default)]
pub(crate) struct Findings {
    list: DiagnosticList,
    // Each key is a displayed allocation kept alive by `list`; the value shares the model's IRI.
    sources: HashMap<*const u8, Arc<str>>,
    // The class rule being judged, for the errors it raises.
    judging: Option<ParamRule>,
    // Whether the rule being judged raised an error.
    refused: bool,
    at_fault: AtFault,
    // The parameters of the block whose value is not known ([`Findings::doubt`]).
    in_doubt: HashSet<Arc<str>>,
    // Whether the rule being judged reads one of them.
    judging_in_doubt: bool,
}

/// What the listed errors about one block's parameters were read from.
#[derive(Debug, Default)]
pub(crate) struct AtFault {
    /// The class rules that raised an error which any of their parameters can have caused, in the
    /// order judged.
    rules: Vec<ParamRule>,
    /// The parameters that the other errors name.
    parameters: HashSet<Arc<str>>,
}

impl AtFault {
    /// Whether a listed error was read from the parameter `name`.
    pub(crate) fn reads(&self, name: &str) -> bool {
        self.parameters.contains(name) || self.rules.iter().any(|rule| rule.names_parameter(name))
    }
}

impl Findings {
    pub(crate) fn has_ended(&self) -> bool {
        self.list.has_ended()
    }

    pub(crate) fn push(&mut self, diagnostic: Diagnostic) {
        self.raise(|| diagnostic);
    }

    /// Judge `rule` with `check`, and say whether it raised an error. An error that it raises was
    /// read from every parameter of that rule, unless it names its own ([`Self::push_about`]). It is
    /// dropped where one of these is in doubt ([`Self::doubt`]), and then the rule raised none.
    pub(crate) fn judge(&mut self, rule: ParamRule, check: impl FnOnce(&mut Self)) -> bool {
        self.judging = Some(rule);
        let mut in_doubt = self.in_doubt.iter();
        self.judging_in_doubt = in_doubt.any(|name| rule.names_parameter(name));
        self.refused = false;
        check(self);
        self.judging = None;
        self.judging_in_doubt = false;
        self.refused
    }

    /// The error raised last was read from the parameters `names` too.
    pub(crate) fn also_about(&mut self, names: impl IntoIterator<Item = Arc<str>>) {
        if !self.has_ended() {
            self.at_fault.parameters.extend(names);
        }
    }

    /// The block has no one value for the parameters `names`: it gives them twice, or works them out
    /// from one that it gives twice. From here on, an error that was read from one of them is dropped.
    /// It would judge one of two values, and nobody knows which one is meant. A warning stays.
    pub(crate) fn doubt(&mut self, names: impl IntoIterator<Item = Arc<str>>) {
        self.in_doubt.extend(names);
    }

    /// Whether the value of the parameter `name` is in doubt ([`Self::doubt`]).
    pub(crate) fn is_in_doubt(&self, name: &str) -> bool {
        self.in_doubt.contains(name)
    }

    /// [`Self::push`] an error of the rule being judged that was read from the names of parameters and
    /// from no value in doubt. It is true whichever value is meant, so it stays.
    pub(crate) fn push_sure(&mut self, diagnostic: Diagnostic) {
        let in_doubt = std::mem::take(&mut self.judging_in_doubt);
        self.push(diagnostic);
        self.judging_in_doubt = in_doubt;
    }

    /// [`Self::push`] an error that was read from the parameters `names` alone, unless the value of one
    /// of them is in doubt ([`Self::doubt`]).
    pub(crate) fn push_about(
        &mut self,
        names: impl IntoIterator<Item = Arc<str>>,
        diagnostic: Diagnostic,
    ) {
        let names: Vec<_> = names.into_iter().collect();
        if names.iter().any(|name| self.is_in_doubt(name)) {
            return;
        }
        let judging = self.judging.take();
        self.push_sure(diagnostic);
        self.judging = judging;
        self.also_about(names);
    }

    pub(crate) fn raise(&mut self, build: impl FnOnce() -> Diagnostic) {
        if !self.judging_in_doubt {
            return self.list_one(build);
        }
        let diagnostic = build();
        if !diagnostic.is_error() {
            self.list_one(|| diagnostic);
        }
    }

    fn list_one(&mut self, build: impl FnOnce() -> Diagnostic) {
        let mut raw = None;
        let mut is_error = false;
        self.list.raise(|| {
            let diagnostic = build();
            raw.clone_from(&diagnostic.subject);
            is_error = diagnostic.is_error();
            diagnostic
        });
        self.refused |= is_error;
        if is_error
            && let Some(rule) = self.judging
            && self.at_fault.rules.last() != Some(&rule)
        {
            self.at_fault.rules.push(rule);
        }
        if let Some(raw) = raw
            && let Some(shown) = self.list.last().and_then(|d| d.subject.as_ref())
            && !Arc::ptr_eq(shown, &raw)
        {
            self.sources.insert(shown.as_ptr(), raw);
        }
    }

    /// Start on the parameters of another block: no error listed so far is about them, and no value
    /// of them is in doubt.
    pub(crate) fn start_block(&mut self) {
        self.at_fault = AtFault::default();
        self.in_doubt.clear();
    }

    /// Whether an error listed since [`Self::start_block`] was read from the parameter `name`.
    pub(crate) fn has_error_about(&self, name: &str) -> bool {
        self.at_fault.reads(name)
    }

    /// What the errors listed since [`Self::start_block`] were read from.
    pub(crate) fn take_at_fault(&mut self) -> AtFault {
        std::mem::take(&mut self.at_fault)
    }

    pub(crate) fn into_parts(self) -> (DiagnosticList, HashMap<*const u8, Arc<str>>) {
        (self.list, self.sources)
    }
}

impl Deref for Findings {
    type Target = [Diagnostic];

    fn deref(&self) -> &[Diagnostic] {
        &self.list
    }
}
