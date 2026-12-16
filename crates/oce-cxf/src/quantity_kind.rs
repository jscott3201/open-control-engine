//! Connector-only QUDT kinds and delta markers, or literal S231 fallback. Resolve roles after property
//! aliases, typing tokens and reference identities have all been expanded. Never interpret
//! a parameter, catalog label, or an unrelated class merely because its name ends in Input.
use super::{
    AuthoredDiagnostics, CxfDocument, DiagCode, Diagnostic, Expansion, ExpansionBudget, Iri,
    PrefixTable, Site, TermAttr, expand_identity,
    property_keys::property_spelling::{LocalNames, malformed_authority},
    term_shape,
    token_expansion::expand_token,
    unread_modeled_key::{ends_in_any_case, is_in_any_case},
};
use crate::{
    namespace_near_miss::namespace_near_miss,
    unit_iri::{QUDT_SCHEMA_NAMESPACES, QUDT_UNIT_NAMESPACES},
};

const KIND: &str = "hasQuantityKind";
const DELTA: &str = "isDeltaQuantity";
const S231: &str = crate::export::S231_CONTEXT_IRI;
const PRESSURE: &str = "http://qudt.org/vocab/quantitykind/Pressure";

#[derive(Clone, Copy, PartialEq)]
enum Claim {
    Kind,
    Marker,
    Literal,
}

pub(super) struct Keys {
    carrier: String,
    marker: Option<String>,
}

impl Keys {
    pub(super) fn field(&self, key: &str) -> Option<&'static str> {
        if self.carrier == key {
            Some("quantity")
        } else if self.marker.as_deref() == Some(key) {
            Some("isDeltaQuantity")
        } else {
            None
        }
    }
}

fn classify(
    key: &str,
    locals: &LocalNames<'_>,
    table: &PrefixTable,
    budget: &mut ExpansionBudget,
    diags: &mut AuthoredDiagnostics,
    subject: &str,
) -> Result<Option<Claim>, DiagCode> {
    let mut probe = |candidate: &str| spelling(candidate, locals, table, budget, diags, subject);
    let direct = probe(key)?;
    // Whole terms may contain spaces. A foreign binding shadows even a compact
    // spelling that would otherwise be a reserved predicate.
    if direct.is_some() || table.contains_key(key) {
        return Ok(direct);
    }
    // The remaining probes can refuse, never supply a claim. Stop at a
    // foreign whole term rather than looking through it for another alias.
    let mut shadowed = |candidate: &str| {
        if probe(candidate)?.is_some() {
            return Err(DiagCode::MalformedDocument);
        }
        Ok(table.contains_key(candidate))
    };
    let trimmed = key.trim();
    if trimmed != key && shadowed(trimmed)? {
        return Ok(None);
    }
    // Only one wrapper. Preserve spaces in its contents for term lookup;
    // arbitrary @keywords must not pick up the binding of their bare name.
    let inner = unwrapped(trimmed);
    if let Some(inner) = inner
        && (shadowed(inner)? || (inner.trim() != inner && shadowed(inner.trim())?))
    {
        return Ok(None);
    }
    if let Some(compact) = super::malformed_key::without_whitespace(trimmed) {
        if shadowed(&compact)? {
            return Ok(None);
        }
        if let Some(bare) = unwrapped(&compact)
            && Some(bare) != inner.map(str::trim)
        {
            shadowed(bare)?;
        }
    }
    Ok(None)
}

fn unwrapped(key: &str) -> Option<&str> {
    key.strip_prefix('@')
        .filter(|k| k.contains(':') || reserved(k))
        .or_else(|| key.strip_prefix("_:"))
        .or_else(|| key.strip_prefix('<')?.strip_suffix('>'))
}

const EDGE: [char; 4] = ['.', '_', ';', ':'];

fn reserved(local: &str) -> bool {
    let name = local.trim_matches(EDGE);
    [KIND, DELTA]
        .iter()
        .any(|term| is_in_any_case(name.chars(), term))
}

