//! Layer A — the **lossless** JSON-LD DTO (doc 04 §6).
//! Editing tools assemble the wire tree with record literals and enum variants (#367);
//! passthrough JSON uses the public construction paths on [`JsonMembers`] and [`JsonText`].
//!
//! Layer A mirrors the CXF JSON-LD 1:1. Its contract (RT-1): `parse_document` then serialize
//! **reproduces the input losslessly**, modulo JSON key ordering / whitespace — editing tools and
//! round-trip export must not drop cosmetic or unknown keys. This is achieved with a
//! `#[serde(flatten)] other` map on both [`CxfDocument`] and [`Node`] (R-8), capturing every key
//! not explicitly modeled (`icon`/`diagram`/`graphics`/`documentation`/`qudt:*`/`cdlLineNum*`/
//! `redeclare`/… ). (`S231:unit`/`quantity`/`displayUnit` are **modeled** typed fields, not
//! passthrough — see [`Node::unit`] — so the §7.10 deep gate can read them; so are `S231:min`,
//! `S231:max` and `S231:nominal`.)
//!
//! The types here derive `Serialize` and are read by hand-written `Deserialize` impls
//! (`dto_read.rs`, issue #847) that build each value once, straight from the document: the
//! derived impls of an untagged enum or a flattened map held a buffered copy of every such value
//! beside the value built from it. The impls take the same variant for every input the derived
//! ones took, in the same arm order each type's doc describes, but for an object that writes a
//! key twice, which the derived impls read as its last value: the impls refuse it, or, under
//! [`crate::parse_document`], list it (issues #898 and #899, `repeated_members.rs`).
//!
//! A value no field models is held as its canonical JSON text, a [`JsonText`], and the keys of an
//! object that no field models as a [`JsonMembers`] (issue #875): the text `serde_json` writes for
//! the parsed value, so a document writes the bytes it wrote when these were
//! `serde_json::Value`s, at the cost of the text instead of a 632-byte map node an object.
//!
//! Layer A assigns **no meaning** — it is a dumb mirror. All interpretation (classification,
//! library join, overlay merge, connections, grounding) happens in the resolver (§7).
//!
//! ## RT-1 round-trip boundaries (intentional normalizations)
//!
//! Losslessness holds for the **CXF value domain** with two deliberate normalizations and one
//! refusal:
//! - **A document with a repeated member is refused**: an object, at any depth, that writes one
//!   key twice (after JSON unescaping, byte for byte) has no single value to reproduce, and
//!   [`crate::parse_document`] refuses it rather than keep one of the two (issues #898 and
//!   #899). A term bound in two maps of a `@context` list is no repeat and is kept as written.
//! - An **empty array** on a [`OneOrMany`] edge (`"S231:hasInput": []`) round-trips to **absent**
//!   — semantically identical (no members) for these structural edges.
//! - Bare JSON **numbers in passthrough (`other`) maps** are subject to `f64` precision (the crate
//!   does not enable `serde_json/arbitrary_precision`, which interacts badly with `flatten` +
//!   untagged enums). This is a non-issue for CXF: typed literals carry their numerics as `@value`
//!   **strings** (exact), and CDL `Integer`s are within `i64`. Only large/high-precision numbers in
//!   *cosmetic* annotations (e.g. an out-of-`i64` integer) would normalize; CXF carries none.

use serde::{Serialize, Serializer};

use crate::json_members::JsonMembers;
use crate::json_text::JsonText;

/// The top-level CXF document: a `@context` and a flat `@graph` of [`Node`]s, plus any other
/// top-level keys (rare) preserved for lossless round-trip.
/// Editors can construct this document directly from its fields.
#[derive(Serialize, Clone, Debug)]
pub struct CxfDocument {
    /// The JSON-LD `@context` (prefix → IRI map, an array of maps, or a string IRI).
    #[serde(rename = "@context")]
    pub context: Context,
    /// The flat node array — no deep nesting of block bodies (§8.1).
    #[serde(rename = "@graph")]
    pub graph: Vec<Node>,
    /// Any top-level keys other than `@context`/`@graph`, kept for lossless round-trip (R-8).
    #[serde(flatten)]
    pub other: JsonMembers,
}

