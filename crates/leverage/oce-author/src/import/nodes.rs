//! Node-level reading for the CXF importer: the property whitelists and the kind each foreign
//! property is refused with, relation and attribute access, connector and parameter typing
//! through the facade's named-type table, and the document's IRI scheme.

use oce_api::{EnumerationClass, EnumerationKind, enumeration_by_iri};
use serde_json::{Map, Value};

use crate::identifier::check_identifier_syntax;
use crate::model::SignalType;

use super::context::Context;
use super::error::{ImportError, ImportErrorKind as Kind, SourceForm};

/// The `S231` context IRI: the only one a document may bind `S231` to.
pub(super) const S231_IRI: &str = "http://data.ashrae.org/S231#";

/// The namespace IRI the emitter and the engine wrote through release 0.4.0. Kept only to refuse
/// a document that binds it, under any prefix.
pub(super) const RETIRED_S231_IRI: &str = "http://data.ashrae.org/S231P#";

/// The translation-software label (OBC §8.4). A block node may carry it; the importer reads
/// neither value, and the emitter writes its own on the root.
const TRANSLATION_SOFTWARE_KEYS: [&str; 2] = [
    "S231:translationSoftware",
    "S231:translationSoftwareVersion",
];

/// The package every block class and named type sits under, after the class IRI's `#`.
pub(super) const OBC_PACKAGE: &str = "Buildings.Controls.OBC.";

/// A CXF refusal at `subject`.
pub(super) fn refuse(subject: &str, kind: Kind) -> ImportError {
    ImportError::new(SourceForm::Cxf, oce_api::quoted_identifier(subject), kind)
}

/// Keys every node kind may carry besides its own.
const COMMON_KEYS: [&str; 3] = ["@id", "@type", "S231:label"];

/// The node kinds, each with its own key whitelist and its own refusal for a foreign key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodeKind {
    /// The root block.
    Root,
    /// A root (sequence) parameter.
    SequenceParameter,
    /// A boundary input or output.
    Boundary,
    /// A leaf block.
    Block,
    /// A block parameter.
    BlockParameter,
    /// A block input or output port.
    Port,
}

/// The QUDT schema spelling of `unit` (`qudt:hasUnit`, as modelica-json writes it). It names the
/// property only in a document that binds `qudt` to a QUDT schema namespace
/// ([`Context::reads_qudt`]); in any other it is a key the importer does not know.
pub(super) const QUDT_HAS_UNIT: &str = "qudt:hasUnit";

/// One property read under more than one compact key (issue #631; unit-spellings note, decisions
/// 1 and 6): the property as the engine names it, and every key that spells it, in the order a
/// second spelling is reported.
#[derive(Clone, Copy, Debug)]
pub(super) struct Spellings {
    /// The property, by the engine's own key (`S231:unit`).
    property: &'static str,
    /// Every key that spells it.
    keys: &'static [&'static str],
}

/// The spellings of `unit`: the engine's key, the term CXF-Core's connector shapes name, and the
/// QUDT schema property modelica-json writes.
pub(super) const UNIT: Spellings = Spellings {
    property: "S231:unit",
    keys: &["S231:unit", "S231:hasUnit", QUDT_HAS_UNIT],
};

/// The spellings of `displayUnit`: the engine's key and the one modelica-json and CXF-Core write.
pub(super) const DISPLAY_UNIT: Spellings = Spellings {
    property: "S231:displayUnit",
    keys: &["S231:displayUnit", "S231:hasDisplayUnit"],
};

impl Spellings {
    /// The one spelling of this property `node` writes, as `(key, value)`, or `None` when it
    /// writes none. Two spellings on one node are refused as [`Kind::TwoSpellings`], whether or
    /// not their values agree, as the engine refuses them: neither reader picks one.
    pub(super) fn written<'a>(
        self,
        id: &str,
        node: &'a Map<String, Value>,
        context: &Context<'_>,
    ) -> Result<Option<(&'static str, &'a Value)>, ImportError> {
        let mut present = self
            .keys
            .iter()
            .filter(|key| **key != QUDT_HAS_UNIT || context.reads_qudt())
            .filter_map(|key| node.get(*key).map(|value| (*key, value)));
        let first = present.next();
        match (first, present.next()) {
            (Some((first, _)), Some((second, _))) => Err(refuse(
                id,
                Kind::TwoSpellings {
                    property: self.property,
                    first: first.to_owned(),
                    second: second.to_owned(),
                },
            )),
            (first, _) => Ok(first),
        }
    }
}

