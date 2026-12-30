//! Models whose findings take more text than a diagnostic list holds, with no more blocks than that
//! needs (issue #1446).
//!
//! Every block of a model has the same class and parameters, and a name of the same length, so
//! every finding of one kind takes the same text. The number of blocks then follows from the
//! budget (`oce_diag::MAX_DIAGNOSTIC_TEXT_BYTES`) and the text of one finding, which a test reads
//! from a model of one block: a changed budget or a reworded message moves the number with it.
//! The names lie in a long namespace, which every finding repeats in its subject, so that fewer
//! blocks are enough. It is not longer, because a document has limits of its own that must hold the
//! same number of blocks: what expanding the prefixes of its `@context` adds, and the identities
//! under the names of its blocks (three a block here), 8 MiB each. So the document names a block
//! only twice, by a prefix, and its ports apart from it.

use oce_diag::{Diagnostic, MAX_DIAGNOSTIC_TEXT_BYTES};

/// What every block of a model is.
pub(crate) struct Blocks {
    class: &'static str,
    output: &'static str,
    parameters: [(&'static str, &'static str); 2],
    /// The parameter a test changes.
    changed: &'static str,
}

/// The length of the namespace of the block names (the module's documentation says why it is not
/// longer).
const NAMESPACE_BYTES: usize = 115;

/// A hold time with which a stage block has a long warning: accepted, though `y` can latch
/// for good.
pub(crate) const ZERO_HOLD: f64 = 0.0;

/// Stage blocks with a hold time to change, one second as loaded.
pub(crate) const STAGES: Blocks = Blocks {
    class: "CDL.Integers.Stage",
    output: "IntegerOutput",
    parameters: [("n", "2"), ("holdDuration", "1.0")],
    changed: "holdDuration",
};

/// Limiters with an upper limit to change, which is refused below `-1`.
#[allow(dead_code)] // The integration tests that share this file change no limiter.
pub(crate) const LIMITERS: Blocks = Blocks {
    class: "CDL.Reals.Limiter",
    output: "RealOutput",
    parameters: [("uMin", "-1.0"), ("uMax", "1.0")],
    changed: "uMax",
};

/// How many findings a model past the budget has more than its list holds. With one, a count that
/// stops at the first finding left out looks like a count of them all.
pub(crate) const LEFT_OUT: usize = 3;

/// The bytes of the budget that `finding` takes: its message and its subject.
pub(crate) fn text_of(finding: &Diagnostic) -> usize {
    finding.message.len() + finding.subject.as_deref().map_or(0, str::len)
}

/// The most findings like `finding` that one list holds: with one more, the list is past the
/// budget.
pub(crate) fn most_that_fit(finding: &Diagnostic) -> usize {
    MAX_DIAGNOSTIC_TEXT_BYTES / text_of(finding)
}

/// The namespace of the block names, which a document writes as the prefix `b`.
fn namespace() -> String {
    format!("urn:{}:", "n".repeat(NAMESPACE_BYTES - "urn::".len()))
}

/// The name of `block` in the namespace, of the same length for every block.
fn name(block: usize) -> String {
    assert!(block < 100_000, "a name has five digits");
    format!("{block:05}")
}

impl Blocks {
    /// The path of the parameter that a test changes in `block`.
    pub(crate) fn path(&self, block: usize) -> String {
        format!("{}{}.{}", namespace(), name(block), self.changed)
    }

    /// A document of `count` blocks, which loads without a finding. One boundary input drives them
    /// all, and they share the two nodes that hold their parameters as loaded: three nodes a
    /// block, of the 65,536 that a document may have.
    pub(crate) fn document(&self, count: usize) -> String {
        let Self { class, output, .. } = self;
        let list = |prefix: &str, suffix: &str| {
            let ids: Vec<String> = (0..count)
                .map(|block| format!(r#"{{"@id":"{prefix}{}{suffix}"}}"#, name(block)))
                .collect();
            ids.join(",")
        };
        let parameters = self
            .parameters
            .map(|(parameter, _)| format!(r#"{{"@id":"urn:p.{parameter}"}}"#))
            .join(",");
        let mut nodes = vec![
            format!(
                r#"{{"@id":"urn:S","@type":"S231:Block","S231:hasInput":{{"@id":"urn:S.u"}},"S231:containsBlock":[{}]}}"#,
                list("b:", "")
            ),
            format!(
                r#"{{"@id":"urn:S.u","@type":"S231:RealInput","S231:isConnectedTo":[{}]}}"#,
                list("urn:", ".u")
            ),
        ];
        nodes.extend(self.parameters.map(|(parameter, value)| {
            format!(r#"{{"@id":"urn:p.{parameter}","S231:value":{value}}}"#)
        }));
        nodes.extend((0..count).map(|block| {
            let id = name(block);
            format!(
                r#"{{"@id":"b:{id}","@type":"http://example.org#Buildings.Controls.OBC.{class}","S231:hasParameter":[{parameters}],"S231:hasInput":{{"@id":"urn:{id}.u"}},"S231:hasOutput":{{"@id":"urn:{id}.y"}}}},{{"@id":"urn:{id}.u","@type":"S231:RealInput"}},{{"@id":"urn:{id}.y","@type":"S231:{output}"}}"#
            )
        }));
        format!(
            r#"{{"@context":{{"S231":"http://data.ashrae.org/S231#","b":"{}"}},"@graph":[{}]}}"#,
            namespace(),
            nodes.join(",")
        )
    }
}