/// The JSON-LD `@context`: a single prefix→IRI map, an array of such, or a bare string IRI
/// (modeled permissively, R-2/R-3).
/// Editors choose the variant matching the authored context.
#[derive(Serialize, Clone, Debug)]
#[serde(untagged)]
pub enum Context {
    /// A single prefix → IRI map.
    Map(JsonMembers),
    /// An array of context entries (maps and/or IRIs).
    List(Vec<JsonText>),
    /// A single string IRI.
    Iri(String),
}

/// One `@graph` node — a flat, relational record (R-1: never a nested block tree). Every
/// structural edge is a [`OneOrMany`] of [`IriRef`] cross-references; scalars/overlays are
/// optional; everything unmodeled flows through `other` (R-8).
/// Editors can construct and update nodes with field literals.
///
/// **Size.** A node is held whole whatever the document writes on it, so its size is the
/// reader's cost of every `@graph` element, even `{}` (issue #808). The seven value and term
/// members ([`Node::value`], [`Node::min`], [`Node::max`], [`Node::nominal`], [`Node::unit`],
/// [`Node::quantity`] and [`Node::display_unit`]), 32 bytes (a [`CxfValue`]) or 56 (a
/// [`TermAttr`]) each inline and absent from most nodes, are boxed, and a node that writes one of
/// them pays its 32 or 56 bytes on the heap. The keys no field models cost a node, and each
/// reference it holds, one pointer ([`JsonMembers`]; a map of 24 bytes before issue #875), so a
/// reference is 32 bytes and an edge 32; and the four strings most nodes do not write
/// ([`Node::access`], [`Node::size_dims`], [`Node::fmu_path`] and [`Node::cond_expr`]) are boxed
/// strings of 16 bytes. On a 64-bit target a node is 496 bytes (672 before issue #875, 1,120
/// before issue #808). None of it changes the wire shape or the round trip.
#[derive(Serialize, Clone, Debug)]
pub struct Node {
    /// The `@id` exactly as authored. The DTO keeps this raw spelling for lossless round-trip;
    /// the resolver expands it against `@context` to canonical absolute form on its own working
    /// clone at ingest (R-3), so compact and expanded spellings key the same node there.
    #[serde(rename = "@id", default)]
    pub id: String,
    /// `@type`: an `S231:*` class for library/composite nodes, OR a concrete class IRI for an
    /// instance (G-3). Absent for overlay nodes.
    #[serde(rename = "@type", default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<OneOrMany<String>>,