/// What a descriptive parameter attribute is held to (GitHub issue #559; issue #631).
#[derive(Clone, Copy, Debug)]
pub(super) enum Described<'a> {
    /// `S231:min` or `S231:max`: a JSON number, a typed literal or a string (an expression).
    Bound,
    /// `S231:quantity`: a string, a typed literal or an IRI node, read verbatim by the engine.
    Term,
    /// A `unit` or `displayUnit`, under any spelling: a term whose IRI node the engine reads
    /// through its closed unit table, so one the table does not map is refused.
    Unit(&'a Context<'a>),
}

/// Refuse a descriptive parameter attribute of a malformed shape (GitHub issue #559; owner
/// rulings of 2026-11-11), before it is dropped. The value is never carried, but its shape is
/// held to what the engine's loader accepts there: a bound (`S231:min`, `S231:max`) is a JSON
/// number, a typed literal or a string (an expression); a term (`unit`, `quantity`,
/// `displayUnit`) is a string, a typed literal or an IRI node. A typed literal here is an
/// object of exactly `@value` and `@type`, both strings, and an IRI node one of exactly `@id`, a
/// string: the strict shapes the rest of this reader accepts. No such string (the value itself, a
/// typed literal's `@value`, an IRI node's `@id`) may be empty or whitespace-only, as
/// [`str::trim`] reads whitespace, and a term's may carry no CXF invisible character
/// ([`legal_term_text`], issue #629). A `unit` or `displayUnit` written as an IRI node must also
/// name a unit the engine's closed table maps ([`Context::unit_of`], issue #631): the engine
/// refuses any other there, and so does this reader. Anything else, `null` and a list included,
/// is `wrong-shape` naming the key.
pub(super) fn check_parameter_attribute(
    id: &str,
    key: &str,
    value: &Value,
    described: Described<'_>,
) -> Result<(), ImportError> {
    let bound = matches!(described, Described::Bound);
    let filled = |text: &str| {
        if bound {
            !text.trim().is_empty()
        } else {
            legal_term_text(text)
        }
    };
    let typed_literal = |map: &Map<String, Value>| {
        map.len() == 2
            && matches!(map.get("@value"), Some(Value::String(text)) if filled(text))
            && matches!(map.get("@type"), Some(Value::String(_)))
    };
    let iri_node = |map: &Map<String, Value>| {
        map.len() == 1
            && matches!(map.get("@id"), Some(Value::String(text)) if filled(text) && match described {
                Described::Unit(context) => context.unit_of(text).is_some(),
                Described::Bound | Described::Term => true,
            })
    };
    let legal = match value {
        Value::String(text) => filled(text),
        Value::Number(_) => bound,
        Value::Object(map) => typed_literal(map) || (!bound && iri_node(map)),
        Value::Null | Value::Bool(_) | Value::Array(_) => false,
    };
    if legal {
        Ok(())
    } else {
        Err(refuse(
            id,
            Kind::WrongShape {
                key: key.to_owned(),
            },
        ))
    }
}

/// The attributes a block port may not carry (decision 8), in the order they are checked: the
/// engine's keys, then the two S231 spellings modelica-json and CXF-Core write (issue #631).
/// [`QUDT_HAS_UNIT`] is one more, checked last, in a document that binds `qudt`
/// ([`port_attribute`]).
pub(super) const PORT_ATTRIBUTES: [&str; 7] = [
    "S231:unit",
    "S231:quantity",
    "S231:displayUnit",
    "S231:nominal",
    "S231:unbounded",
    "S231:hasUnit",
    "S231:hasDisplayUnit",
];

/// The first attribute the block port `port` carries that a port may not (decision 8), in
/// [`PORT_ATTRIBUTES`] order and then [`QUDT_HAS_UNIT`] where the document binds `qudt`.
pub(super) fn port_attribute(
    port: &Map<String, Value>,
    context: &Context<'_>,
) -> Option<&'static str> {
    PORT_ATTRIBUTES
        .iter()
        .copied()
        .chain(context.reads_qudt().then_some(QUDT_HAS_UNIT))
        .find(|attribute| port.contains_key(*attribute))
}

/// The array keys of a parameter node.
const ARRAY_KEYS: [&str; 3] = [
    "S231:isArray",
    "S231:numberDimensions",
    "S231:sizeOfDimensions",
];

