//! Unit tests for the typing-token reader (`typing_tokens.rs`): what each token expands to, and
//! the one refusal it raises, if any, in the order the module documents.

use super::*;

const S231_NS: &str = "http://data.ashrae.org/S231#";

fn table(bindings: &[(&str, &str)]) -> PrefixTable {
    bindings
        .iter()
        .map(|(term, iri)| ((*term).to_owned(), (*iri).to_owned()))
        .collect()
}

/// `token` read on the node `urn:n` under `bindings`: the token after reading, and the codes
/// raised.
fn read(token: &str, bindings: &[(&str, &str)]) -> (String, Vec<DiagCode>) {
    let mut value = token.to_owned();
    let mut diags = AuthoredDiagnostics::new();
    read_typing(
        &mut value,
        "@type",
        "urn:n",
        &table(bindings),
        &mut ExpansionBudget::new(),
        &mut diags,
    );
    (value, diags.into_iter().map(|diag| diag.code).collect())
}

#[test]
fn an_absolute_token_is_kept_or_expanded_and_raises_nothing() {
    let bindings = [
        ("S231", S231_NS),
        ("ex", "http://example.org#"),
        ("T", "urn:t"),
    ];
    for (token, read_as) in [
        (
            "http://example.org#Pkg.Block",
            "http://example.org#Pkg.Block",
        ),
        ("urn:x", "urn:x"),
        ("vendor:Thing", "vendor:Thing"),
        ("ex:Pkg.Block", "http://example.org#Pkg.Block"),
        ("S231:Block", "http://data.ashrae.org/S231#Block"),
        ("T", "urn:t"),
    ] {
        assert_eq!(
            read(token, &bindings),
            (read_as.to_owned(), Vec::new()),
            "{token}"
        );
    }
}

#[test]
fn a_relative_token_is_kept_as_written_and_refused_once() {
    let bindings = [("S231", S231_NS), ("ex", "http://example.org#")];
    for token in [
        "CDL.Reals.Add",
        "NotAnIri",
        "",
        "2024:x",
        "2024://x",
        ":x",
        "ab:",
        "ex:c d",
        " x",
        "x ",
        "\u{a0}x",
        "\u{FF33}231:Block",
    ] {
        assert_eq!(
            read(token, &bindings),
            (token.to_owned(), vec![DiagCode::RelativeIri]),
            "{token:?}"
        );
    }
}

#[test]
fn each_earlier_refusal_ends_the_checks_of_its_token() {
    let bindings = table(&[("S231", S231_NS), ("s231", S231_NS)]);
    for (token, code, message) in [
        // Step 1: a control character, even in a token that is also relative.
        (
            "\u{200B}CDL.Reals.Add",
            DiagCode::MalformedDocument,
            "@type `\\u{200B}CDL.Reals.Add` on node `urn:n` carries U+200B, a format character \
             (Cf), which no reader can see; write the type without format or control characters"
                .to_owned(),
        ),
        // Step 2: an S231 term once trimmed, which is relative as written.
        (
            " S231:Real",
            DiagCode::MalformedDocument,
            format!(
                "@type \" S231:Real\" on node `urn:n` carries surrounding whitespace; without it, it \
                 names `Real` in `{S231_NS}`; write it as `S231:Real`"
            ),
        ),
        // Step 4: a near miss, and the prefix in another case, both relative as written.
        (
            "HTTP://data.ashrae.org/S231#Ext Block",
            DiagCode::VocabularyNamespaceMismatch,
            format!(
                "@type `HTTP://data.ashrae.org/S231#Ext Block` on node `urn:n` is in \
                 `HTTP://data.ashrae.org/S231#`; the S231 vocabulary is read only in `{S231_NS}`; \
                 write the S231 term with no whitespace"
            ),
        ),
        (
            "s231:Ext Block",
            DiagCode::VocabularyNamespaceMismatch,
            format!(
                "@type `s231:Ext Block` on node `urn:n` begins `s231:`, which is `S231:` in another \
                 letter case, and is read as no S231 term; the S231 vocabulary is read only in \
                 `{S231_NS}`; write the S231 term with no whitespace"
            ),
        ),
        // Step 5: a term the vocabulary does not hold, relative as written.
        (
            "S231:Ext Block",
            DiagCode::MalformedDocument,
            "@type `S231:Ext Block` on node `urn:n` names `Ext Block`, which is no term of the \
             S231 vocabulary the engine reads (a CXF-Core class or data type, a term the engine \
             writes, a registered CDL block class, or a CDL or G36 enumeration type by its full \
             path)"
                .to_owned(),
        ),
    ] {
        let mut value = token.to_owned();
        let mut diags = AuthoredDiagnostics::new();
        read_typing(
            &mut value,
            "@type",
            "urn:n",
            &bindings,
            &mut ExpansionBudget::new(),
            &mut diags,
        );
        assert_eq!(value, token, "{token:?}");
        let diags: Vec<Diagnostic> = diags.into_iter().collect();
        assert_eq!(
            diags,
            [Diagnostic::error(code, message).with_subject("urn:n")],
            "{token:?}"
        );
    }
}

