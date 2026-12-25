//! Independent pins for the registry warning inventory and its per-instance upper bounds.

use super::*;
use crate::RuntimeWarningCode;
use proc_macro2::{Delimiter, TokenStream, TokenTree};
use std::{collections::BTreeMap, fs, path::Path};
use syn::{
    Attribute, Item, Token,
    parse::{ParseStream, Parser},
};

// The two branches of each extractor are mutually exclusive. Log/Log10 have two
// callers of the same emitting helper, so pin the callers as well as the statement.
const SITES: &[(&str, &str)] = &[
    // Ctx::warn forwards to the sink; this is not an additional per-instance record.
    (
        "lib.rs",
        "self.diag.warn(source,self.block_index,code,message,self.t);",
    ),
    (
        "logical.rs",
        r#"ctx.warn("CDL.Logical.Sources.SampleTrigger",crate::RuntimeWarningCode::SampleTriggerSpan,SAMPLE_SPAN_WARNING);"#,
    ),
    (
        "reals_arithmetic.rs",
        "ctx.warn(self.signature().class_path,crate::RuntimeWarningCode::LineSupportPointsNotIncreasing,crate::warning_budget::LINE_WARNING);",
    ),
    (
        "reals_filters.rs",
        r#"ctx.warn("CDL.Reals.Derivative",crate::RuntimeWarningCode::DerivativeTimeConstantClamped,crate::warning_budget::DERIVATIVE_WARNING);"#,
    ),
    (
        "reals_moving_average.rs",
        r#"ctx.warn("CDL.Reals.MovingAverage",crate::RuntimeWarningCode::MovingAverageCoalesced,self.coalesced_warning);"#,
    ),
    (
        "reals_sources.rs",
        "ctx.warn(self.signature().class_path,crate::RuntimeWarningCode::CalendarTimeUnavailable,crate::warning_budget::CALENDAR_WARNING);",
    ),
    (
        "reals_transcendental.rs",
        r#"ctx.warn("CDL.Reals.Atan2",crate::RuntimeWarningCode::Atan2BothZero,crate::warning_budget::ATAN2_WARNING);"#,
    ),
    (
        "reals_transcendental.rs",
        "ctx.warn(class_path,crate::RuntimeWarningCode::LogDomain,message);",
    ),
    (
        "reals_transcendental.rs",
        r#"warn_if_not_positive(ctx,"CDL.Reals.Log",LOG_DOMAIN_WARNING,u);"#,
    ),
    (
        "reals_transcendental.rs",
        r#"warn_if_not_positive(ctx,"CDL.Reals.Log10",LOG10_DOMAIN_WARNING,u);"#,
    ),
    (
        "routing.rs",
        "ctx.warn(self.signature().class_path,crate::RuntimeWarningCode::ExtractorEmpty,EXTRACTOR_WARNING);",
    ),
    (
        "routing.rs",
        "ctx.warn(self.signature().class_path,crate::RuntimeWarningCode::ExtractorIndexClamped,EXTRACTOR_WARNING);",
    ),
    (
        "routing_boolean.rs",
        "ctx.warn(self.signature().class_path,crate::RuntimeWarningCode::ExtractorEmpty,EXTRACTOR_WARNING);",
    ),
    (
        "routing_boolean.rs",
        "ctx.warn(self.signature().class_path,crate::RuntimeWarningCode::ExtractorIndexClamped,EXTRACTOR_WARNING);",
    ),
    (
        "routing_integer.rs",
        "ctx.warn(self.signature().class_path,crate::RuntimeWarningCode::ExtractorEmpty,EXTRACTOR_WARNING);",
    ),
    (
        "routing_integer.rs",
        "ctx.warn(self.signature().class_path,crate::RuntimeWarningCode::ExtractorIndexClamped,EXTRACTOR_WARNING);",
    ),
    (
        "utilities.rs",
        "ctx.warn(self.signature().class_path,crate::RuntimeWarningCode::SunRiseSetUnavailable,crate::warning_budget::SOLAR_WARNING);",
    ),
    (
        "utilities.rs",
        "ctx.warn(self.signature().class_path,crate::RuntimeWarningCode::AssertConditionFalse, &self.message);",
    ),
];