    // ---- structural edges (each OneOrMany<IriRef>) ----
    /// `S231:hasInput` — boundary/instance input ports.
    #[serde(
        rename = "S231:hasInput",
        default,
        skip_serializing_if = "OneOrMany::is_empty"
    )]
    pub has_input: OneOrMany<IriRef>,
    /// `S231:hasOutput` — boundary/instance output ports.
    #[serde(
        rename = "S231:hasOutput",
        default,
        skip_serializing_if = "OneOrMany::is_empty"
    )]
    pub has_output: OneOrMany<IriRef>,
    /// `S231:hasParameter` — declared parameters.
    #[serde(
        rename = "S231:hasParameter",
        default,
        skip_serializing_if = "OneOrMany::is_empty"
    )]
    pub has_parameter: OneOrMany<IriRef>,
    /// `S231:hasConstant` — declared constants.
    #[serde(
        rename = "S231:hasConstant",
        default,
        skip_serializing_if = "OneOrMany::is_empty"
    )]
    pub has_constant: OneOrMany<IriRef>,
    /// `S231:containsBlock` — child blocks (G-1: presence marks a composite).
    #[serde(
        rename = "S231:containsBlock",
        default,
        skip_serializing_if = "OneOrMany::is_empty"
    )]
    pub contains_block: OneOrMany<IriRef>,
    /// `S231:hasInstance` — an instance's own members.
    #[serde(
        rename = "S231:hasInstance",
        default,
        skip_serializing_if = "OneOrMany::is_empty"
    )]
    pub has_instance: OneOrMany<IriRef>,
    /// `S231:isConnectedTo` — source-anchored output→input connection target(s) (§3.4).
    #[serde(
        rename = "S231:isConnectedTo",
        default,
        skip_serializing_if = "OneOrMany::is_empty"
    )]
    pub is_connected_to: OneOrMany<IriRef>,
    /// `S231:isOfDataType` — the connector's declared data type IRI.
    #[serde(
        rename = "S231:isOfDataType",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub is_of_data_type: Option<IriRef>,

    // ---- scalars / overlays ----
    /// `S231:label` — the local (short) name.
    #[serde(
        rename = "S231:label",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub label: Option<OneOrMany<String>>,
    /// `S231:accessSpecifier` — `public`/`protected`.
    #[serde(
        rename = "S231:accessSpecifier",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub access: Option<Box<str>>,
    /// `S231:value` — parameter/constant binding (a [`CxfValue`] sum, R-5). Boxed, like the six
    /// members below it, so a node that writes none of them holds a pointer for each (issue #808).
    #[serde(
        rename = "S231:value",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub value: Option<Box<CxfValue>>,
    /// `S231:min` — lower-bound binding. On a connector the resolver grounds it onto
    /// `Connector.attrs`; on a parameter it is never used, but its shape is checked where the
    /// parameter is read (one number, typed literal or expression string; a list, a boolean, a
    /// blank string or a typed literal with a blank `@value` is refused as `malformed-document`,
    /// issue #559). An object that is no typed literal matches no arm and fails
    /// [`crate::parse_document`].
    #[serde(rename = "S231:min", default, skip_serializing_if = "Option::is_none")]
    pub min: Option<Box<CxfValue>>,
    /// `S231:max` — upper-bound binding; read like [`Node::min`].
    #[serde(rename = "S231:max", default, skip_serializing_if = "Option::is_none")]
    pub max: Option<Box<CxfValue>>,
    /// `S231:nominal` — the §7.4.1 tolerance-scaling nominal of a Real connector or variable.
    /// Carried onto `RealAttrs::nominal` by the resolver so the deep gate can refuse a non-finite
    /// one and export can round-trip it (issue #379); never unified (R13.4) and never read on the
    /// tick.
    #[serde(
        rename = "S231:nominal",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub nominal: Option<Box<CxfValue>>,
    /// `S231:unit` — the connector/variable **computation** unit (§7.4.1). Carried onto
    /// `Connector.attrs` by the resolver so the §7.10 deep gate (oce-validate) can unify it; never
    /// read on the tick (R1). A [`TermAttr`] so all three legal JSON-LD wire shapes deserialize —
    /// bare string `"K"`, typed literal `{"@value":"K","@type":…}`, or the IRI node
    /// `CXF-Core.jsonld` ranges it over, `{"@id":"unit:K"}` (sh:class qudt:Unit) — rather than a
    /// bare `String` that would hard-fail the whole document on the non-string forms. Previously
    /// fell through `other`, defeating unit unification on CXF. On a parameter node it, `quantity`
    /// and `displayUnit` are never used, but the resolver refuses the [`TermAttr::Other`] arm there
    /// as it does on a connector, and a blank term (issue #559).
    ///
    /// The resolver also reads this property under the spellings modelica-json and CXF-Core
    /// write, `qudt:hasUnit` and `S231:hasUnit`, matched after `@context` expansion (issue #631).
    /// This DTO does not: [`crate::parse_document`] leaves those keys in [`Node::other`], and the
    /// resolver moves them here on the document it reads.
    #[serde(rename = "S231:unit", default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<Box<TermAttr>>,
    /// `S231:quantity` — the physical quantity kind (§7.4.1), e.g. `"ThermodynamicTemperature"` or
    /// the IRI node `CXF-Core.jsonld` ranges it over, `{"@id":"…QuantityKind"}` (sh:class
    /// qudt:QuantityKind). A [`TermAttr`] for the same wire-shape-tolerance reason as
    /// [`Node::unit`].
    #[serde(
        rename = "S231:quantity",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub quantity: Option<Box<TermAttr>>,
    /// `S231:displayUnit` — the **presentation** unit (OBC §7.4.1 / §7.17); divergence is a
    /// should-warning only and it **never** affects computation. A [`TermAttr`] (see
    /// [`Node::unit`]). The resolver also reads it under `S231:hasDisplayUnit`, the spelling
    /// modelica-json and CXF-Core write (issue #631), on the document it reads.
    #[serde(
        rename = "S231:displayUnit",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub display_unit: Option<Box<TermAttr>>,
    /// `S231:isFinal` — whether an overlay value is final.
    #[serde(
        rename = "S231:isFinal",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub is_final: Option<bool>,
    /// `S231:isArray` — whether this declares an array (preserved encoding, §3.6).
    #[serde(
        rename = "S231:isArray",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub is_array: Option<bool>,
    /// `S231:numberDimensions` — array rank (preserved encoding).
    #[serde(
        rename = "S231:numberDimensions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub n_dims: Option<i64>,
    /// `S231:sizeOfDimensions` — array shape string, e.g. `"(nin)"` (preserved encoding).
    #[serde(
        rename = "S231:sizeOfDimensions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub size_dims: Option<Box<str>>,
    /// `S231:hasFmuPath` — the path of the Functional Mockup Unit that implements an
    /// `ExtensionBlock` (OBC §8.7; the property's domain is `ExtensionBlock` and its range a
    /// string). The resolver reads only its presence: a node carrying it is an extension block,
    /// and the import is refused with `extension-block-unsupported`. A value that is not a JSON
    /// string fails [`crate::parse_document`], like any other modeled string property; JSON
    /// `null` reads as absent.
    #[serde(
        rename = "S231:hasFmuPath",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub fmu_path: Option<Box<str>>,

    // ---- optional polymorphism triples (elaborated away upstream; read defensively, R-4) ----
    /// `S231:isConditionalComponent`.
    #[serde(
        rename = "S231:isConditionalComponent",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub is_conditional: Option<bool>,
    /// `S231:conditionalExpression`.
    #[serde(
        rename = "S231:conditionalExpression",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub cond_expr: Option<Box<str>>,
    /// `S231:isReplaceable`.
    #[serde(
        rename = "S231:isReplaceable",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub is_replaceable: Option<bool>,

    /// Everything else (icon/diagram/graphics/documentation/`qudt:*`/`cdlLineNum*`/redeclare/…) —
    /// opaque passthrough for lossless round-trip (R-8). A direct `@context` is retained here for
    /// round-trip fidelity, but the resolver refuses it before identity expansion because
    /// node-scoped context processing is outside the ingest subset. (`S231:unit`/`quantity`/
    /// `displayUnit` are modeled typed fields above, not passthrough.) The resolver reads unit
    /// keys out of this map as modeled properties, on the document it reads: `qudt:hasUnit` and
    /// `S231:hasUnit` as `unit`, and `S231:hasDisplayUnit` as `displayUnit` (issue #631).
    /// After role expansion it reads QUDT `hasQuantityKind` with optional `isDeltaQuantity`
    /// or literal `S231:hasQuantityKind` as `quantity` on connectors only.
    /// Each pass-through value is held as its
    /// canonical text (issue #875).
    #[serde(flatten)]
    pub other: JsonMembers,
}