/// Exclude foreign authorities without charging a long, shared vendor prefix
/// for every dotted key. A lead consisting only of separators is inconclusive.
fn possible_namespace(iri: Iri<'_>) -> bool {
    let (bytes, len) = iri.lead::<64>();
    let lead = &bytes[..len];
    let Some(colon) = lead.iter().position(|&b| b == b':') else {
        return false;
    };
    let scheme = &lead[..colon];
    if scheme.eq_ignore_ascii_case(b"qudt") || scheme.eq_ignore_ascii_case(b"s231") {
        return true;
    }
    if !scheme.eq_ignore_ascii_case(b"http") && !scheme.eq_ignore_ascii_case(b"https") {
        return false;
    }
    let rest = &lead[colon + 1..];
    let Some(start) = rest.iter().position(|b| !matches!(b, b'/' | b'\\')) else {
        return true;
    };
    let authority = &rest[start..];
    [b"qudt.org".as_slice(), b"data.ashrae.org"]
        .iter()
        .any(|host| {
            let n = authority.len().min(host.len());
            authority[..n].eq_ignore_ascii_case(&host[..n])
                && matches!(authority.get(n), None | Some(b':' | b'/' | b'\\'))
        })
}

/// Defer a whole-term binding to role discovery, without rewriting its DTO key.
pub(super) fn quantity_binding(key: &str, table: &PrefixTable) -> bool {
    table
        .get(key)
        .is_some_and(|binding| exact(Iri::whole(binding)).is_some())
}

fn exact(iri: Iri<'_>) -> Option<Claim> {
    if let Some(local) = QUDT_SCHEMA_NAMESPACES
        .iter()
        .find_map(|ns| iri.strip_prefix(ns))
    {
        return if local.is(KIND) {
            Some(Claim::Kind)
        } else if local.is(DELTA) {
            Some(Claim::Marker)
        } else {
            None
        };
    }
    (iri.strip_prefix(S231).is_some_and(|local| local.is(KIND)) || iri.is("S231:hasQuantityKind"))
        .then_some(Claim::Literal)
}

fn spelling(
    candidate: &str,
    locals: &LocalNames<'_>,
    table: &PrefixTable,
    budget: &mut ExpansionBudget,
    diags: &mut AuthoredDiagnostics,
    subject: &str,
) -> Result<Option<Claim>, DiagCode> {
    let iri = match expand_token(candidate, table) {
        Expansion::Expanded(iri) => iri,
        Expansion::Verbatim | Expansion::Relative => Iri::whole(candidate),
    };
    if let Some(claim) = exact(iri) {
        return Ok(Some(claim));
    }
    if let Some(miss) = locals.reserved_local(candidate, iri, table, &[KIND, DELTA]) {
        return if miss {
            Err(DiagCode::MalformedDocument)
        } else {
            Ok(None)
        };
    }
    // Reject impossible suffixes before joining. Never trim or scan a shared
    // binding per use: only a budgeted copy may undergo the full lexical checks.
    if !ends_in_any_case(iri, KIND)
        && !ends_in_any_case(iri, DELTA)
        && !iri.chars().next_back().is_some_and(|c| EDGE.contains(&c))
    {
        return Ok(None);
    }
    if !iri.is(candidate) && !possible_namespace(iri) {
        return Ok(None);
    }
    let expanded;
    let text = if iri.is(candidate) {
        candidate
    } else {
        let site = Site {
            slot: "property key",
            reference: false,
            node: Some(subject),
        };
        let Some(joined) = budget.expand(iri, candidate, site, diags) else {
            return Ok(None);
        };
        expanded = joined;
        &expanded
    };
    // Namespace case is ASCII, but local names use the same Unicode mappings
    // as the suffix filter and hasUnit (including the Kelvin sign for K).
    let schemas = QUDT_SCHEMA_NAMESPACES.into_iter().chain([S231]);
    if reserved(text) {
        return Err(DiagCode::MalformedDocument);
    }
    if schemas
        .clone()
        .any(|ns| text.strip_prefix(ns).is_some_and(reserved))
    {
        return Err(DiagCode::MalformedDocument);
    }
    let schema_case = schemas.clone().any(|ns| {
        text.get(..ns.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(ns))
            && text.get(ns.len()..).is_some_and(reserved)
    });
    // As for hasUnit, a case-only path edit belongs to the case rule.
    // Scheme and host case alone are namespace errors, not local spelling errors.
    if malformed_authority(text).is_some_and(|(local, _)| reserved(local)) {
        return Err(DiagCode::VocabularyNamespaceMismatch);
    }
    if let Some(miss) = schemas
        .chain(QUDT_UNIT_NAMESPACES)
        .chain([
            "http://qudt.org/vocab/quantitykind#",
            "http://qudt.org/vocab/quantitykind/",
        ])
        .filter_map(|ns| namespace_near_miss(text, ns))
        .find(|m| reserved(m.local))
        && !(miss.path_cased && schema_case)
    {
        return Err(DiagCode::VocabularyNamespaceMismatch);
    }
    if schema_case
        || text.split_once(':').is_some_and(|(prefix, local)| {
            (is_in_any_case(prefix.chars(), "qudt") || is_in_any_case(prefix.chars(), "S231"))
                && reserved(local)
        })
    {
        return Err(DiagCode::MalformedDocument);
    }
    Ok(None)
}