fn production_tokens(input: ParseStream<'_>) -> syn::Result<Vec<TokenTree>> {
    let mut tokens = Vec::new();
    while !input.is_empty() {
        if input.peek(Token![#]) && input.peek2(syn::token::Bracket) {
            let attrs = input.call(Attribute::parse_outer)?;
            if attrs.iter().any(|a| {
                a.path().is_ident("cfg")
                    && a.parse_args::<syn::Ident>()
                        .is_ok_and(|name| name == "test")
            }) {
                input.parse::<Item>()?;
            }
        } else {
            tokens.push(input.parse()?);
        }
    }
    Ok(tokens)
}

fn scan(stream: TokenStream, result: &mut Vec<String>) {
    let tokens = production_tokens.parse2(stream).unwrap();
    for (i, token) in tokens.iter().enumerate() {
        let TokenTree::Group(group) = token else {
            continue;
        };
        scan(group.stream(), result);
        if group.delimiter() != Delimiter::Parenthesis {
            continue;
        }
        let [before @ .., TokenTree::Ident(name)] = &tokens[..i] else {
            continue;
        };
        let head = match before {
            [
                ..,
                TokenTree::Ident(this),
                TokenTree::Punct(field),
                receiver,
                TokenTree::Punct(dot),
            ] if name == "warn"
                && this == "self"
                && field.as_char() == '.'
                && dot.as_char() == '.' =>
            {
                format!("self.{receiver}.warn")
            }
            [.., receiver, TokenTree::Punct(dot)] if name == "warn" && dot.as_char() == '.' => {
                format!("{receiver}.warn")
            }
            [
                ..,
                TokenTree::Ident(ctx),
                TokenTree::Punct(a),
                TokenTree::Punct(b),
            ] if name == "warn" && ctx == "Ctx" && a.as_char() == ':' && b.as_char() == ':' => {
                "Ctx::warn".into()
            }
            _ if name == "warn_if_not_positive"
                && !matches!(before.last(), Some(TokenTree::Ident(id)) if id == "fn") =>
            {
                name.to_string()
            }
            _ => continue,
        };
        let mut args: Vec<_> = group.stream().into_iter().collect();
        if matches!(args.last(), Some(TokenTree::Punct(p)) if p.as_char() == ',') {
            args.pop();
        }
        let args: TokenStream = args.into_iter().collect();
        result.push(
            format!("{head}({args});")
                .parse::<TokenStream>()
                .unwrap()
                .to_string(),
        );
    }
}

fn statements(text: &str) -> Vec<String> {
    let mut result = Vec::new();
    scan(text.parse().unwrap(), &mut result);
    result.sort();
    result
}

fn collect_sources(dir: &Path, root: &Path, files: &mut BTreeMap<String, String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            let name = path.file_name().unwrap().to_string_lossy();
            if name != "tests" && !name.ends_with("_tests") {
                collect_sources(&path, root, files);
            }
        } else if path.extension().is_some_and(|ext| ext == "rs")
            && !path
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .ends_with("_tests")
        {
            files.insert(
                path.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
                fs::read_to_string(path).unwrap(),
            );
        }
    }
}

#[test]
fn warning_statements_and_shared_helper_callers_match_the_reservation_inventory() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = BTreeMap::new();
    collect_sources(&root, &root, &mut files);
    let actual: Vec<_> = files
        .iter()
        .flat_map(|(file, text)| {
            statements(text)
                .into_iter()
                .map(move |call| (file.as_str(), call))
        })
        .collect();
    let mut expected: Vec<_> = SITES
        .iter()
        .map(|&(file, stmt)| (file, stmt.parse::<TokenStream>().unwrap().to_string()))
        .collect();
    expected.sort();
    assert_eq!(actual, expected);
}