/// A JSON-LD cross-reference: `{"@id": "..."}`. Any other keys on the reference object (JSON-LD
/// permits `@index`, `@type` and properties there, as an embedded node object) flow through
/// `other`, so [`crate::parse_document`] and [`crate::write_document`] round-trip them (R-8). The
/// resolver reads a reference as its `@id` alone and refuses one that carries any of them: a
/// direct `@context` before identity expansion, as a scoped context, matching the same rule on
/// [`Node::other`]; any other key at the `@id` index, as `non-subset-construct` (issue #588).
/// Editors can construct references with an authored ID and extra members.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct IriRef {
    /// The referenced node's IRI.
    #[serde(rename = "@id")]
    pub id: String,
    /// Any other keys on the reference object, preserved for lossless round-trip (R-8) and refused
    /// by [`crate::import_cxf`] (see [`IriRef`]).
    #[serde(flatten, skip_serializing_if = "JsonMembers::is_empty")]
    pub other: JsonMembers,
}

/// A JSON-LD property that may appear as a single value **or** an array (R: research §11). Custom
/// serde: deserialize [`OneOrMany::One`] from a scalar/object and [`OneOrMany::Many`] from an
/// array, held with no spare room; serialize `One` as a scalar/object (**not** a 1-element array,
/// to match producer byte style) and `Many` as an array. [`OneOrMany::None`] is the field default and is skipped on
/// serialization via `skip_serializing_if = "OneOrMany::is_empty"`.
/// Editors choose the variant that preserves the authored cardinality.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum OneOrMany<T> {
    /// Absent (the field default).
    #[default]
    None,
    /// Exactly one value (serialized as a bare scalar/object).
    One(T),
    /// Several values (serialized as an array).
    Many(Vec<T>),
}