#[test]
fn a_padded_token_no_earlier_rule_refuses_is_relative_whichever_side_the_pad_is_on() {
    // `s231` bound to another namespace: trimmed, each is that namespace's class. As written
    // none expands, and none is judged by the prefix-case rule (the review of GitHub #839).
    let bindings = [("S231", S231_NS), ("s231", "http://example.org/s#")];
    assert_eq!(
        read("s231:Block", &bindings),
        ("http://example.org/s#Block".to_owned(), Vec::new())
    );
    for token in [
        " s231:Block",
        "s231:Block ",
        " s231:Block\t",
        "s231:Block\u{a0}",
    ] {
        assert_eq!(
            read(token, &bindings),
            (token.to_owned(), vec![DiagCode::RelativeIri]),
            "{token:?}"
        );
    }
}

#[test]
fn a_padded_whole_token_term_expands() {
    let bindings = [(" T ", "urn:t")];
    assert_eq!(read(" T ", &bindings), ("urn:t".to_owned(), Vec::new()));
}

#[test]
fn an_ended_budget_reads_nothing_and_an_expansion_that_does_not_fit_is_the_one_refusal() {
    let mut budget = ExpansionBudget::new();
    let long = format!("urn:long:{}#", "x".repeat(9 * 1024 * 1024));
    let bindings = table(&[("p", long.as_str())]);
    let mut diags = AuthoredDiagnostics::new();
    let mut value = "p:T".to_owned();
    read_typing(
        &mut value,
        "@type",
        "urn:n",
        &bindings,
        &mut budget,
        &mut diags,
    );
    assert_eq!(value, "p:T");
    assert!(budget.has_ended());
    let codes: Vec<DiagCode> = diags.into_iter().map(|diag| diag.code).collect();
    assert_eq!(codes, [DiagCode::ResourceLimitExceeded]);
    // Once ended, a relative token is not read at all.
    let mut diags = AuthoredDiagnostics::new();
    let mut value = "CDL.Reals.Add".to_owned();
    read_typing(
        &mut value,
        "@type",
        "urn:n",
        &bindings,
        &mut budget,
        &mut diags,
    );
    assert!(diags.is_empty());
}

#[test]
fn the_refusal_quotes_the_token_shows_its_whitespace_and_names_the_node() {
    let refusal = relative_typing("CDL.Reals.Add", "@type", "urn:n");
    assert_eq!(refusal.code, DiagCode::RelativeIri);
    assert!(refusal.is_error());
    assert_eq!(refusal.subject.as_deref(), Some("urn:n"));
    assert_eq!(
        refusal.message,
        "@type `CDL.Reals.Add` on node `urn:n` is a relative IRI reference, and the document \
         declares no @base to resolve it against; write the type as an absolute IRI, or as a \
         compact IRI under a prefix the @context binds"
    );
    let padded = relative_typing(" x ", "S231:isOfDataType", "urn:n");
    assert!(
        padded.message.starts_with(
            "S231:isOfDataType \" x \" on node `urn:n` carries surrounding whitespace, which no \
             IRI holds, so it is a relative IRI reference"
        ),
        "{}",
        padded.message
    );
    let inner = relative_typing("ex:c d", "@type", "urn:n");
    assert!(
        inner
            .message
            .starts_with("@type \"ex:c d\" on node `urn:n` holds whitespace, which no IRI holds"),
        "{}",
        inner.message
    );
    // With no `@id`, the subject is the token, an excerpt with each control character escaped.
    let long = format!("{}\u{7}", "A".repeat(100));
    let unnamed = relative_typing(&long, "@type", "");
    assert_eq!(
        unnamed.subject.as_deref(),
        Some(format!("{}\\u{{0007}}", "A".repeat(100)).as_str())
    );
    let unnamed = relative_typing("A\u{7}", "@type", "");
    assert_eq!(unnamed.subject.as_deref(), Some("A\\u{0007}"));
}
