//! `oce catalog`: the block classes, their parameters and resolved ports, and the block
//! vocabulary that says what each one means (vocabulary note decision 12, GitHub issue #500).
//!
//! Without a class: every class in catalog order (`oce_api::class_metadata`), each with its ports
//! at the default parameter table, or with the ports it has at every table where a required value is
//! missing (`null` where they depend on that value, [`super::catalog_ports`]); exit `0`. The text
//! listing is one line per class. With a class: that class, its
//! parameters (type, default, settable) and its ports resolved at the default table or at the
//! `--param NAME=VALUE` values (`oce_api::class_ports`, [`super::catalog_params`]). The class
//! rules' refusal of the table is a finding (exit `1`), and so is an unknown class; a malformed
//! `--param` is an error (exit `2`). Where nothing but a required value is missing, the text listing
//! is printed all the same and says which values to give; the exit is still `1` (issue #534).
//!
//! Every class carries the vocabulary of `oce-vocab` joined in: each parameter's and port's
//! `description`, declared `unit` and `quantity`, each parameter's `range`, the class's typed
//! `notes` and its upstream `links`. The split of who owns what is the vocabulary's: meanings,
//! units, notes and links come from its two data files; **a range is rendered from the rules a
//! load enforces** (`oce_vocab::parameter_range`), never from the data. Those are the catalog's
//! rules and the limits beside them, whose lines say that the catalog tag does not cover them. A port's text is its
//! connector's (`u_3` of a `MultiSum` reads the vector connector `u`). A note is printed as its
//! `kind`, `subject` and `text`: its `evidence` is for reviewers and is never printed. An
//! engine-reserved lowering identity has no vocabulary: its strings are empty and its `links`
//! are `null`.
//!
//! An enumeration parameter's JSON `enumeration` is the type's authoring class path
//! (`oce_api::enumeration_class_path`), `null` for every other type.

use std::fmt::Write as _;

use oce_api::{
    CatalogDefault, CatalogPortKind, ClassMetadata, ClassParameter, ClassPortsError, DiagCode,
    Value as EngineValue, ValueType, catalog, class_metadata, class_ports, enumeration_by_id,
    enumeration_class_path,
};
use oce_vocab::{
    ClassVocab, NOT_IN_CATALOG_TAG, Side, class_vocab, parameter_base_name, parameter_range,
};
use serde_json::{Value, json};

use super::Outcome;
use super::catalog_elements::element_lines;
use super::catalog_params::{parse_params, text_type_name, type_name};
use super::catalog_ports::{PortRow, PortRows, fixed_ports, missing_values};
use crate::report::Report;
use crate::{Exit, codes};

/// What [`NOT_IN_CATALOG_TAG`] means, after the mark itself on the last line of a text listing that
/// shows it (issue #1432). The whole line fits 80 characters.
const MARK_MEANING: &str = "engine-enforced, not in the catalog's identity";

/// Run `catalog`.
pub(crate) fn run(class: Option<&str>, json: bool, params: &[String]) -> Outcome {
    let mut report = Report::new("catalog", None);
    match class {
        None => list(report, json),
        Some(class) => {
            report.set("class", Value::Null);
            report.set("params", params_echo(params));
            describe(report, class, json, params)
        }
    }
}

/// Every class.
fn list(mut report: Report, json: bool) -> Outcome {
    let metadata = class_metadata();
    let classes: Vec<Value> = metadata
        .iter()
        .map(|meta| {
            // The one refusal of an empty table is a required value that it leaves out.
            let resolved = class_ports(meta.class_path, &[]);
            let ports = match &resolved {
                Ok(ports) => Some(PortRows::resolved(ports)),
                Err(_) => fixed_ports(meta.class_path),
            };
            ClassView::new(meta).to_json(ports.as_ref())
        })
        .collect();
    report.set("classes", Value::Array(classes));
    report.verdict(format!("{} classes", metadata.len()));
    if json {
        return Outcome::with_exit(Exit::Yes, report);
    }
    let width = metadata
        .iter()
        .map(|m| m.class_path.len())
        .max()
        .unwrap_or(0);
    let mut text = String::new();
    for meta in metadata {
        let _ = writeln!(text, "{:<width$}  {}", meta.class_path, meta.description);
    }
    Outcome::document(report, text.into_bytes())
}