impl<T> OneOrMany<T> {
    /// View the contents as a slice: `None` → empty, `One` → a 1-element slice, `Many` → the vec.
    #[must_use]
    pub fn as_slice(&self) -> &[T] {
        match self {
            OneOrMany::None => &[],
            OneOrMany::One(t) => std::slice::from_ref(t),
            OneOrMany::Many(v) => v.as_slice(),
        }
    }

    /// Whether there are no values (`None`, or an empty `Many`).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.as_slice().is_empty()
    }

    /// Number of values.
    #[must_use]
    pub fn len(&self) -> usize {
        self.as_slice().len()
    }

    /// Iterate over the values in document order.
    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.as_slice().iter()
    }

    /// Consume into a `Vec` (`None` → empty, `One` → 1-element, `Many` → the vec).
    #[must_use]
    pub fn into_vec(self) -> Vec<T> {
        match self {
            OneOrMany::None => Vec::new(),
            OneOrMany::One(t) => vec![t],
            OneOrMany::Many(v) => v,
        }
    }
}

impl<T: Serialize> Serialize for OneOrMany<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            // `None` fields are skipped via `skip_serializing_if`; serialize as null if ever reached.
            OneOrMany::None => serializer.serialize_none(),
            OneOrMany::One(t) => t.serialize(serializer),
            OneOrMany::Many(v) => v.serialize(serializer),
        }
    }
}

/// The `S231:value`/`min`/`max` sum type (§3.5, R-5). **Untagged**; the variant order is
/// load-bearing (the reader takes the first that fits): `false`→`Bool`, `0`→`Int`, `1.5`→`Float`,
/// a `{@value,@type}` object→`Typed`, and any remaining string→`Expr`. (A JSON integer matches
/// `Int` before `Float`.) Use [`crate::parse_document`] or [`crate::import_cxf`] for source
/// bytes: a generic deserializer can lose the integer spelling of `-0` and out-of-range numbers
/// before this visitor sees them. The resolver grounds each variant **literal-natural** (a bare `Int`
/// becomes `Value::Integer`). Each binding is then held in its parameter's type as it is grounded,
/// before the table or any later binding reads it: an Integer bound to a parameter the block
/// catalog types Real, or to a composite parameter declared `S231:Real`, is held as the Real of
/// the same value and refused above 2^53 in magnitude (issues #683, #735,
/// `resolve::real_parameters`), so a resolved model never carries an Integer on a Real parameter
/// and the scope never shows one.
///
/// A value is 32 bytes, so a written list costs 32 bytes an element: the typed literal, the one
/// arm larger than a string, is boxed (issue #864; it was 72 bytes, every arm the size of the
/// typed literal's two strings and map; the boxed literal is 56 bytes since issue #875). `Debug` prints the typed literal as it printed before,
/// `Typed { value: …, datatype: …, extra: … }`.
/// Editors construct the variant for the required wire representation.
#[derive(Serialize, Clone, PartialEq)]
#[serde(untagged)]
pub enum CxfValue {
    /// A bare boolean literal.
    Bool(bool),
    /// A bare integer literal.
    Int(i64),
    /// A bare real literal.
    Float(f64),
    /// A typed literal object `{"@value": "...", "@type": "...XMLSchema#double"}`. Any other keys
    /// on the object (JSON-LD `@language`/`@index`/…) flow through `extra` for losslessness (R-8).
    /// A direct `@context` is retained there but refused before value grounding.
    Typed(Box<TypedLiteral>),
    /// A JSON array of element value-literals — the **preserved** array-parameter encoding (§3.6.1).
    /// Each element is itself a [`CxfValue`] (typically a bare/typed literal); the resolver
    /// grounds them per-element into the canonical per-element-scalar params (`k_1`, `k_2`, …). A
    /// JSON array matches none of the scalar/object/string arms above, so this is the only arm an
    /// array value can take (variant order vs `Expr` is immaterial — a string never matches a `Vec`).
    /// Array *expression* values (`fill(...)`, `{…}` literals, ranges) arrive as
    /// [`CxfValue::Expr`] and are evaluated through the `oce-expr` array subset by the resolver
    /// (comprehensions stay rejected at parse).
    List(Vec<CxfValue>),
    /// An unevaluated CDL/Modelica expression string, or a fully-qualified enumeration value.
    Expr(String),
}

