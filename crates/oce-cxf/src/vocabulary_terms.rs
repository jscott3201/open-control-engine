//! The terms of the S231 vocabulary the engine reads, and the refusal of a typing token that names
//! none of them (GitHub #620; owner rulings of 2026-11-12).
//!
//! A typing token, a `@type` value or an `isOfDataType` reference, in the S231 namespace must name a
//! term of the vocabulary: on any node, in either slot. The resolver reads a node's `@type` only
//! where it looks up a leaf's class or a connector's data type, so a misspelt S231 type on a
//! composite, a parameter, a connector that declares `isOfDataType`, or any other node loaded
//! without a word, and an `isOfDataType` naming a CDL enumeration was matched by its last dotted
//! segment alone. A term outside the vocabulary is now refused as `malformed-document`, subject the
//! node, the token and term quoted as excerpts ([`crate::excerpt`]).
//!
//! The vocabulary maps each term to its role (#638). Check typing slots here, then
//! check node roles against the expanded graph's listings before specialization.
//!
//! - **[`TERMS`]**, the 39 vocabulary terms, each with its provenance: the 23 classes the vendored
//!   `CXF-Core.jsonld` declares; the 8 terms it uses as a type or data type without declaring them
//!   (`BooleanInput`, `BooleanOutput`, `Datatype`, `EnumerationType`, `Real`, `Integer`, `Boolean`,
//!   `String`); the 2 the engine writes that CXF-Core has neither declared nor used
//!   (`StringInput`, `StringOutput`); and 6 spelling tolerances, the other `DataType`/`Datatype`
//!   ending of CXF-Core's data-type classes, which it spells both ways. Each also records whether
//!   the engine reads or writes it.
//! - **the registered CDL block classes**, each written `Buildings.Controls.OBC.CDL.…`: the block
//!   registry's classes but its three internal `urn:oce:lowering#PassThrough.*` identities, which
//!   are never an S231 term.
//! - **the CDL and G36 enumeration and constant-package rows**, each by its full path
//!   (`Buildings.Controls.OBC.CDL.Types.SimpleController`), never by its last segment.
//!
//! A term a newer CXF-Core adds is refused until [`TERMS`] holds it: a test pins the table against
//! the vendored `CXF-Core.jsonld`, so a pin advance that adds a class fails it and says to update
//! the table. Another ties CXF-Core's elementary blocks to the registry, both ways, and pins the
//! class count.
//!
//! An S231 `@type` naming a `Buildings.Controls.OBC.CDL.` block class the registry does not
//! implement is refused as `class-not-found`, `no registered block class for …`, as a leaf in any
//! other spelling is; every other term outside the vocabulary is `malformed-document`.
//!
//! Only the S231 namespace is judged: the expanded IRI under it, or a literal `S231:` prefix in a
//! document that binds no `S231`. Another namespace's class (a leaf's `http://example.org#…` class
//! path, a composite's own class) is the readers' to judge. The retired namespace, the `https:`
//! spellings, every other near miss of the S231 namespace and the `S231` prefix in another letter
//! case are refused before this check, as a namespace mismatch
//! ([`super::vocabulary_namespace`]; issue #636 for the last two).

use std::collections::HashMap;
use std::sync::OnceLock;

use oce_diag::{DiagCode, Diagnostic};

use crate::authored_diagnostics::AuthoredDiagnostics;
use oce_diag::quoted_identifier;

/// Where a term of [`TERMS`] stands in the vendored `CXF-Core.jsonld`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CxfCore {
    /// An `rdfs:Class` it declares.
    Declared,
    /// A type or data type it uses without declaring it.
    UsedUndeclared,
    /// Neither declared nor used there.
    Absent,
    /// The other ending of a data-type class CXF-Core declares or uses: CXF-Core spells the family
    /// both ways (`IntegerDataType` but `RealDatatype`, and an undeclared `IntegerDatatype` in a
    /// shape), so both endings are accepted (owner ruling of 2026-11-12).
    SpellingTolerance,
}

/// What a term can name. An enumeration also types its member declarations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Block,
    Binding,
    Input,
    Output,
    Connector,
    Primitive,
    Enumeration,
    Declaration,
}

use Role::*;

/// One vocabulary term: its name after `S231:`, its place in CXF-Core, and whether the engine
/// reads or writes it. The provenance is the table's record, which its pin tests read; the check
/// reads the name and role.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the provenance is read by the table's pin tests")
)]
pub(super) struct Term {
    /// The term, as written after `S231:`.
    pub(super) name: &'static str,
    role: Role,
    /// Where it stands in CXF-Core.
    pub(super) cxf_core: CxfCore,
    /// Whether the engine's resolver reads it or its exporters write it.
    pub(super) engine: bool,
}

const fn term(name: &'static str, role: Role, cxf_core: CxfCore, engine: bool) -> Term {
    Term {
        name,
        role,
        cxf_core,
        engine,
    }
}

use CxfCore::{Absent, Declared, SpellingTolerance, UsedUndeclared};