impl NodeKind {
    fn allowed(self) -> &'static [&'static str] {
        match self {
            Self::Root => &[
                "S231:hasParameter",
                "S231:hasInput",
                "S231:hasOutput",
                "S231:containsBlock",
                TRANSLATION_SOFTWARE_KEYS[0],
                TRANSLATION_SOFTWARE_KEYS[1],
            ],
            Self::Block => &[
                "S231:isConditionalComponent",
                "S231:conditionalExpression",
                "S231:hasParameter",
                "S231:hasInput",
                "S231:hasOutput",
                TRANSLATION_SOFTWARE_KEYS[0],
                TRANSLATION_SOFTWARE_KEYS[1],
            ],
            Self::SequenceParameter => &[
                "S231:isOfDataType",
                "S231:value",
                "S231:unit",
                "S231:hasUnit",
                "S231:quantity",
                "S231:displayUnit",
                "S231:hasDisplayUnit",
                "S231:min",
                "S231:max",
            ],
            Self::BlockParameter => &[
                "S231:isOfDataType",
                "S231:value",
                "S231:unit",
                "S231:hasUnit",
                "S231:quantity",
                "S231:displayUnit",
                "S231:hasDisplayUnit",
                "S231:min",
                "S231:max",
                "S231:isArray",
                "S231:numberDimensions",
                "S231:sizeOfDimensions",
            ],
            Self::Boundary => &[
                "S231:isConditionalComponent",
                "S231:conditionalExpression",
                "S231:isOfDataType",
                "S231:isConnectedTo",
                "S231:unit",
                "S231:hasUnit",
                "S231:quantity",
                "S231:displayUnit",
                "S231:hasDisplayUnit",
                "S231:min",
                "S231:max",
            ],
            Self::Port => &[
                "S231:isOfDataType",
                "S231:isConnectedTo",
                "S231:min",
                "S231:max",
            ],
        }
    }

    /// Whether a node of this kind may carry a unit: a boundary, where it is read, and a
    /// parameter, where it is checked, dropped and reported.
    fn carries_unit(self) -> bool {
        matches!(
            self,
            Self::SequenceParameter | Self::BlockParameter | Self::Boundary
        )
    }

    /// The kind a key outside the whitelist is refused with: the out-of-subset construct it
    /// spells, or [`Kind::UnknownKey`]. `qudt_has_unit` says whether [`QUDT_HAS_UNIT`] names the
    /// QUDT property in this document; where it does not, the key is unknown on every node.
    fn foreign(self, key: &str, qudt_has_unit: bool) -> Kind {
        match (self, key) {
            (_, "S231:isConditionalComponent" | "S231:conditionalExpression") => {
                Kind::ConditionalComponent
            }
            (_, "S231:hasInstance") => Kind::InstanceMember,
            (_, "S231:hasConstant") => Kind::ConstantMember,
            (Self::SequenceParameter, k) if ARRAY_KEYS.contains(&k) => Kind::ArraySequenceParameter,
            (Self::Boundary | Self::Port, k) if ARRAY_KEYS.contains(&k) => Kind::ArrayConnector,
            (Self::Boundary, "S231:nominal" | "S231:unbounded") => Kind::ConnectorAttribute {
                attribute: key.to_owned(),
            },
            (Self::Port, k)
                if PORT_ATTRIBUTES.contains(&k) || (k == QUDT_HAS_UNIT && qudt_has_unit) =>
            {
                Kind::PortAttribute {
                    attribute: key.to_owned(),
                }
            }
            _ => Kind::UnknownKey {
                key: quoted_property(key),
            },
        }
    }
}

/// Show a non-ASCII local name as code points, even if the first is beyond the excerpt.
fn quoted_property(key: &str) -> String {
    use std::fmt::Write;
    let excerpt = oce_api::quoted_identifier(key);
    let text = key.trim();
    let inner = text
        .strip_prefix('@')
        .or_else(|| text.strip_prefix("_:"))
        .or_else(|| text.strip_prefix('<')?.strip_suffix('>'))
        .unwrap_or(text);
    let Some(local) = [S231_IRI]
        .into_iter()
        .chain(oce_api::QUDT_SCHEMA_NAMESPACES)
        .find_map(|ns| inner.strip_prefix(ns))
        .or_else(|| {
            let (prefix, local) = inner.split_once(':')?;
            (prefix.eq_ignore_ascii_case("S231") || prefix.eq_ignore_ascii_case("qudt"))
                .then_some(local)
        })
    else {
        return excerpt;
    };
    let Some(found) = local.chars().find(|c| !c.is_ascii()) else {
        return excerpt;
    };
    let mut shown = String::new();
    for c in excerpt.chars() {
        if c.is_ascii() || c == '…' {
            shown.push(c);
        } else {
            let _ = write!(shown, "\\u{{{:04X}}}", u32::from(c));
        }
    }
    let escape = format!("\\u{{{:04X}}}", u32::from(found));
    if !shown.contains(&escape) {
        shown.push_str(&escape);
    }
    shown
}