/// The typed literal of [`CxfValue::Typed`]: `{"@value": "...", "@type": "..."}` and any other
/// keys of the object.
/// Editors can supply all three fields directly.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TypedLiteral {
    /// The literal lexical form.
    #[serde(rename = "@value")]
    pub value: String,
    /// The XSD datatype IRI.
    #[serde(rename = "@type")]
    pub datatype: String,
    /// Any other keys on the typed-literal object, preserved for lossless round-trip (R-8). A
    /// direct `@context` is preserved here but refused by ingest.
    #[serde(flatten, skip_serializing_if = "JsonMembers::is_empty")]
    pub extra: JsonMembers,
}

impl CxfValue {
    /// A typed literal of `value` and `datatype` with no other keys.
    pub fn typed(value: impl Into<String>, datatype: impl Into<String>) -> Self {
        Self::Typed(Box::new(TypedLiteral {
            value: value.into(),
            datatype: datatype.into(),
            extra: JsonMembers::new(),
        }))
    }
}

impl std::fmt::Debug for CxfValue {
    /// The derived form, with the typed literal printed as the struct variant it was before it
    /// was boxed.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bool(b) => f.debug_tuple("Bool").field(b).finish(),
            Self::Int(i) => f.debug_tuple("Int").field(i).finish(),
            Self::Float(x) => f.debug_tuple("Float").field(x).finish(),
            Self::Typed(typed) => f
                .debug_struct("Typed")
                .field("value", &typed.value)
                .field("datatype", &typed.datatype)
                .field("extra", &typed.extra)
                .finish(),
            Self::List(elements) => f.debug_tuple("List").field(elements).finish(),
            Self::Expr(text) => f.debug_tuple("Expr").field(text).finish(),
        }
    }
}

