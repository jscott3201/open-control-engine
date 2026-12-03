//! The severity of each engine diagnostic's finding (decision 14 as amended for issue #879):
//! the table pinned row for row, held to the warnings the engine's sources raise outside test
//! files and `#[cfg(test)]` items, and the mapping over every severity.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use oce_api::{DiagCode, DiagnosticSeverity};

use super::{ENGINE_WARNINGS, finding_severity};
use crate::validate::Severity;

/// The table as the code strings an author sees, with the severity of each finding.
fn table() -> Vec<(&'static str, Severity)> {
    ENGINE_WARNINGS
        .iter()
        .map(|&(code, severity)| (code.as_str(), severity))
        .collect()
}

#[test]
fn every_engine_warning_is_an_error_finding_but_stage_zero_hold() {
    assert_eq!(
        table(),
        [
            ("analog-coerced-to-real", Severity::Error),
            ("conflicting-interface-declaration", Severity::Error),
            ("display-unit-divergence", Severity::Error),
            ("export-deferred", Severity::Error),
            ("parameter-out-of-range", Severity::Error),
            ("stage-zero-hold", Severity::Warning),
            ("undriven-boundary-output", Severity::Error),
            ("unused-boundary-input", Severity::Error),
        ]
    );
    let mut sorted = table();
    sorted.sort_by_key(|&(code, _)| code);
    sorted.dedup_by_key(|&mut (code, _)| code);
    assert_eq!(
        sorted,
        table(),
        "the rows are in code order, each code once"
    );
}

#[test]
fn each_row_maps_a_warning_to_its_severity_and_an_error_stays_an_error() {
    for (code, severity) in table() {
        assert_eq!(
            finding_severity(DiagnosticSeverity::Warning, code),
            Some(severity),
            "{code}"
        );
        assert_eq!(
            finding_severity(DiagnosticSeverity::Error, code),
            Some(Severity::Error),
            "{code}"
        );
        assert_eq!(
            finding_severity(DiagnosticSeverity::Info, code),
            None,
            "{code}"
        );
    }
}

#[test]
fn a_warning_the_table_does_not_list_is_an_error_finding() {
    // Only an engine newer than the table can raise one; decision 14's rule applies.
    for code in [
        "",
        "stage-zero-hold ",
        "Stage-Zero-Hold",
        "a-future-warning",
    ] {
        assert_eq!(
            finding_severity(DiagnosticSeverity::Warning, code),
            Some(Severity::Error),
            "{code:?}"
        );
    }
    // An error code raised as a warning by some future pass is an error finding too.
    assert_eq!(
        finding_severity(
            DiagnosticSeverity::Warning,
            DiagCode::ResourceLimitExceeded.as_str()
        ),
        Some(Severity::Error)
    );
}

/// The repository's `crates` directory.
fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every `.rs` file under `dir`, test files and `tests` directories left out (a test may raise
/// any code as a warning to exercise a list; the engine never does). The test items inside a
/// source file are left out by [`without_test_items`].
fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .map(|entry| entry.expect("a directory entry").path())
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if path.is_dir() {
            if name != "tests" {
                sources(&path, found);
            }
        } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
            found.push(path);
        }
    }
}

/// The source files of every engine crate (`crates/oce-*/src`), the leverage crates left out.
fn engine_sources() -> Vec<PathBuf> {
    let mut crates: Vec<PathBuf> = std::fs::read_dir(crates_dir())
        .expect("the crates directory")
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("oce-"))
        })
        .collect();
    crates.sort();
    let mut found = Vec::new();
    for krate in crates {
        sources(&krate.join("src"), &mut found);
    }
    found
}

