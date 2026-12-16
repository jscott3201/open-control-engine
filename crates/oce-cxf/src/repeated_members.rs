//! A member written twice in one JSON object of a CXF document: refused, never read as one of
//! its values (issues #898 and #899).
//!
//! RFC 8259 §4 says the names in a JSON object should be unique and leaves an object that repeats
//! one to each reader: some refuse it, some keep the first value, most keep the last. `serde_json`
//! hands a reader every member as written, and the DTO's readers kept the last, so a document
//! that bound one `@context` term to two IRIs, or wrote a key twice in a value, loaded as whichever
//! came last. A safety-critical import must not pick one of two values its author wrote, so
//! [`crate::parse_document`] refuses a document that writes any member twice, at any depth: a
//! node's key, a key of any object nested in a value, a reference's or a typed literal's other
//! key, a term of the `@context` map or of one map of a `@context` list, and the document's own
//! keys. Keys are compared after JSON unescaping, byte for byte, with no Unicode normalization:
//! `"\u0061"` and `"a"` are one key, while `"\u00e9"` and `"e\u0301"` (an `é` precomposed and
//! decomposed) are two.
//!
//! A term bound in two maps of a `@context` list is not a repeat of one object, and the parse reads
//! it: JSON-LD 1.1 processes the maps in order, the later binding replacing the earlier one. The
//! `@context` reading of [`crate::import_cxf`] refuses a term bound to two different IRIs that way
//! (issue #902), and accepts one bound again to the same IRI.
//!
//! **Where a repeat is found.** At the two places the reader already sorts an object's members by
//! key: [`crate::json_text_read`] for a value held as text, and [`crate::JsonMembers`] for the keys
//! no field models. A key written twice is two equal neighbours once sorted, and an object whose
//! keys arrive in strictly ascending order has none and is not sorted. Finding one costs no
//! allocation and no second pass. A modeled key written twice is refused by the parse as before
//! (`duplicate field`), and so are a typed literal's `@value` and `@type` written twice (no
//! variant matched): those errors come first, unchanged.
//!
//! **How it is reported.** [`recording`], which `parse_document` runs its parse in, installs a
//! recorder for the calling thread. With one, a repeat is recorded and the parse goes on, so the
//! refusal names every repeat and the node it is on, whose `@id` may be written after it: one
//! `malformed-document` error for each key of each object that writes it twice. Without one, as
//! when a host reads one of the DTO's types itself, the reader refuses the first repeat with a
//! `serde` error. Nothing in the reader keeps one of two values.
//!
//! **The recorder.** A thread-local slot, as `oce_expr::with_eval_budget` keeps its budget: the
//! visitors `serde` drives take no context of the caller's, so a slot the caller fills is the one
//! way a visitor deep in a value can report to the parse that reads it. [`recording`] saves what
//! the slot held, installs a fresh recorder, and puts back what it saved when it returns, through a
//! drop guard, so the slot is restored when the parse unwinds from a panic as when it returns. A
//! parse inside a parse gets its own recorder and leaves the outer one as it found it, and each
//! thread has its own slot, so parses on two threads never share one. This crate builds with
//! `std` only: there is no `no_std` build to give a program-wide slot.
//!
//! **Bounded.** The diagnostics are held in an [`oce_diag::DiagnosticList`], the 8 MiB budget of
//! text every refusal list has, so a document of a million repeats is refused with what fits and a
//! count of the rest. A repeat inside a node waits for the node's end, where its `@id` is known;
//! what waits is its key, quoted, its count and the key of the node it is under, and once what
//! waits could not all be listed, a further repeat is only counted. Every key or term a message
//! quotes fits 512 bytes for a context term or unambiguous `scheme://` IRI, 64 otherwise,
//! before escaping ([`quoted_key`], [`oce_diag::quoted_identifier`]). This includes a node's own key (issue #901): it
//! kept the resolver's message word for word, so a node writing a 1 MiB key twice was refused with
//! a message over 1 MiB, and a key holding U+202E reached the message unescaped.
//!
//! **Fail closed.** A parse whose recorder is gone when it ends, so that what it recorded cannot be
//! read, is refused with one `malformed-document` error saying so ([`recorder_lost`]), never read
//! as a parse that found no repeat (issue #901). Nothing in this crate takes the recorder out of
//! the slot, and a thread whose slot is torn down cannot install one either, so it does not happen.

use std::cell::RefCell;
use std::sync::Arc;

use crate::authored_diagnostics::AuthoredDiagnostics;
use crate::excerpt::quoted_key;
use oce_diag::{DiagCode, Diagnostic, MAX_DIAGNOSTIC_TEXT_BYTES};
use serde::de;