/// Refuse any key outside `kind`'s whitelist and the common keys, with the kind it spells.
/// [`QUDT_HAS_UNIT`] is inside the whitelist of a node that carries a unit where `context` binds
/// `qudt` to a QUDT schema namespace, and outside every whitelist where it does not.
pub(super) fn check_keys(
    id: &str,
    node: &Map<String, Value>,
    kind: NodeKind,
    context: &Context<'_>,
) -> Result<(), ImportError> {
    let invisible = |value: &Value| {
        value
            .as_str()
            .is_some_and(|s| s.contains(oce_api::is_cxf_invisible))
    };
    if node.get("@type").is_some_and(|value| match value {
        Value::Array(types) => types.iter().any(invisible),
        other => invisible(other),
    }) {
        return Err(refuse(
            id,
            Kind::WrongShape {
                key: "@type".to_owned(),
            },
        ));
    }
    let allowed = kind.allowed();
    let qudt_has_unit = context.reads_qudt();
    let known = |key: &str| {
        COMMON_KEYS.contains(&key)
            || allowed.contains(&key)
            || (key == QUDT_HAS_UNIT && qudt_has_unit && kind.carries_unit())
    };
    match node.keys().find(|key| !known(key)) {
        Some(key) => Err(refuse(id, kind.foreign(key, qudt_has_unit))),
        None => Ok(()),
    }
}

/// The `@id` references of a relation: one `{"@id"}` object or an array of them.
pub(super) fn references<'a>(
    id: &str,
    node: &'a Map<String, Value>,
    key: &str,
) -> Result<Vec<&'a str>, ImportError> {
    let wrong = || {
        refuse(
            id,
            Kind::WrongShape {
                key: key.to_owned(),
            },
        )
    };
    let one = |value: &'a Value| -> Result<&'a str, ImportError> {
        match value {
            Value::Object(map) if map.len() == 1 => match map.get("@id") {
                Some(Value::String(iri))
                    if key != "S231:isOfDataType" || !iri.contains(oce_api::is_cxf_invisible) =>
                {
                    Ok(iri.as_str())
                }
                _ => Err(wrong()),
            },
            _ => Err(wrong()),
        }
    };
    match node.get(key) {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) => items.iter().map(one).collect(),
        Some(value) => Ok(vec![one(value)?]),
    }
}

/// A string-valued attribute, or `None` when absent.
pub(super) fn text_attribute<'a>(
    id: &str,
    node: &'a Map<String, Value>,
    key: &str,
) -> Result<Option<&'a str>, ImportError> {
    match node.get(key) {
        None => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.as_str())),
        Some(_) => Err(refuse(
            id,
            Kind::WrongShape {
                key: key.to_owned(),
            },
        )),
    }
}

/// Whether `text` may be a term's lexical form (`S231:unit`, `S231:quantity`, `S231:displayUnit`:
/// the string, a typed literal's `@value` or an IRI node's `@id`): nonempty, without
/// surrounding whitespace or any character refused by [`oce_api::is_cxf_invisible`].
fn legal_term_text(text: &str) -> bool {
    !text.is_empty() && text.trim() == text && !text.contains(oce_api::is_cxf_invisible)
}