/// Whether `byte` can be part of an identifier.
fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The end of the string, raw string or character literal, or the comment, that starts at
/// `bytes[at]`, or `None` when nothing of the kind starts there (a lifetime's `'` included).
fn skipped_from(bytes: &[u8], at: usize) -> Option<usize> {
    let find = |from: usize, needle: &[u8]| {
        bytes
            .get(from..)
            .and_then(|rest| rest.windows(needle.len()).position(|w| w == needle))
            .map_or(bytes.len(), |p| from + p + needle.len())
    };
    match (bytes[at], bytes.get(at + 1).copied()) {
        (b'/', Some(b'/')) => Some(find(at, b"\n")),
        (b'/', Some(b'*')) => Some(find(at + 2, b"*/")),
        (b'"', _) => {
            let mut i = at + 1;
            while i < bytes.len() && bytes[i] != b'"' {
                i += if bytes[i] == b'\\' { 2 } else { 1 };
            }
            Some(i + 1)
        }
        (b'r', Some(b'"' | b'#')) => {
            let before = |k: usize| at >= k && is_ident(bytes[at - k]);
            if before(1) && !(bytes[at - 1] == b'b' && !before(2)) {
                return None;
            }
            let hashes = bytes[at + 1..].iter().take_while(|&&b| b == b'#').count();
            if bytes.get(at + 1 + hashes) != Some(&b'"') {
                return None;
            }
            let mut close = vec![b'"'];
            close.extend(std::iter::repeat_n(b'#', hashes));
            Some(find(at + 2 + hashes, &close))
        }
        (b'\'', Some(b'\\')) => Some(find(at + 2, b"'")),
        (b'\'', Some(lead)) => {
            let width = match lead {
                0xF0.. => 4,
                0xE0.. => 3,
                0xC0.. => 2,
                _ => 1,
            };
            (bytes.get(at + 1 + width) == Some(&b'\'')).then_some(at + 2 + width)
        }
        _ => None,
    }
}

/// `text` with every item a `#[cfg(test)]` line gates blanked out, its newlines kept so that
/// line numbers still name the source's: an inline test module, a `mod` a `#[path]` points at, a
/// test-only function, `impl`, `use`, `thread_local!` or statement. The item runs from the
/// attribute to the end of its first `{…}` block, or to its `;` when that comes first; braces
/// inside strings, raw strings, characters and comments are not counted.
fn without_test_items(text: &str) -> String {
    const GATE: &str = "#[cfg(test)]";
    let bytes = text.as_bytes();
    let mut out = bytes.to_vec();
    let mut from = 0;
    while let Some(found) = text[from..].find(GATE) {
        let at = from + found;
        let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
        if !text[line_start..at].trim().is_empty() {
            from = at + GATE.len();
            continue;
        }
        let (mut i, mut depth, mut end) = (at + GATE.len(), 0usize, bytes.len());
        while i < bytes.len() {
            if let Some(next) = skipped_from(bytes, i) {
                i = next;
                continue;
            }
            match bytes[i] {
                b'{' => depth += 1,
                b'}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        end = i + 1;
                        break;
                    }
                }
                b';' if depth == 0 => {
                    end = i + 1;
                    break;
                }
                _ => {}
            }
            i += 1;
        }
        for byte in &mut out[at..end] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
        from = end;
    }
    String::from_utf8(out).expect("only ASCII bytes were replaced, each by a space")
}

#[test]
fn test_items_are_blanked_and_the_code_around_them_kept() {
    let text = "fn raise() { Diagnostic::warning(DiagCode::A, \"}\") }\n\
                #[cfg(test)]\n\
                #[path = \"x_tests.rs\"]\n\
                mod x_tests;\n\
                #[cfg(test)]\n\
                fn helper<'a>(s: &'a str) -> char { let _ = r#\"{\"#; '{' }\n\
                fn after() { Diagnostic::warning(DiagCode::B, \"x\") }\n\
                fn body() {\n    #[cfg(test)]\n    count();\n    keep();\n}\n\
                #[cfg(test)]\n\
                mod tests {\n    // a } in a comment\n    fn t() { Diagnostic::warning(DiagCode::C, \"{\"); }\n}\n\
                fn last() {}\n";
    let kept = without_test_items(text);
    assert_eq!(kept.lines().count(), text.lines().count());
    let calls: Vec<_> = warning_calls(&kept).into_iter().flatten().collect();
    assert_eq!(calls, ["A", "B"]);
    for gone in ["x_tests", "helper", "count", "mod tests", "DiagCode::C"] {
        assert!(!kept.contains(gone), "{gone}:\n{kept}");
    }
    for kept_item in ["fn after()", "keep();", "fn last() {}"] {
        assert!(kept.contains(kept_item), "{kept_item}:\n{kept}");
    }
}