/// Where an object that writes a key twice sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// A `@graph` node's own keys.
    NodeKeys,
    /// The terms of the `@context` map, or of one map of a `@context` list.
    ContextTerms,
    /// The document's own keys.
    DocumentKeys,
    /// Any other object: one in a value.
    Nested,
}

/// The member of a node, the `@context` or the document whose value holds the object a repeat
/// was found in.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Holder<'a> {
    /// The value of this key, or of this `@context` term.
    Key(&'a str),
    /// The entry at this position of a `@context` list.
    Entry(usize),
}

/// The object whose members and values a reader has finished reading.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Container<'a> {
    /// A `@graph` node, whose `@id` is this (empty when it wrote none).
    Node(&'a str),
    /// The `@context`.
    Context,
    /// The document's top-level object.
    Document,
}

/// What every message about a repeat in an object other than a node's own keys ends with.
const ONCE: &str = "; an object may write a key once, and a repeat would silently keep only one \
                    of the values";

/// The fewest bytes of message and subject a recorded repeat's diagnostic holds besides the key
/// and holder it quotes: a lower bound of every form [`describe`] writes, held to them by a test.
pub(crate) const SHORTEST_TEXT: usize = 100;

std::thread_local! {
    /// The recorder of the parse running on this thread, if any.
    static RECORDER: RefCell<Option<Recorder>> = const { RefCell::new(None) };
}

/// Run `read` with a recorder installed on this thread and return what it returned and the
/// repeats it recorded: none, or a `malformed-document` error for each key of each object written
/// twice, in the order found, within the budget of every refusal list. When the recorder is no
/// longer in the slot as `read` ends, the list is the one error of [`recorder_lost`], whatever
/// `read` returned: the parse fails closed.
///
/// The slot is restored to what it held before when `read` returns or unwinds. Never panics on
/// its own account.
pub(crate) fn recording<R>(read: impl FnOnce() -> R) -> (R, AuthoredDiagnostics) {
    let installed = Installed {
        outer: Some(swap(Some(Recorder {
            list: AuthoredDiagnostics::new(),
            ..Recorder::default()
        }))),
    };
    let result = read();
    let Some(mut recorder) = installed.restore() else {
        // What the read recorded cannot be known: refused, never read as no repeat.
        let mut lost = AuthoredDiagnostics::new();
        lost.push(recorder_lost());
        return (result, lost);
    };
    // A repeat no container has reported yet is never left out: it is listed as the document's.
    recorder.ended(Container::Document);
    (result, recorder.list)
}

/// The refusal of a parse whose recorder was not in this thread's slot when it ended: what the
/// parse recorded is lost, so the document is refused rather than read as one with no member
/// written twice (issue #901).
fn recorder_lost() -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        "the check for a member written twice could not finish: the recorder of the parse was not \
         where the parse left it, so the document is refused rather than read as one that writes \
         no member twice",
    )
}

/// Put `recorder` in this thread's slot and return what it held. Nothing is swapped, and `None`
/// returned, while the slot is borrowed or the thread is being torn down, which a caller of this
/// module never is.
fn swap(recorder: Option<Recorder>) -> Option<Recorder> {
    RECORDER
        .try_with(|slot| {
            slot.try_borrow_mut()
                .map(|mut held| std::mem::replace(&mut *held, recorder))
                .ok()
        })
        .ok()
        .flatten()
        .flatten()
}

/// The recorder [`recording`] installed, until it is taken back; what the slot held before it is
/// put back when this is dropped, on unwind too.
struct Installed {
    /// What the slot held before, until it is put back.
    outer: Option<Option<Recorder>>,
}

impl Installed {
    /// Put back what the slot held before, and return the recorder it held instead.
    fn restore(mut self) -> Option<Recorder> {
        let outer = self.outer.take().flatten();
        swap(outer)
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        if let Some(outer) = self.outer.take() {
            swap(outer);
        }
    }
}

/// Run `act` on this thread's recorder, if one is installed.
fn with_recorder<T>(act: impl FnOnce(&mut Recorder) -> T) -> Option<T> {
    RECORDER
        .try_with(|slot| {
            slot.try_borrow_mut()
                .ok()
                .and_then(|mut held| held.as_mut().map(act))
        })
        .ok()
        .flatten()
}

/// Report that an object at `place` writes `key` `count` times (`count` is at least 2). With a
/// recorder installed it is recorded and the read goes on; without one the read is refused with
/// a `serde` error that names the key and the count.
///
/// # Errors
/// `E::custom` when no recorder is installed.
pub(crate) fn found<E: de::Error>(place: Place, key: &str, count: usize) -> Result<(), E> {
    match with_recorder(|recorder| recorder.found(place, key, count)) {
        Some(()) => Ok(()),
        None => Err(E::custom(format!(
            "an object writes the key `{}` {count} times{ONCE}",
            quoted_key(key)
        ))),
    }
}