macro_rules! pinned_warning_codes {
    ($($variant:ident => $text:literal, $classes:expr;)+) => {
        const PINNED_CODES: &[RuntimeWarningCode] = &[$(RuntimeWarningCode::$variant,)+];

        fn pin(code: RuntimeWarningCode) -> (&'static str, &'static [&'static str]) {
            match code {
                $(RuntimeWarningCode::$variant => ($text, $classes),)+
            }
        }
    };
}

const EXTRACTORS: &[&str] = &[
    "CDL.Routing.BooleanExtractor",
    "CDL.Routing.RealExtractor",
    "CDL.Routing.IntegerExtractor",
];

pinned_warning_codes! {
    MovingAverageCoalesced => "moving-average-coalesced", &["CDL.Reals.MovingAverage"];
    DerivativeTimeConstantClamped => "derivative-time-constant-clamped", &["CDL.Reals.Derivative"];
    Atan2BothZero => "atan2-both-zero", &["CDL.Reals.Atan2"];
    LogDomain => "log-domain", &["CDL.Reals.Log", "CDL.Reals.Log10"];
    ExtractorEmpty => "extractor-empty", EXTRACTORS;
    ExtractorIndexClamped => "extractor-index-clamped", EXTRACTORS;
    CalendarTimeUnavailable => "calendar-time-unavailable", &["CDL.Reals.Sources.CalendarTime"];
    SunRiseSetUnavailable => "sun-rise-set-unavailable", &["CDL.Utilities.SunRiseSet"];
    AssertConditionFalse => "assert-condition-false", &["CDL.Utilities.Assert"];
    SampleTriggerSpan => "sample-trigger-span", &["CDL.Logical.Sources.SampleTrigger"];
    LineSupportPointsNotIncreasing => "line-support-points-not-increasing", &["CDL.Reals.Line"];
}

#[test]
fn runtime_warning_names_are_exact_and_reserved_only_for_their_producers() {
    let mut seen = std::collections::BTreeSet::new();
    for &code in PINNED_CODES {
        let (spelling, classes) = pin(code);
        assert_eq!(code.as_str(), spelling);
        assert!(seen.insert(spelling), "duplicate spelling {spelling}");
        // The digit in the established CDL Atan2 name is the sole exception.
        assert!(
            !spelling.is_empty()
                && spelling.bytes().all(|b| b.is_ascii_lowercase()
                    || b == b'-'
                    || (code == RuntimeWarningCode::Atan2BothZero && b == b'2'))
        );
        assert_eq!(RuntimeWarningCode::parse(code.as_str()), Some(code));
        assert!(!classes.is_empty(), "no producer pinned for {code:?}");
        for class in classes {
            assert!(crate::lookup(class).is_some(), "unregistered {class}");
        }
    }
    let defaults = ParamTable::default();
    for entry in crate::registry::all_entries() {
        let class = entry.class_path;
        let codes = RuntimeWarningCode::for_class(class);
        let expected: Vec<_> = PINNED_CODES
            .iter()
            .copied()
            .filter(|code| pin(*code).1.contains(&class))
            .collect();
        assert_eq!(codes, expected, "{class}");
        assert_eq!(
            codes.is_empty(),
            warning_message_bytes(class, &defaults).is_none(),
            "{class}: warning codes and message budget must agree"
        );
    }
    assert!(RuntimeWarningCode::for_class("Unregistered").is_empty());
    for text in ["", "Log-Domain", "log-domain "] {
        assert_eq!(RuntimeWarningCode::parse(text), None);
    }
}

#[test]
fn assert_event_schema_lists_each_runtime_warning_code_once() {
    let schema: serde_json::Value = serde_json::from_str(include_str!(
        "../../oce-api/contracts/assertions.schema.json"
    ))
    .expect("valid assertions schema");
    let mut declared: Vec<_> = schema["types"]["AssertEvent"]["code"]
        .as_array()
        .expect("AssertEvent.code must be an array")
        .iter()
        .map(|value| value.as_str().expect("warning code must be a string"))
        .collect();
    let mut expected: Vec<_> = PINNED_CODES.iter().map(|code| code.as_str()).collect();
    declared.sort_unstable();
    expected.sort_unstable();
    assert_eq!(declared, expected);
}

#[test]
fn emitter_spelling_and_literals_do_not_hide_calls_or_invent_test_sites() {
    let source = r##"
        #[cfg(test)] mod tests { fn check(cx: &Ctx) { cx.warn("test", "only") } }
        fn emit(cx: &Ctx, context: &Ctx) {
            let _ = r#"ignore // literal.warn() "#; cx.warn("https://source", "a; b");
            /* cx.warn("comment", "only"); */ Ctx::warn(context, "source", "message");
            warn_if_not_positive(context, "class", "reason", value);
        }
    "##;
    let mut expected = [
        r#"cx.warn("https://source","a; b");"#,
        r#"Ctx::warn(context,"source","message");"#,
        r#"warn_if_not_positive(context,"class","reason",value);"#,
    ]
    .map(|s| s.parse::<TokenStream>().unwrap().to_string());
    expected.sort();
    assert_eq!(statements(source), expected);
}

#[test]
fn every_registry_class_contributes_its_exact_maximum_or_nothing() {
    let text = "温⚠";
    let params = ParamTable {
        values: vec![("message".into(), Value::String(text.into()))],
    };
    let actual: BTreeMap<_, _> = crate::registry::all_entries()
        .filter_map(|entry| {
            warning_message_bytes(entry.class_path, &params).map(|n| (entry.class_path, n))
        })
        .collect();
    let expected = BTreeMap::from([
        ("CDL.Reals.Atan2", 89),
        ("CDL.Reals.Log", 74),
        ("CDL.Reals.Log10", 76),
        ("CDL.Reals.Sources.CalendarTime", 80),
        ("CDL.Reals.Derivative", 96),
        ("CDL.Reals.MovingAverage", 120),
        ("CDL.Logical.Sources.SampleTrigger", 141),
        ("CDL.Utilities.SunRiseSet", 78),
        ("CDL.Utilities.Assert", 6),
        ("CDL.Routing.RealExtractor", 38),
        ("CDL.Routing.BooleanExtractor", 38),
        ("CDL.Routing.IntegerExtractor", 38),
        ("CDL.Reals.Line", 25),
    ]);
    assert_eq!(actual, expected);
}

#[test]
fn a_moving_average_reserves_the_longer_of_its_two_warnings() {
    use crate::reals_moving_average::{COALESCED_WARNING, DECLARED_PERIOD_WARNING};
    // Counted by hand: ASCII sentences of 120 and 116 bytes.
    assert_eq!(COALESCED_WARNING.len(), 120);
    assert_eq!(DECLARED_PERIOD_WARNING.len(), 116);
    let reserved = warning_message_bytes("CDL.Reals.MovingAverage", &ParamTable::default());
    assert_eq!(reserved, Some(120));
}

#[test]
fn a_line_reserves_its_warning_only_while_a_limit_checks_its_support_points() {
    let gates = |below: Option<bool>, above: Option<bool>| ParamTable {
        values: [("limitBelow", below), ("limitAbove", above)]
            .into_iter()
            .filter_map(|(name, value)| value.map(|on| (name.into(), Value::Boolean(on))))
            .collect(),
    };
    // Upstream's sentence less its instance suffix, counted by hand: 25 ASCII bytes.
    assert_eq!(LINE_WARNING, "x2 must be bigger than x1");
    for (below, above, reserved) in [
        (None, None, Some(25)),
        (Some(true), Some(true), Some(25)),
        (Some(true), Some(false), Some(25)),
        (Some(false), Some(true), Some(25)),
        (Some(false), None, Some(25)),
        (None, Some(false), Some(25)),
        (Some(false), Some(false), None),
    ] {
        assert_eq!(
            warning_message_bytes("CDL.Reals.Line", &gates(below, above)),
            reserved,
            "limitBelow {below:?}, limitAbove {above:?}"
        );
    }
}
