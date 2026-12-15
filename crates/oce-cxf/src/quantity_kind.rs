//! QUDT quantity kinds are connector declarations only. Resolve roles after property
//! aliases, typing tokens and reference identities have all been expanded. Never interpret
//! a parameter, catalog label, or an unrelated class merely because its name ends in Input.
use super::{
    AuthoredDiagnostics, CxfDocument, DiagCode, Diagnostic, Expansion, ExpansionBudget, Iri,
    PrefixTable, Site, TermAttr, expand_identity, term_shape,
    token_expansion::expand_token,
    unread_modeled_key::{ends_in_any_case, is_in_any_case},
};
use crate::{
    namespace_near_miss::namespace_near_miss,
    unit_iri::{QUDT_SCHEMA_NAMESPACES, QUDT_UNIT_NAMESPACES},
};

const KIND: &str = "hasQuantityKind";

fn classify(
    key: &str,
    table: &PrefixTable,
    budget: &mut ExpansionBudget,
    diags: &mut AuthoredDiagnostics,
    subject: &str,
) -> Result<bool, DiagCode> {
    let ignored = |c: char| c.is_whitespace() || oce_diag::is_cxf_invisible(c);
    let compact = key
        .contains(ignored)
        .then(|| key.chars().filter(|&c| !ignored(c)).collect::<String>());
    let candidate = compact.as_deref().unwrap_or(key);
    let iri = match expand_token(candidate, table) {
        Expansion::Expanded(iri) => iri,
        Expansion::Verbatim => Iri::whole(candidate),
        Expansion::Relative => return Ok(false),
    };
    if !ends_in_any_case(iri, KIND) {
        return Ok(false);
    }
    if QUDT_SCHEMA_NAMESPACES
        .iter()
        .any(|ns| iri.strip_prefix(ns).is_some_and(|local| local.is(KIND)))
    {
        return if compact.is_some() {
            Err(DiagCode::MalformedDocument)
        } else {
            Ok(true)
        };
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
            return Ok(false);
        };
        expanded = joined;
        &expanded
    };
    // Namespace case is ASCII, but local names use the same Unicode mappings
    // as the suffix filter and hasUnit (including the Kelvin sign for K).
    let is_kind = |local: &str| is_in_any_case(local.chars(), KIND);
    if QUDT_SCHEMA_NAMESPACES
        .into_iter()
        .any(|ns| text.strip_prefix(ns).is_some_and(is_kind))
    {
        return Err(DiagCode::MalformedDocument);
    }
    let schema_case = QUDT_SCHEMA_NAMESPACES.into_iter().any(|ns| {
        text.get(..ns.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(ns))
            && text.get(ns.len()..).is_some_and(is_kind)
    });
    // As for hasUnit, a case-only path edit belongs to the case rule.
    // Scheme and host case alone are namespace errors, not local spelling errors.
    if let Some(miss) = QUDT_SCHEMA_NAMESPACES
        .into_iter()
        .chain(QUDT_UNIT_NAMESPACES)
        .chain([
            "http://qudt.org/vocab/quantitykind#",
            "http://qudt.org/vocab/quantitykind/",
        ])
        .filter_map(|ns| namespace_near_miss(text, ns))
        .find(|m| is_kind(m.local))
        && !(miss.path_cased && schema_case)
    {
        return Err(DiagCode::VocabularyNamespaceMismatch);
    }
    if schema_case
        || text
            .split_once(':')
            .is_some_and(|(prefix, local)| prefix.eq_ignore_ascii_case("qudt") && is_kind(local))
    {
        return Err(DiagCode::MalformedDocument);
    }
    Ok(false)
}

pub(super) fn read(
    doc: &mut CxfDocument,
    table: &PrefixTable,
    budget: &mut ExpansionBudget,
    diags: &mut AuthoredDiagnostics,
    kinds: &mut std::collections::HashMap<usize, String>,
) {
    let ports = crate::resolve::connector_ids(doc);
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
        let mut found = None;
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
            match classify(key, table, budget, diags, &subject) {
                Ok(false) => continue,
                Err(code) => {
                    diags.raise(|| {
                        refuse(
                            code,
                            "must spell hasQuantityKind in the QUDT schema namespace",
                        )
                    });
                    continue;
                }
                Ok(true) => {}
            }
            if node.quantity.is_some() || found.is_some() {
                diags.raise(|| {
                    refuse(
                        DiagCode::MalformedDocument,
                        "duplicates a quantity declaration",
                    )
                });
                continue;
            }
            let Some(id) = value
                .members()
                .filter(|v| v.len() == 1)
                .and_then(|v| v.get("@id")?.as_string())
            else {
                diags.raise(|| refuse(DiagCode::MalformedDocument, "requires exactly one @id"));
                continue;
            };
            let mut term = TermAttr::Iri {
                id,
                extra: Default::default(),
            };
            if let Some(problem) = term_shape::problem(&term) {
                diags.raise(|| {
                    refuse(
                        DiagCode::MalformedDocument,
                        &format!("is {problem} — malformed term"),
                    )
                });
                continue;
            }
            if let TermAttr::Iri { id, .. } = &mut term {
                expand_identity(
                    id,
                    "qudt:hasQuantityKind",
                    Some(&subject),
                    table,
                    budget,
                    diags,
                );
            }
            found = Some((key.to_owned(), term));
        }
        if let Some((key, term)) = found {
            node.other.remove(&key);
            kinds.insert(index, key);
            node.quantity = Some(Box::new(term));
        }
        diags.remember_source(start, &node.id);
    }
}