/// Report that a node's member `holder` has been read: every repeat found in its value is about
/// an object under it, and waits for the node's end, where its `@id` is known. Does nothing
/// without a recorder.
pub(crate) fn held_by(holder: Holder<'_>) {
    with_recorder(|recorder| recorder.held_by(holder, false));
}

/// Report that `container` has been read: its repeats are listed, with their subject. Does
/// nothing without a recorder.
pub(crate) fn ended(container: Container<'_>) {
    with_recorder(|recorder| recorder.ended(container));
}

/// Report that the member `holder` of `container`, the `@context` or the document, has been read:
/// the repeats found in its value are listed at once, as their subject is known. Does nothing
/// without a recorder.
pub(crate) fn ended_under(container: Container<'_>, holder: Holder<'_>) {
    with_recorder(|recorder| {
        recorder.held_by(holder, matches!(container, Container::Context));
        recorder.ended(container);
    });
}

/// One repeat found, waiting for the subject and holder its diagnostic names.
struct Found {
    /// Match the decoded member before quoting or truncating its display spelling.
    engineering: bool,
    /// The displayed property key or context term.
    key: Box<str>,
    /// The complete term, when the term is also this finding's subject.
    term: Option<Arc<str>>,
    /// How many times the object writes it.
    count: usize,
    /// Where the object sits.
    place: Place,
    /// The holder, by its position in [`Recorder::holders`], once known.
    holder: Option<usize>,
}

/// A holder as a message names it.
enum HolderText {
    /// A property key rendered by [`quoted_key`].
    Key(Box<str>),
    /// A context term, whose complete identity orders every finding in its value.
    Term { display: Arc<str>, source: Arc<str> },
    /// The position of a `@context` list entry.
    Entry(usize),
}

/// The repeats one parse has found, and the list of what it has reported.
#[derive(Default)]
struct Recorder {
    /// The diagnostics reported, within the budget of every refusal list.
    list: AuthoredDiagnostics,
    /// The message and subject text `list` holds, as it counts it, while it has not ended.
    listed: usize,
    /// The repeats found in the container being read, in the order found.
    found: Vec<Found>,
    /// The holders the repeats of `found` name.
    holders: Vec<HolderText>,
    /// `found[unheld..]` wait for their holder.
    unheld: usize,
    /// A lower bound of the text the diagnostics of `found` will hold.
    floor: usize,
    /// Repeats found once `floor` passed what `list` has left: counted, not kept.
    uncounted: usize,
    /// The `@graph` nodes read so far.
    nodes: usize,
}

impl Recorder {
    /// The text `list` has room for.
    fn room(&self) -> usize {
        if self.list.has_ended() {
            0
        } else {
            MAX_DIAGNOSTIC_TEXT_BYTES.saturating_sub(self.listed)
        }
    }

    fn found(&mut self, place: Place, key: &str, count: usize) {
        if self.list.has_ended() {
            // Counted, and nothing built: the closure is not called once the list has ended.
            self.list.raise(unlisted);
            return;
        }
        if self.floor > self.room() {
            self.uncounted = self.uncounted.saturating_add(1);
            return;
        }
        let engineering = place == Place::NodeKeys && key == oce_semantics::engineering::PROPERTY;
        let term = (place == Place::ContextTerms).then(|| Arc::from(key));
        let key: Box<str> = if term.is_some() {
            oce_diag::quoted_identifier(key)
        } else {
            quoted_key(key)
        }
        .into();
        self.floor = self
            .floor
            .saturating_add(key.len().saturating_add(SHORTEST_TEXT));
        self.found.push(Found {
            engineering,
            key,
            term,
            count,
            place,
            holder: None,
        });
    }

    fn held_by(&mut self, holder: Holder<'_>, context: bool) {
        if self.unheld == self.found.len() {
            return;
        }
        let text = match holder {
            Holder::Key(key) if context => HolderText::Term {
                display: Arc::from(oce_diag::quoted_identifier(key)),
                source: Arc::from(key),
            },
            Holder::Key(key) => HolderText::Key(quoted_key(key).into()),
            Holder::Entry(position) => HolderText::Entry(position),
        };
        let length = match &text {
            HolderText::Key(key) => key.len(),
            HolderText::Term { display, .. } => display.len(),
            HolderText::Entry(_) => 0,
        };
        let index = self.holders.len();
        self.holders.push(text);
        for found in &mut self.found[self.unheld..] {
            if found.place == Place::Nested {
                found.holder = Some(index);
                self.floor = self.floor.saturating_add(length);
            }
        }
        self.unheld = self.found.len();
    }