/// One class at a parameter table.
fn describe(mut report: Report, class: &str, json: bool, params: &[String]) -> Outcome {
    let Some(meta) = class_metadata().iter().find(|m| m.class_path == class) else {
        report.finding_raw(
            oce_author::CLASS_NOT_FOUND,
            class,
            &format!("`{class}` is not a registered class"),
            "engine",
        );
        report.verdict("no such class");
        return finish(report, json, None);
    };
    let table = match parse_params(meta, params) {
        Ok(table) => table,
        Err((code, detail)) => {
            report.error(code, detail, None);
            report.verdict("refused: malformed --param");
            return finish(report, json, None);
        }
    };
    let borrowed: Vec<(&str, EngineValue)> = table
        .iter()
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    let resolved = class_ports(meta.class_path, &borrowed);
    let mut missing = Vec::new();
    let ports = match &resolved {
        Ok(ports) => Some(PortRows::resolved(ports)),
        Err(ClassPortsError::InvalidParameters { diagnostics, .. }) => {
            for diagnostic in diagnostics {
                report.finding_raw(
                    diagnostic.code.as_str(),
                    meta.class_path,
                    &diagnostic.message,
                    "engine",
                );
            }
            // A value that is given and refused is the answer; only a table that is right so far
            // gets the listing.
            if diagnostics
                .iter()
                .all(|diagnostic| diagnostic.code == DiagCode::MissingRequiredParameter)
            {
                missing = missing_values(meta, &table);
            }
            fixed_ports(meta.class_path).filter(|_| !missing.is_empty())
        }
        Err(error) => {
            report.error(codes::PORTS_UNRESOLVABLE, error.to_string(), None);
            None
        }
    };
    let view = ClassView::new(meta);
    report.set("class", view.to_json(ports.as_ref()));
    report.verdict(if resolved.is_ok() {
        "ports resolved"
    } else if missing.is_empty() {
        "ports do not resolve at this parameter table"
    } else {
        "a required value is missing"
    });
    let text =
        (resolved.is_ok() || !missing.is_empty()).then(|| view.to_text(ports.as_ref(), &missing));
    finish(report, json, text)
}

/// A described class's outcome: the report, or the text when there is one and `--json` is off. The
/// status is the report's either way.
fn finish(report: Report, json: bool, text: Option<String>) -> Outcome {
    match text {
        Some(text) if !json => {
            let exit = if report.has_error_finding() {
                Exit::No
            } else {
                Exit::Yes
            };
            Outcome::verdict(exit, report, text.into_bytes())
        }
        _ => Outcome::judged(report),
    }
}

/// The `--param` values as given, for the report.
fn params_echo(params: &[String]) -> Value {
    Value::Array(params.iter().map(|p| Value::from(p.as_str())).collect())
}

fn kind_name(kind: CatalogPortKind) -> &'static str {
    match kind {
        CatalogPortKind::Real => "Real",
        CatalogPortKind::Integer => "Integer",
        CatalogPortKind::Boolean => "Boolean",
    }
}

/// A default as `{kind, value}`.
fn default_json(default: &CatalogDefault) -> Value {
    match default {
        CatalogDefault::Real(v) => kinded("real", real_value(*v)),
        CatalogDefault::Integer(v) => kinded("integer", json!(v)),
        CatalogDefault::Boolean(v) => kinded("boolean", json!(v)),
        CatalogDefault::String(v) => kinded("string", json!(v)),
        CatalogDefault::EnumMember(v) => kinded("member", json!(v)),
        CatalogDefault::Derived(v) => kinded("derived", json!(v)),
        CatalogDefault::Required => kinded("required", Value::Null),
    }
}