// Compare split expansions directly: a long binding reused by many literals must
// not be copied or scanned for every occurrence. No expansion bytes are added.
fn datatype(token: &str, name: &str, table: &PrefixTable) -> bool {
    match expand_token(token, table) {
        Expansion::Expanded(iri) => iri
            .strip_prefix("http://www.w3.org/2001/XMLSchema#")
            .is_some_and(|local| local.is(name)),
        Expansion::Verbatim => {
            token.strip_prefix("http://www.w3.org/2001/XMLSchema#") == Some(name)
                || (!table.contains_key("xsd") && token.strip_prefix("xsd:") == Some(name))
        }
        Expansion::Relative => false,
    }
}

fn literal(value: &crate::JsonText, table: &PrefixTable) -> Option<String> {
    if value.is_string() {
        return value.as_string();
    }
    let members = value.members()?;
    let text = members.get("@value")?.as_string()?;
    match members.len() {
        1 => Some(text),
        2 if datatype(&members.get("@type")?.as_string()?, "string", table) => Some(text),
        _ => None,
    }
}

fn marker(value: &crate::JsonText, table: &PrefixTable) -> Option<bool> {
    match value.as_str() {
        "true" => return Some(true),
        "false" => return Some(false),
        _ => {}
    }
    let members = value.members()?;
    if members.len() != 2 || !datatype(&members.get("@type")?.as_string()?, "boolean", table) {
        return None;
    }
    match members.get("@value")?.as_str() {
        "true" | "\"true\"" | "\"1\"" => Some(true),
        "false" | "\"false\"" | "\"0\"" => Some(false),
        _ => None,
    }
}