/// A boundary's `unit` or `displayUnit` under whichever of `spellings` the node writes, or `None`
/// when it writes none (issue #631; unit-spellings note, decisions 2 and 6). The value's shape
/// decides how it is read, as in the engine:
///
/// - **a string** that is a legal term ([`legal_term_text`]) is the unit string, verbatim;
/// - **an IRI node** (an object of exactly `@id`, a legal term) is expanded against `context`
///   and read through the engine's closed unit table ([`Context::unit_of`]):
///   `{"@id": "unit:K"}` under a `unit` prefix bound to QUDT's unit namespace is `K`.
///
/// Anything else is `wrong-shape` naming the key as written: an IRI node the table does not map
/// (which the engine refuses as `non-subset-construct`), a typed literal (which the engine
/// accepts, since a boundary's term here is a string or a unit IRI), a blank string, another
/// JSON shape. Two spellings on one node are [`Kind::TwoSpellings`].
pub(super) fn unit_attribute(
    id: &str,
    node: &Map<String, Value>,
    spellings: Spellings,
    context: &Context<'_>,
) -> Result<Option<String>, ImportError> {
    let Some((key, value)) = spellings.written(id, node, context)? else {
        return Ok(None);
    };
    let unit = match value {
        Value::String(text) if legal_term_text(text) => Some(text.clone()),
        Value::Object(map) if map.len() == 1 => match map.get("@id") {
            Some(Value::String(iri)) if legal_term_text(iri) => context.unit_of(iri),
            _ => None,
        },
        _ => None,
    };
    unit.map(Some).ok_or_else(|| {
        refuse(
            id,
            Kind::WrongShape {
                key: key.to_owned(),
            },
        )
    })
}

/// A boundary's `S231:quantity`, or `None` when absent: a
/// string that is a legal term ([`legal_term_text`]: not empty or whitespace-only, owner ruling of
/// 2026-11-12, GitHub #602; no CXF invisible character, issue #629). Anything else is
/// `wrong-shape` naming the key: a typed literal and an IRI node too, which the engine also
/// accepts, since a boundary's quantity here is a string. (A boundary's `unit` and `displayUnit`
/// are [`unit_attribute`]'s.)
pub(super) fn term_attribute<'a>(
    id: &str,
    node: &'a Map<String, Value>,
    key: &str,
) -> Result<Option<&'a str>, ImportError> {
    match text_attribute(id, node, key)? {
        Some(text) if !legal_term_text(text) => Err(refuse(
            id,
            Kind::WrongShape {
                key: key.to_owned(),
            },
        )),
        term => Ok(term),
    }
}

/// A value as written, for the report: a string's text, anything else compact JSON.
pub(super) fn spelled(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// What an `isOfDataType` names.
#[derive(Clone, Copy, Debug)]
pub(super) enum DataType {
    /// `S231:Real`, `S231:Integer` or `S231:Boolean`.
    Scalar(SignalType),
    /// `S231:String`.
    String,
    /// A row of the facade's named-type table: an enumeration or a constant package.
    Named(&'static EnumerationClass),
}

/// The one `isOfDataType` reference of a node, or `None` when absent.
pub(super) fn declared_type<'a>(
    id: &str,
    node: &'a Map<String, Value>,
) -> Result<Option<&'a str>, ImportError> {
    if !node.contains_key("S231:isOfDataType") {
        return Ok(None);
    }
    match references(id, node, "S231:isOfDataType")?.as_slice() {
        [one] => Ok(Some(one)),
        _ => Err(refuse(
            id,
            Kind::WrongShape {
                key: "S231:isOfDataType".to_owned(),
            },
        )),
    }
}

/// Resolve an `isOfDataType` IRI: an S231 scalar, or an IRI whose fragment (after its last `#` or
/// `/`, the compact `S231:` prefix included) is the canonical class path of a row the facade table
/// holds, through the engine's own lookup ([`enumeration_by_iri`]; issues #637, #762). So the
/// CXF-Core `EnumerationType` `S231:Buildings.Controls.OBC.CDL.Types.ZeroTime` and the emitter's
/// class base both type a parameter, as they do in the engine. Anything else (a bare type name,
/// another package, another case) is [`Kind::UnknownDatatype`].
pub(super) fn data_type(id: &str, iri: &str) -> Result<DataType, ImportError> {
    let resolved = match iri {
        "S231:Real" => Some(DataType::Scalar(SignalType::Real)),
        "S231:Integer" => Some(DataType::Scalar(SignalType::Integer)),
        "S231:Boolean" => Some(DataType::Scalar(SignalType::Boolean)),
        "S231:String" => Some(DataType::String),
        _ => enumeration_by_iri(iri.strip_prefix("S231:").unwrap_or(iri)).map(DataType::Named),
    };
    resolved.ok_or_else(|| refuse(id, Kind::UnknownDatatype))
}

/// The root `@id` includes the namespace, any local qualifier and the sequence name.
/// Every other authored node is `{root}.{local}`.
pub(super) struct Names<'a> {
    pub(super) root: &'a str,
}