/// An engine value as `{kind, value}`, in [`default_json`]'s spelling of each kind (check note
/// `docs/design/check.md`, "A value"; issue #574): `real`, `integer`, `boolean`, `string`, or
/// `member` with the member's bare name, as `oce catalog` prints an enumeration default. It is
/// never JSON `null`: a non-finite or negative-zero Real is spelled as [`real_value`] spells it,
/// and an enumeration ordinal the facade's table does not name (never expected of a loaded
/// model) as its decimal digits.
pub(super) fn value_json(value: &EngineValue) -> Value {
    match value {
        EngineValue::Real(v) => kinded("real", real_value(*v)),
        EngineValue::Integer(v) => kinded("integer", json!(v)),
        EngineValue::Boolean(v) => kinded("boolean", json!(v)),
        EngineValue::String(v) => kinded("string", json!(&**v)),
        EngineValue::Enum { class, ordinal } => {
            let name = enumeration_by_id(*class)
                .and_then(|row| {
                    let index = usize::try_from(*ordinal).ok()?.checked_sub(1)?;
                    row.members.get(index).copied()
                })
                .map_or_else(|| ordinal.to_string(), str::to_owned);
            kinded("member", Value::from(name))
        }
    }
}

/// `{ "kind": kind, "value": value }`.
fn kinded(kind: &str, value: Value) -> Value {
    json!({ "kind": kind, "value": value })
}

/// A Real as a value's `value`: the JSON number, except a NaN, an infinity or negative zero,
/// which JSON cannot carry (or `serde_json` writes as `null`) and which is the string `"0x"` and
/// the 16 lowercase hex digits of its bits, as the vector receipt writes it (vectors note,
/// "Values").
fn real_value(v: f64) -> Value {
    if v.is_finite() && v.to_bits() != (-0.0_f64).to_bits() {
        json!(v)
    } else {
        Value::from(format!("0x{:016x}", v.to_bits()))
    }
}

/// A default as the text listing spells it.
fn default_text(default: &CatalogDefault) -> String {
    match default {
        CatalogDefault::Real(v) => format!("= {v:?}"),
        CatalogDefault::Integer(v) => format!("= {v}"),
        CatalogDefault::Boolean(v) => format!("= {v}"),
        CatalogDefault::String(v) => format!("= {v:?}"),
        CatalogDefault::EnumMember(v) => format!("= {v}"),
        CatalogDefault::Derived(v) => format!("(derived: {v})"),
        CatalogDefault::Required => "(required)".to_owned(),
    }
}

/// The authoring class path of an enumeration type; `None` for every other type.
pub(super) fn enumeration_of(value_type: ValueType) -> Option<&'static str> {
    match value_type {
        ValueType::Enum(id) => enumeration_class_path(id),
        _ => None,
    }
}

/// What the vocabulary says about one parameter or port. Every string is `""` where the
/// vocabulary says nothing (an undeclared unit, a reserved class).
#[derive(Debug, Default, PartialEq, Eq)]
struct Meaning<'a> {
    description: &'a str,
    unit: &'a str,
    quantity: &'a str,
}

impl Meaning<'_> {
    /// The indented lines of the text listing: the description, then the declared unit and
    /// quantity on one line. Nothing for an empty field.
    fn write_text(&self, text: &mut String) {
        if !self.description.is_empty() {
            let _ = writeln!(text, "      {}", self.description);
        }
        let declared: Vec<String> = [("unit", self.unit), ("quantity", self.quantity)]
            .iter()
            .filter(|(_, value)| !value.is_empty())
            .map(|(label, value)| format!("{label}: {value}"))
            .collect();
        if !declared.is_empty() {
            let _ = writeln!(text, "      {}", declared.join("; "));
        }
    }
}

/// One class as `oce catalog` serves it: the facade's metadata, the rules a load enforces and the
/// vocabulary, joined. The JSON and the text listing are both rendered from this one view.
struct ClassView<'a> {
    meta: &'a ClassMetadata,
    /// Whether the class is an engine-reserved lowering identity.
    reserved: bool,
    /// The class's vocabulary; `None` for a reserved class.
    vocab: Option<ClassVocab<'static>>,
}