/// A §7.4.1 **term** attribute (`S231:unit` / `S231:quantity` / `S231:displayUnit`) as it appears on
/// the wire. JSON-LD admits three encodings for these string-/IRI-ranged properties, and a robust
/// ingest must accept **all** of them rather than hard-fail the entire document on an
/// unexpected-but-legal shape: a bare string (`"K"`), a typed literal
/// (`{"@value":"K","@type":"…#string"}`), or an IRI-node reference (`{"@id":"unit:K"}` — the
/// SHACL range `CXF-Core.jsonld` gives unit/displayUnit is `sh:class qudt:Unit` and for quantity
/// `sh:class qudt:QuantityKind`, i.e. an IRI node). The lexical term is recovered with [`as_term`]
/// (which returns `None` for the `Other` arm).
///
/// **The shape decides how the resolver reads a unit** (issue #631; design note
/// `docs/design/unit-spellings.md`, decision 2). A string or typed literal `unit` or `displayUnit`
/// is the unit string, read verbatim. An IRI node is expanded against the document `@context` and
/// looked up in the closed unit table ([`crate::unit_of_iri`]): `{"@id":"unit:K"}` under a
/// `unit` prefix bound to QUDT's unit namespace reads `K`, and an IRI the table does not map is
/// refused as `non-subset-construct`. A `quantity` IRI node uses its expanded `@id` directly.
///
/// Variant order is load-bearing, for `#[serde(untagged)]` and for the reader: `Bare` (a string)
/// must precede the two object arms, which are themselves disjoint (`Typed` requires `@value`+`@type`; `Iri` requires
/// `@id`). Each object arm keeps a flattened `extra` map so unknown JSON-LD keys (`@language`,
/// `@index`, …) round-trip through [`crate::parse_document`] and [`crate::write_document`] (R-8).
/// The resolver reads the term alone and refuses an object arm whose `extra` is not empty, an
/// object carrying both `@id` and `@value` among them, and a blank term, on every node (GitHub
/// #602).
///
/// `Other` is a **last-resort catch-all** (it matches any JSON, so it must be the final arm): a
/// `unit`/`quantity`/`displayUnit` in some other shape (a bare number, an array, or a partial object
/// like `{"@value":"K"}` missing `@type`) is malformed against that range, but it must **not** sink
/// the whole document with a coarse `serde` error — it deserializes into `Other` (round-tripping
/// verbatim, R-8) and the resolver turns the missing term into a *targeted* `MalformedDocument`
/// carrying the connector IRI (the same NO-SILENT-FAILURE discipline as a malformed bound).
///
/// [`as_term`]: TermAttr::as_term
///
/// Editors can construct the term's wire variant directly.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(untagged)]
pub enum TermAttr {
    /// A bare string term, e.g. `"K"`.
    Bare(String),
    /// A typed literal `{"@value": "...", "@type": "..."}`.
    Typed {
        /// The literal lexical form (the term).
        #[serde(rename = "@value")]
        value: String,
        /// The XSD datatype IRI.
        #[serde(rename = "@type")]
        datatype: String,
        /// Any other keys on the typed-literal object, preserved for lossless round-trip (R-8). A
        /// direct `@context` is preserved here but refused by ingest.
        #[serde(flatten, skip_serializing_if = "JsonMembers::is_empty")]
        extra: JsonMembers,
    },
    /// An IRI-node reference `{"@id": "..."}` (the qudt:Unit / qudt:QuantityKind form
    /// `CXF-Core.jsonld` declares).
    Iri {
        /// The referenced IRI, as written. The resolver expands prefixes for all three terms.
        /// For `unit` and `displayUnit` it also reads the result through the closed unit table
        /// ([`crate::unit_of_iri`]), so the §7.10 gate compares the unit string it stands for
        /// (`K`), never the IRI (issue #631). Before that issue this field was excluded from
        /// expansion for every term and compared verbatim, so `{"@id":"unit:K"}` was the unit
        /// `unit:K` and did not unify with `"K"`.
        #[serde(rename = "@id")]
        id: String,
        /// Any other keys on the reference object, preserved for lossless round-trip (R-8). A
        /// direct `@context` is preserved here but refused by ingest.
        #[serde(flatten, skip_serializing_if = "JsonMembers::is_empty")]
        extra: JsonMembers,
    },
    /// Any other (malformed) JSON shape — a number/array/bool or a partial object. Kept
    /// as its canonical text for lossless round-trip (R-8); [`as_term`](TermAttr::as_term) returns `None` and the
    /// resolver surfaces a targeted `MalformedDocument`. A direct `@context` on an object in this
    /// arm is refused first as an unsupported scoped context. **Must be the last arm** (it matches
    /// any JSON).
    Other(JsonText),
}

impl TermAttr {
    /// The lexical term as written: the bare string, the typed literal's `@value`, or the IRI
    /// node's `@id`; `None` for the malformed `Other` arm. For a string or typed literal, and for
    /// a `quantity` after prefix expansion, this is the string the §7.10 deep gate unifies on,
    /// compared by exact equality. For a `unit` or `displayUnit` IRI node it is the raw IRI as authored
    /// (e.g. `"unit:K"`), which the resolver does **not** unify on: it reads the IRI through the
    /// closed unit table ([`crate::unit_of_iri`]) into the unit string (`"K"`) first (issue #631).
    /// This accessor expands nothing and maps nothing.
    #[must_use]
    pub fn as_term(&self) -> Option<&str> {
        match self {
            TermAttr::Bare(s) => Some(s),
            TermAttr::Typed { value, .. } => Some(value),
            TermAttr::Iri { id, .. } => Some(id),
            TermAttr::Other(_) => None,
        }
    }
}