/// The vocabulary terms, in name order within each provenance.
pub(super) const TERMS: [Term; 39] = [
    // Declared by CXF-Core as an `rdfs:Class`.
    term("AnalogDataType", Declaration, Declared, false),
    term("AnalogInput", Input, Declared, true),
    term("AnalogOutput", Output, Declared, true),
    term("Block", Block, Declared, true),
    term("BooleanDataType", Declaration, Declared, false),
    term("CompositeBlock", Block, Declared, false),
    term("Connector", Connector, Declared, false),
    term("Constant", Binding, Declared, false),
    term("DataType", Declaration, Declared, false),
    term("ElementaryBlock", Block, Declared, false),
    term("EnumerationDatatype", Declaration, Declared, false),
    term("ExtensionBlock", Block, Declared, true),
    term("InputConnector", Input, Declared, false),
    term("IntegerDataType", Declaration, Declared, false),
    term("IntegerInput", Input, Declared, true),
    term("IntegerOutput", Output, Declared, true),
    term("OutputConnector", Output, Declared, false),
    term("Package", Declaration, Declared, false),
    term("Parameter", Binding, Declared, true),
    term("RealDatatype", Declaration, Declared, false),
    term("RealInput", Input, Declared, true),
    term("RealOutput", Output, Declared, true),
    term("StringDatatype", Declaration, Declared, false),
    // Used by CXF-Core as a type or data type, never declared there.
    term("Boolean", Primitive, UsedUndeclared, true),
    term("BooleanInput", Input, UsedUndeclared, true),
    term("BooleanOutput", Output, UsedUndeclared, true),
    term("Datatype", Declaration, UsedUndeclared, false),
    term("EnumerationType", Declaration, UsedUndeclared, false),
    term("Integer", Primitive, UsedUndeclared, true),
    term("Real", Primitive, UsedUndeclared, true),
    term("String", Primitive, UsedUndeclared, true),
    // Written by the engine, absent from CXF-Core.
    term("StringInput", Input, Absent, true),
    term("StringOutput", Output, Absent, true),
    // The other ending of a CXF-Core data-type class (`DataType` / `Datatype`).
    term("AnalogDatatype", Declaration, SpellingTolerance, false),
    term("BooleanDatatype", Declaration, SpellingTolerance, false),
    term("EnumerationDataType", Declaration, SpellingTolerance, false),
    term("IntegerDatatype", Declaration, SpellingTolerance, false),
    term("RealDataType", Declaration, SpellingTolerance, false),
    term("StringDataType", Declaration, SpellingTolerance, false),
];

/// The Modelica package every CDL and G36 class path starts with.
const OBC_PACKAGE: &str = "Buildings.Controls.OBC.";

/// Every term the vocabulary holds, built once: [`TERMS`], the registered CDL block classes and
/// the enumeration rows.
fn vocabulary() -> &'static HashMap<String, Role> {
    static VOCABULARY: OnceLock<HashMap<String, Role>> = OnceLock::new();
    VOCABULARY.get_or_init(|| {
        let terms = TERMS.iter().map(|term| (term.name.to_owned(), term.role));
        let classes = oce_blocks::catalog()
            .iter()
            .filter(|entry| entry.class_path.starts_with("CDL."))
            .map(|entry| (format!("{OBC_PACKAGE}{}", entry.class_path), Block));
        let enumerations = oce_model::enumeration_classes()
            .iter()
            .map(|row| (row.qualified_path.to_owned(), Enumeration));
        terms.chain(classes).chain(enumerations).collect()
    })
}

/// Look up an expanded node type, leaving foreign vocabularies to their readers.
pub(crate) fn node_role(token: &str) -> Option<Role> {
    vocabulary().get(super::s231_term(token)?).copied()
}

/// Refuse a typing token in the S231 namespace whose term or slot the vocabulary does not hold, after
/// expansion; returns whether it refused. `owner` is the displayed node ID.
pub(super) fn check_term(
    token: &str,
    slot: &str,
    owner: &str,
    diags: &mut AuthoredDiagnostics,
) -> bool {
    let Some(term) = super::s231_term(token) else {
        return false;
    };
    if let Some(role) = vocabulary().get(term) {
        let expected = match (slot, role) {
            ("@type", Primitive) => "a node type",
            ("@type", _) | (_, Primitive | Enumeration) => return false,
            _ => "a data type",
        };
        diags.raise(|| {
            let shown = quoted_identifier(token);
            let subject = if owner.is_empty() { &shown } else { owner };
            Diagnostic::error(
                DiagCode::MalformedDocument,
                format!("{slot} `{shown}` must name {expected}"),
            )
            .with_subject(subject.to_owned())
        });
        return true;
    }
    // One node may carry any number of typing tokens, each refused about the same `@id`, so the
    // refusal is built only while the list has room for it (GitHub issue #695).
    diags.raise(|| {
        let (shown, named) = (quoted_identifier(token), quoted_identifier(term));
        let subject = if owner.is_empty() { &shown } else { owner };
        // A CDL block class the registry does not implement is refused as a leaf reader refuses
        // it in any other spelling, so the S231 and the `ex:` spellings of one class read the
        // same.
        if slot == "@type"
            && let Some(class_path) = term.strip_prefix(OBC_PACKAGE)
            && class_path.starts_with("CDL.")
            && !class_path.starts_with("CDL.Types.")
        {
            return Diagnostic::error(
                DiagCode::ClassNotFound,
                format!(
                    "no registered block class for `{}`",
                    oce_diag::quoted_identifier(class_path)
                ),
            )
            .with_subject(subject.to_owned());
        }
        let location = super::typing_tokens::location(owner);
        Diagnostic::error(
            DiagCode::MalformedDocument,
            format!(
                "{slot} `{shown}` {location} names `{named}`, which is no term of the S231 \
                 vocabulary the engine reads (a CXF-Core class or data type, a term the engine \
                 writes, a registered CDL block class, or a CDL or G36 enumeration type by its full \
                 path)"
            ),
        )
        .with_subject(subject.to_owned())
    });
    true
}

#[cfg(test)]
#[path = "vocabulary_terms_tests.rs"]
mod tests;