    fn ended(&mut self, container: Container<'_>) {
        let node = match container {
            Container::Node(id) => {
                self.nodes = self.nodes.saturating_add(1);
                Some((id, self.nodes - 1))
            }
            Container::Context | Container::Document => None,
        };
        if self.found.is_empty() && self.uncounted == 0 {
            return;
        }
        let found = std::mem::take(&mut self.found);
        let holders = std::mem::take(&mut self.holders);
        let uncounted = std::mem::take(&mut self.uncounted);
        self.unheld = 0;
        self.floor = 0;
        // One allocation of a node's subject, shared by its diagnostics.
        let subject: Option<Arc<str>> = node.map(|(id, index)| {
            if id.is_empty() {
                Arc::from(format!("@graph[{index}]"))
            } else {
                Arc::from(oce_diag::quoted_identifier(id))
            }
        });
        let start = self.list.len();
        for repeat in &found {
            if self.list.has_ended() {
                self.list.raise(unlisted);
                continue;
            }
            let diagnostic = describe(container, subject.as_ref(), repeat, &holders);
            let text = diagnostic.message.len() + diagnostic.subject.as_deref().map_or(0, str::len);
            let source = repeat
                .term
                .as_ref()
                .or_else(|| match holders.get(repeat.holder?) {
                    Some(HolderText::Term { source, .. }) => Some(source),
                    _ => None,
                });
            self.list.push_with_source(diagnostic, source);
            if !self.list.has_ended() {
                self.listed = self.listed.saturating_add(text);
            }
        }
        if let Some((id, _)) = node.filter(|(id, _)| !id.is_empty()) {
            self.list.remember_source(start, id);
        }
        for _ in 0..uncounted {
            // The list has ended: the first repeat not kept passed the room the list had left.
            self.list.raise(unlisted);
        }
    }
}

/// The diagnostic of a repeat counted once the list has ended; never built while the list
/// lists, because a repeat is counted only then.
fn unlisted() -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!("an object writes a key more than once{ONCE}"),
    )
}

/// The `malformed-document` error of `repeat`, found in `container` (whose subject, for a node,
/// is `subject`).
fn describe(
    container: Container<'_>,
    subject: Option<&Arc<str>>,
    repeat: &Found,
    holders: &[HolderText],
) -> Diagnostic {
    let (key, count) = (&repeat.key, repeat.count);
    let holder = repeat.holder.and_then(|index| holders.get(index));
    let (message, about): (String, Option<Arc<str>>) = match (container, repeat.place, holder) {
        (Container::Node(_), Place::NodeKeys, _) => {
            let node = subject.map_or("", |subject| &**subject);
            (
                format!(
                    "node `{node}` writes the key `{key}` {count} times; a key may appear once \
                     per node, and a repeat would silently keep only one of the values"
                ),
                subject.cloned(),
            )
        }
        (Container::Node(_), _, Some(HolderText::Key(held))) => (
            format!(
                "an object in the value of the node's key `{held}` writes the key `{key}` \
                 {count} times{ONCE}"
            ),
            subject.cloned(),
        ),
        (Container::Context, Place::ContextTerms, _) => (
            format!(
                "a map of the `@context` binds the term `{key}` {count} times; a map may bind a \
                 term once, and a repeat would silently keep only one of the bindings"
            ),
            Some(Arc::from(&**key)),
        ),
        (Container::Context, _, Some(HolderText::Term { display: term, .. })) => (
            format!(
                "an object in the definition of the `@context` term `{term}` writes the key \
                 `{key}` {count} times{ONCE}"
            ),
            Some(Arc::clone(term)),
        ),
        (Container::Context, _, Some(HolderText::Entry(position))) => (
            format!(
                "an object in entry {position} of the `@context` list writes the key `{key}` \
                 {count} times{ONCE}"
            ),
            None,
        ),
        (Container::Document, Place::DocumentKeys, _) => (
            format!("the document writes the top-level key `{key}` {count} times{ONCE}"),
            None,
        ),
        (Container::Document, _, Some(HolderText::Key(held))) => (
            format!(
                "an object in the value of the document's key `{held}` writes the key `{key}` \
                 {count} times{ONCE}"
            ),
            None,
        ),
        // A repeat whose holder is not known: none the parse's readers leave, but one is listed
        // rather than dropped.
        _ => (
            format!("an object in the document writes the key `{key}` {count} times{ONCE}"),
            subject.cloned(),
        ),
    };
    let code = if repeat.engineering && matches!(container, Container::Node(_)) {
        DiagCode::IoDuplicate
    } else {
        DiagCode::MalformedDocument
    };
    let diagnostic = Diagnostic::error(code, message);
    match about {
        Some(about) => diagnostic.with_subject(about),
        None => diagnostic,
    }
}

#[cfg(test)]
#[path = "repeated_members_tests.rs"]
mod tests;