/// The code each `Diagnostic::warning(` call in `text` raises, as the variant name; a call whose
/// first argument is not a `DiagCode::` variant is returned as `Err` with its line.
fn warning_calls(text: &str) -> Vec<Result<String, usize>> {
    const CALL: &str = "Diagnostic::warning(";
    let mut calls = Vec::new();
    for (at, _) in text.match_indices(CALL) {
        let line = text[..at].lines().count();
        let argument = text[at + CALL.len()..].trim_start();
        let variant = argument
            .strip_prefix("DiagCode::")
            .map(|rest| {
                rest.chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect::<String>()
            })
            .filter(|name| !name.is_empty());
        calls.push(variant.ok_or(line));
    }
    calls
}

/// The lines of `text`, trimmed, that build a warning-severity diagnostic by hand:
/// `Severity::Warning` passed as an argument (`new(Severity::Warning, …)`) or set as a field.
fn hand_built_warnings(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for (at, _) in text.match_indices("Severity::Warning") {
        let before = text[..at].chars().next_back();
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue; // `DiagnosticSeverity::Warning` and other types.
        }
        let after = text[at + "Severity::Warning".len()..].trim_start();
        let field = text[..at].trim_end().ends_with("severity:");
        if after.starts_with(',') || field {
            let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
            let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
            lines.push(text[start..end].trim().to_owned());
        }
    }
    lines
}

/// `path` relative to the `crates` directory, `/`-separated on every host.
fn shown(path: &Path) -> String {
    let relative = path.strip_prefix(crates_dir()).unwrap_or(path);
    relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

#[test]
fn the_table_lists_exactly_the_codes_the_engine_raises_as_warnings() {
    let mut raised = BTreeSet::new();
    let mut unreadable = Vec::new();
    let mut hand_built = Vec::new();
    let mut test_only = BTreeSet::new();
    let files = engine_sources();
    assert!(files.len() > 100, "the engine's sources were found");
    for path in &files {
        let source = std::fs::read_to_string(path).expect("UTF-8 source");
        let text = without_test_items(&source);
        let shown = shown(path);
        // A raise in a `#[cfg(test)]` item is no raise site: a row kept only by one is stale.
        if warning_calls(&source).len() > warning_calls(&text).len() {
            test_only.insert(shown.clone());
        }
        for call in warning_calls(&text) {
            match call {
                Ok(variant) => {
                    raised.insert(variant);
                }
                Err(line) => unreadable.push(format!("{shown}:{line}")),
            }
        }
        for line in hand_built_warnings(&text) {
            hand_built.push(format!("{shown}: {line}"));
        }
    }
    assert_eq!(
        unreadable,
        Vec::<String>::new(),
        "a warning whose code this test cannot read: name the `DiagCode` at the call, or \
         extend the test"
    );
    // `oce-diag`'s own constructor is the one place a warning is built by hand.
    assert_eq!(
        hand_built,
        ["oce-diag/src/lib.rs: Self::new(Severity::Warning, code, message)"],
        "a warning built without `Diagnostic::warning`"
    );
    // The two inline test modules that raise warnings are left out of `raised` (each table row
    // has a raise site outside every test item, or the comparison below fails).
    assert!(
        test_only.contains("oce-api/src/error.rs") && test_only.contains("oce-diag/src/lib.rs"),
        "{test_only:?}"
    );
    let listed: BTreeSet<String> = ENGINE_WARNINGS
        .iter()
        .map(|(code, _)| format!("{code:?}"))
        .collect();
    assert_eq!(
        raised, listed,
        "every code the engine raises as a warning needs a row in `ENGINE_WARNINGS`, with the \
         severity of its finding (decision 14: an error, unless the warning is about a \
         configuration CDL admits)"
    );
}