impl<'a> ClassView<'a> {
    fn new(meta: &'a ClassMetadata) -> Self {
        let entry = catalog()
            .iter()
            .find(|entry| entry.class_path == meta.class_path);
        Self {
            meta,
            reserved: entry.is_some_and(|entry| entry.reserved),
            vocab: class_vocab(meta.class_path),
        }
    }

    /// The meaning of the parameter at `index` of the class's parameters. The vocabulary lists
    /// them in the catalog's order; a position that names another parameter says nothing.
    fn parameter_meaning(&self, index: usize, parameter: &ClassParameter) -> Meaning<'_> {
        self.vocab
            .as_ref()
            .and_then(|vocab| vocab.parameters.get(index))
            .filter(|found| found.catalog.name == parameter.name)
            .map_or_else(Meaning::default, |found| Meaning {
                description: found.description,
                unit: found.unit,
                quantity: found.quantity,
            })
    }

    /// The constraints that a load places on the parameter's value: the catalog's rules and the
    /// limits beside them.
    fn parameter_range(&self, parameter: &ClassParameter) -> Vec<String> {
        parameter_range(self.meta.class_path, parameter_base_name(parameter.name))
    }

    /// How the parameter's elements are shaped and what they hold, listed for the parameters the
    /// shape depends on as well.
    fn parameter_elements(&self, parameter: &ClassParameter) -> Vec<String> {
        element_lines(self.meta.class_path, parameter_base_name(parameter.name))
    }

    /// The meaning of a port: its connector's.
    fn port_meaning(&self, side: Side, name: &str) -> Meaning<'_> {
        self.vocab
            .as_ref()
            .and_then(|vocab| vocab.connector_of_port(side, name))
            .map_or_else(Meaning::default, |(connector, _)| Meaning {
                description: connector.description,
                unit: connector.unit,
                quantity: connector.quantity,
            })
    }

    fn ports_json(&self, side: Side, ports: &[PortRow<'_>]) -> Value {
        Value::Array(
            ports
                .iter()
                .map(|port| {
                    let meaning = self.port_meaning(side, port.name);
                    json!({
                        "description": meaning.description,
                        "kind": kind_name(port.kind),
                        "name": port.name,
                        "quantity": meaning.quantity,
                        "unit": meaning.unit,
                    })
                })
                .collect(),
        )
    }

    fn parameters_json(&self) -> Value {
        Value::Array(
            self.meta
                .parameters
                .iter()
                .enumerate()
                .map(|(index, parameter)| {
                    let meaning = self.parameter_meaning(index, parameter);
                    json!({
                        "default": default_json(&parameter.default),
                        "description": meaning.description,
                        "elements": self.parameter_elements(parameter),
                        "enumeration": enumeration_of(parameter.value_type),
                        "name": parameter.name,
                        "quantity": meaning.quantity,
                        "range": self.parameter_range(parameter),
                        "settable": parameter.settable,
                        "type": type_name(parameter.value_type),
                        "unit": meaning.unit,
                    })
                })
                .collect(),
        )
    }

    /// The notes as an agent reads them: `kind`, `subject` and `text`. `evidence` is left out.
    fn notes_json(&self) -> Value {
        let notes = self.vocab.as_ref().map_or(&[][..], |vocab| vocab.notes);
        Value::Array(
            notes
                .iter()
                .map(|note| {
                    json!({
                        "kind": note.kind.as_str(),
                        "subject": note.subject,
                        "text": note.text,
                    })
                })
                .collect(),
        )
    }

    fn links_json(&self) -> Value {
        let links = self.vocab.as_ref().and_then(|vocab| vocab.links.as_ref());
        links.map_or(Value::Null, |links| {
            json!({
                "latest_help": links.latest_help,
                "pinned_source": links.pinned_source,
            })
        })
    }

    /// The class as the report's JSON; `ports` is `None` where they are not known.
    fn to_json(&self, ports: Option<&PortRows<'_>>) -> Value {
        json!({
            "class_path": self.meta.class_path,
            "description": self.meta.description,
            "inputs": ports
                .map_or(Value::Null, |ports| self.ports_json(Side::Input, &ports.inputs)),
            "links": self.links_json(),
            "notes": self.notes_json(),
            "outputs": ports
                .map_or(Value::Null, |ports| self.ports_json(Side::Output, &ports.outputs)),
            "parameters": self.parameters_json(),
            "reserved": self.reserved,
        })
    }

    /// The text rendering of the class, in the text form's own spelling: `missing` are the
    /// required parameters without a value, and `ports` is `None` where they depend on one.
    fn to_text(&self, ports: Option<&PortRows<'_>>, missing: &[&ClassParameter]) -> String {
        let meta = self.meta;
        let mut text = format!("{}\n  {}\n", meta.class_path, meta.description);
        if !missing.is_empty() {
            text.push_str("\nmissing (required, no default):\n");
        }
        for parameter in missing {
            let _ = writeln!(
                text,
                "  --param {}=VALUE ({})",
                parameter.name,
                text_type_name(parameter.value_type)
            );
        }
        text.push_str("\nparameters:\n");
        if meta.parameters.is_empty() {
            text.push_str("  (none)\n");
        }
        for (index, parameter) in meta.parameters.iter().enumerate() {
            let _ = writeln!(
                text,
                "  {} : {} {}{}",
                parameter.name,
                text_type_name(parameter.value_type),
                default_text(&parameter.default),
                if parameter.settable {
                    ""
                } else {
                    " [not settable]"
                }
            );
            self.parameter_meaning(index, parameter)
                .write_text(&mut text);
            let range = self.parameter_range(parameter);
            if !range.is_empty() {
                let _ = writeln!(text, "      range: {}", range.join("; "));
            }
            let elements = self.parameter_elements(parameter);
            if !elements.is_empty() {
                let _ = writeln!(text, "      elements: {}", elements.join("; "));
            }
        }
        for (title, side, ports) in [
            ("inputs", Side::Input, ports.map(|ports| &ports.inputs)),
            ("outputs", Side::Output, ports.map(|ports| &ports.outputs)),
        ] {
            let _ = writeln!(text, "\n{title}:");
            let Some(ports) = ports else {
                text.push_str("  (not known until the missing values are given)\n");
                continue;
            };
            if ports.is_empty() {
                text.push_str("  (none)\n");
            }
            for port in ports {
                let _ = writeln!(text, "  {} : {}", port.name, kind_name(port.kind));
                self.port_meaning(side, port.name).write_text(&mut text);
            }
        }
        self.write_notes_and_links(&mut text);
        if self.shows_a_marked_limit() {
            let _ = writeln!(text, "\n{NOT_IN_CATALOG_TAG}: {MARK_MEANING}");
        }
        text
    }

    /// Whether a range line of the class ends in [`NOT_IN_CATALOG_TAG`].
    fn shows_a_marked_limit(&self) -> bool {
        self.meta.parameters.iter().any(|parameter| {
            self.parameter_range(parameter)
                .iter()
                .any(|line| line.ends_with(NOT_IN_CATALOG_TAG))
        })
    }

    /// The `notes:` and `links:` sections of the text rendering.
    fn write_notes_and_links(&self, text: &mut String) {
        let vocab = self.vocab.as_ref();
        text.push_str("\nnotes:\n");
        let notes = vocab.map_or(&[][..], |vocab| vocab.notes);
        if notes.is_empty() {
            text.push_str("  (none)\n");
        }
        for note in notes {
            let kind = note.kind.as_str();
            let _ = if note.subject.is_empty() {
                writeln!(text, "  {kind}: {}", note.text)
            } else {
                writeln!(text, "  {kind} ({}): {}", note.subject, note.text)
            };
        }
        text.push_str("\nlinks:\n");
        match vocab.and_then(|vocab| vocab.links.as_ref()) {
            Some(links) => {
                let _ = writeln!(
                    text,
                    "  source at the pinned Buildings commit: {}",
                    links.pinned_source
                );
                let _ = writeln!(
                    text,
                    "  help in the latest Buildings release (may drift from the pin): {}",
                    links.latest_help
                );
            }
            None => text.push_str("  (none)\n"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(class_path: &str) -> ClassView<'static> {
        let meta = class_metadata()
            .iter()
            .find(|meta| meta.class_path == class_path)
            .unwrap_or_else(|| panic!("{class_path} is a registered class"));
        ClassView::new(meta)
    }

    #[test]
    fn only_an_enumeration_type_names_an_enumeration() {
        for row in oce_api::enumeration_types() {
            let class = row.id.expect("an enumeration has an id");
            assert_eq!(enumeration_of(ValueType::Enum(class)), Some(row.class_path));
        }
        for other in [
            ValueType::Real,
            ValueType::Integer,
            ValueType::Boolean,
            ValueType::String,
        ] {
            assert_eq!(enumeration_of(other), None);
        }
    }

    #[test]
    fn a_port_reads_its_connectors_meaning_whichever_element_it_is() {
        let sum = view("CDL.Reals.MultiSum");
        let first = sum.port_meaning(Side::Input, "u_1");
        assert!(!first.description.is_empty());
        for element in ["u_2", "u_3", "u_1048576"] {
            assert_eq!(sum.port_meaning(Side::Input, element), first);
        }
        // Not an element of any input connector: no text, never another port's.
        for stranger in ["u", "u1", "u_0", "u_01", "v_1", "y", ""] {
            assert_eq!(
                sum.port_meaning(Side::Input, stranger),
                Meaning::default(),
                "{stranger:?}"
            );
        }
        // The output of the same name is a different connector on the other side.
        assert_ne!(sum.port_meaning(Side::Output, "y"), Meaning::default());
        assert_eq!(sum.port_meaning(Side::Output, "u1"), Meaning::default());
    }

    #[test]
    fn a_reserved_class_has_no_vocabulary_and_still_renders() {
        let reserved = class_metadata()
            .iter()
            .find(|meta| meta.class_path == "urn:oce:lowering#PassThrough.Real")
            .expect("the reserved Real pass-through");
        let view = ClassView::new(reserved);
        assert!(view.reserved);
        assert!(view.vocab.is_none());
        let ports = class_ports(reserved.class_path, &[]).expect("the pass-through resolves");
        let rows = PortRows::resolved(&ports);
        let json = view.to_json(Some(&rows));
        assert_eq!(json["links"], Value::Null);
        assert_eq!(json["notes"], json!([]));
        assert_eq!(json["inputs"][0]["description"], "");
        assert_eq!(json["inputs"][0]["unit"], "");
        assert_eq!(json["inputs"][0]["quantity"], "");
        let text = view.to_text(Some(&rows), &[]);
        assert!(
            text.ends_with("\nnotes:\n  (none)\n\nlinks:\n  (none)\n"),
            "{text}"
        );
        assert!(text.contains("\ninputs:\n  u : Real\n\noutputs:\n  y : Real\n"));
    }

    #[test]
    fn a_meaning_writes_only_what_it_has() {
        let lines = |description, unit, quantity| {
            let mut text = String::new();
            Meaning {
                description,
                unit,
                quantity,
            }
            .write_text(&mut text);
            text
        };
        assert_eq!(lines("", "", ""), "");
        assert_eq!(lines("Delay time", "", ""), "      Delay time\n");
        assert_eq!(
            lines("Delay time", "s", "Time"),
            "      Delay time\n      unit: s; quantity: Time\n"
        );
        assert_eq!(lines("", "1", ""), "      unit: 1\n");
        assert_eq!(lines("", "", "Time"), "      quantity: Time\n");
    }

    #[test]
    fn the_range_of_an_array_parameter_is_looked_up_by_its_cdl_name() {
        let extract = view("CDL.Routing.BooleanExtractSignal");
        let parameter = extract
            .meta
            .parameters
            .iter()
            .find(|parameter| parameter.name == "extract_<i>")
            .expect("the array template");
        assert_eq!(
            extract.parameter_range(parameter),
            ["1 <= extract_<i> <= nin"]
        );
    }
}