/// Decode only after uniqueness is known. A marker can refine a QUDT reference,
/// never literal text (even text that happens to look like that reference).
fn quantity(
    carrier: Option<(&crate::JsonText, Claim)>,
    delta: Option<&crate::JsonText>,
    subject: &str,
    table: &PrefixTable,
    budget: &mut ExpansionBudget,
    diags: &mut AuthoredDiagnostics,
) -> Option<TermAttr> {
    let malformed = |message: &str| {
        Diagnostic::error(DiagCode::MalformedDocument, message).with_subject(subject.to_owned())
    };
    if delta.is_some() && !matches!(carrier, Some((_, Claim::Kind))) {
        diags.raise(|| malformed("isDeltaQuantity requires a QUDT kind on the same connector"));
        return None;
    }
    let (value, claim) = carrier?;
    let mut term = if claim == Claim::Literal {
        let Some(text) = literal(value, table) else {
            diags.raise(|| malformed("S231:hasQuantityKind requires a string literal"));
            return None;
        };
        TermAttr::Bare(text)
    } else {
        let Some(id) = value
            .members()
            .filter(|m| m.len() == 1)
            .and_then(|m| m.get("@id")?.as_string())
        else {
            diags.raise(|| malformed("QUDT hasQuantityKind requires exactly one @id"));
            return None;
        };
        TermAttr::Iri {
            id,
            extra: Default::default(),
        }
    };
    if let Some(problem) = term_shape::problem(&term) {
        diags.raise(|| malformed(&format!("quantity is {problem} — malformed term")));
        return None;
    }
    if let TermAttr::Iri { id, .. } = &mut term {
        let start = diags.raised();
        expand_identity(
            id,
            "qudt:hasQuantityKind",
            Some(subject),
            table,
            budget,
            diags,
        );
        if diags.raised() != start {
            return None;
        }
        if let Some(value) = delta {
            match marker(value, table) {
                Some(true) if id == PRESSURE => {
                    return Some(TermAttr::Bare("PressureDifference".into()));
                }
                None => diags.raise(|| malformed("isDeltaQuantity requires a boolean")),
                Some(_) => diags.raise(|| {
                    Diagnostic::error(
                        DiagCode::NonSubsetConstruct,
                        "only true isDeltaQuantity with QUDT slash Pressure is supported",
                    )
                    .with_subject(subject.to_owned())
                }),
            }
            return None;
        }
    }
    Some(term)
}

pub(super) fn read(
    doc: &mut CxfDocument,
    table: &PrefixTable,
    budget: &mut ExpansionBudget,
    diags: &mut AuthoredDiagnostics,
    null_quantities: &[bool],
    sources: &mut super::Sources,
) {
    let ports = crate::resolve::connector_ids(doc);
    let locals = LocalNames::new(table);
    let roles: Vec<_> = doc
        .graph
        .iter()
        .map(|n| ports.contains(n.id.as_str()))
        .collect();
    for (index, (node, connector)) in doc.graph.iter_mut().zip(roles).enumerate() {
        if !connector {
            continue;
        }
        let subject = oce_diag::quoted_identifier(&node.id);
        let start = diags.len();
        let raised = diags.raised();
        let mut carrier = None;
        let mut delta = None;
        for (key, value) in node.other.iter() {
            if budget.has_ended() {
                return;
            }
            let refuse = |code, message: &str| {
                Diagnostic::error(
                    code,
                    format!("property `{}` {message}", crate::excerpt::quoted_key(key)),
                )
                .with_subject(subject.clone())
            };
            let claim = match classify(key, &locals, table, budget, diags, &subject) {
                Ok(None) => continue,
                Err(code) => {
                    diags.raise(|| {
                        refuse(
                            code,
                            "must spell a quantity predicate in its schema namespace",
                        )
                    });
                    continue;
                }
                Ok(Some(claim)) => claim,
            };
            if claim == Claim::Marker {
                if delta.is_some() {
                    diags
                        .raise(|| refuse(DiagCode::MalformedDocument, "duplicates a delta marker"));
                } else {
                    delta = Some((key, value));
                }
            } else if node.quantity.is_some()
                || null_quantities.get(index) == Some(&true)
                || carrier.is_some()
            {
                diags.raise(|| {
                    refuse(
                        DiagCode::MalformedDocument,
                        "duplicates a quantity declaration",
                    )
                });
            } else {
                carrier = Some((key, value, claim));
            }
        }
        if diags.raised() == raised
            && !budget.has_ended()
            && let Some(term) = quantity(
                carrier.map(|(_, v, c)| (v, c)),
                delta.map(|(_, v)| v),
                &subject,
                table,
                budget,
                diags,
            )
            && let Some((key, _, _)) = carrier
        {
            let keys = Keys {
                carrier: key.to_owned(),
                marker: delta.map(|(k, _)| k.to_owned()),
            };
            node.other.remove(&keys.carrier);
            if let Some(key) = &keys.marker {
                node.other.remove(key);
            }
            if let Some(declared) = sources.declared.get_mut(index) {
                *declared = true;
            }
            sources.kinds.insert(index, keys);
            node.quantity = Some(Box::new(term));
        }
        diags.remember_source(start, &node.id);
    }
}