impl<'a> Names<'a> {
    /// The local path under the root, checked as dot-separated identifiers.
    pub(super) fn local(&self, subject: &str, iri: &'a str) -> Result<Vec<&'a str>, ImportError> {
        let path = local_path(self.root, iri).ok_or_else(|| {
            refuse(
                subject,
                Kind::Unresolved {
                    reference: oce_api::quoted_identifier(iri),
                },
            )
        })?;
        let parts: Vec<&str> = path.split('.').collect();
        if parts.iter().any(|p| check_identifier_syntax(p).is_err()) {
            return Err(refuse(iri, Kind::InvalidName));
        }
        Ok(parts)
    }
}

/// The path of `iri` under `root` (`block.member`), when `iri` is `{root}.{path}`.
pub(super) fn local_path<'a>(root: &str, iri: &'a str) -> Option<&'a str> {
    iri.strip_prefix(root)
        .and_then(|rest| rest.strip_prefix('.'))
}

/// A parameter node's `@type`, when written, is `S231:Parameter`.
pub(super) fn check_parameter_type(
    iri: &str,
    node: &Map<String, Value>,
) -> Result<(), ImportError> {
    match node.get("@type") {
        None => Ok(()),
        Some(Value::String(t)) if t == "S231:Parameter" => Ok(()),
        Some(_) => Err(refuse(
            iri,
            Kind::WrongShape {
                key: "@type".to_owned(),
            },
        )),
    }
}

/// The sequence name: the trailing identifier of the root `@id`.
pub(super) fn sequence_name(root: &str) -> Result<&str, ImportError> {
    let (_, name) = root_parts(root)?;
    Ok(name)
}

pub(super) fn root_parts(root: &str) -> Result<(&str, &str), ImportError> {
    let (_, local) = root
        .rsplit_once(['#', '/', ':'])
        .ok_or_else(|| refuse(root, Kind::InvalidName))?;
    let (prefix, name) = match local.rsplit_once('.') {
        Some(("", _)) => return Err(refuse(root, Kind::InvalidName)),
        Some(parts) => parts,
        None => ("", local),
    };
    if !crate::identifier::valid_root_prefix(prefix) || check_identifier_syntax(name).is_err() {
        return Err(refuse(root, Kind::InvalidName));
    }
    Ok((prefix, name))
}

/// A connector's type, read from its `@type` and `isOfDataType`, which must agree.
pub(super) struct ConnectorType<'a> {
    /// The type the connector is read as.
    pub(super) signal: SignalType,
    /// The constant-package IRI an Integer connector was typed by, when it was (decision 21).
    pub(super) package: Option<&'a str>,
}

/// The type of a connector node from its `@type` (`S231:<Kind><side>`) and its `isOfDataType`.
/// An Integer connector typed by a constant package is read as an Integer and the package IRI
/// returned for the report (decision 21); a Real or Boolean one, or one typed by an enumeration,
/// is [`Kind::DatatypeMismatch`].
pub(super) fn connector_type<'a>(
    iri: &str,
    node: &'a Map<String, Value>,
    side: &str,
) -> Result<ConnectorType<'a>, ImportError> {
    let mismatch = || refuse(iri, Kind::DatatypeMismatch);
    let from_type = match node.get("@type") {
        Some(Value::String(t)) => {
            match t.strip_prefix("S231:").and_then(|k| k.strip_suffix(side)) {
                Some("Real") => SignalType::Real,
                Some("Integer") => SignalType::Integer,
                Some("Boolean") => SignalType::Boolean,
                _ => return Err(mismatch()),
            }
        }
        Some(_) => {
            return Err(refuse(
                iri,
                Kind::WrongShape {
                    key: "@type".to_owned(),
                },
            ));
        }
        None => {
            return Err(refuse(
                iri,
                Kind::MissingKey {
                    key: "@type".to_owned(),
                },
            ));
        }
    };
    let Some(declared) = declared_type(iri, node)? else {
        return Ok(ConnectorType {
            signal: from_type,
            package: None,
        });
    };
    match data_type(iri, declared)? {
        DataType::Scalar(signal) if signal == from_type => Ok(ConnectorType {
            signal,
            package: None,
        }),
        DataType::Named(row)
            if row.kind == EnumerationKind::ConstantPackage && from_type == SignalType::Integer =>
        {
            Ok(ConnectorType {
                signal: SignalType::Integer,
                package: Some(declared),
            })
        }
        _ => Err(mismatch()),
    }
}
