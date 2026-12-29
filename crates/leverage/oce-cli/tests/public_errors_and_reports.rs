//! Every public error can grow without breaking a host, each field of its cases has a name (issue
//! #1387), and a host that drops a report hears about it from the compiler (issue #1379).
//!
//! `tests/fixtures/public_errors_and_reports.tsv` lists every public type of the published crates
//! and of the crates above the facade that is an error or a report, or that looks like one and is
//! neither. The test here reads the sources of those crates and fails when
//!
//! - a type that looks like an error or a report is not in the list;
//! - an error enum, or a variant of one with fields, has no `#[non_exhaustive]`, or an error struct
//!   with public fields has none;
//! - a field of an error has no name, so that a host takes it by its number;
//! - a report has no `#[must_use]` that says what it can hold, or has public fields and no
//!   `#[non_exhaustive]`;
//! - a report calls its list `findings` although it can hold only warnings, or `warnings` although it
//!   can hold an error (issue #1426). The row says which it is: `report`, or `report-with-errors` and
//!   the error;
//! - a row names a type that is gone.
//!
//! `tests/fixtures/error_cases_of_a_last_arm.tsv` lists each `match` over an error of another crate
//! whose last arm takes a case that no other arm names. A new case of that error then fails the test
//! until the `match` names it or its row does. An arm with an `if`, or with a value for one of the
//! fields, does not handle its case.
//!
//! Each message says what to add. The test is in this crate because a change to the engine and a
//! change to a crate above the facade both run this crate's tests.
//!
//! # What it does not see
//!
//! It reads sources and is no compiler:
//!
//! - the arms of a macro (`matches!`), a `match` inside the arguments of a macro, and `if let` and
//!   `let else`, which have no arm for each case. A place that decides something about an error is a
//!   `match`;
//! - which `match` of a function takes a case: two over the same error count as one, because the last
//!   arm of the first is often the second;
//! - where a case stands in a pattern: `Ok(E::A)` beside `Err(E::B)` counts as a `match` that names
//!   both, although each side leaves the other case to the last arm;
//! - an error behind a type alias, and one that a `use ...::*` of a module brings in when the crate
//!   has a type of the same name;
//! - which enum a case below two `use Enum::*` belongs to: it counts for each that has the case;
//! - a report that is an enum, unless its name says so: what the cases of an enum hold is read for a
//!   listed error alone;
//! - whether a list can hold an error: the row says so, and the test holds the name to the row. A list
//!   with a name other than `warnings` and `findings`, such as `diagnostics`, is not held to it;
//! - a call that returns its findings as a bare list or a bare `Option`: only a type can say
//!   `#[must_use]` for each call that returns it.

#[path = "public_errors_and_reports/audit.rs"]
mod audit;
#[path = "public_errors_and_reports/imports.rs"]
mod imports;
#[path = "public_errors_and_reports/macros.rs"]
mod macros;
#[path = "public_errors_and_reports/mappings.rs"]
mod mappings;
#[path = "public_errors_and_reports/matches.rs"]
mod matches;
#[path = "public_errors_and_reports/planted.rs"]
mod planted;
#[path = "public_errors_and_reports/scan.rs"]
mod scan;

use std::path::Path;

use audit::{problems, rows};
use mappings::mappings;
use scan::Scan;

const LISTED: &str = include_str!("fixtures/public_errors_and_reports.tsv");
const LAST_ARMS: &str = include_str!("fixtures/error_cases_of_a_last_arm.tsv");

/// The repository root, from the crate directory.
fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

fn read(path: &str) -> Option<String> {
    std::fs::read_to_string(root().join(path)).ok()
}

/// The published crates and the crates above the facade, as `(name, directory)`. A crate in
/// `crates/` with `publish = false` (the conformance harness, the golden switch) has no host.
fn crates() -> Vec<(String, String)> {
    let mut found = Vec::new();
    for parent in ["crates", "crates/leverage"] {
        for entry in std::fs::read_dir(root().join(parent)).expect("a directory of crates") {
            let name = entry.expect("an entry").file_name();
            let name = name.to_str().expect("a crate name").to_owned();
            let directory = format!("{parent}/{name}");
            let Some(manifest) = read(&format!("{directory}/Cargo.toml")) else {
                continue;
            };
            let private = manifest
                .lines()
                .any(|line| line.trim() == "publish = false");
            let library = read(&format!("{directory}/src/lib.rs")).is_some();
            if library && (parent == "crates/leverage" || !private) {
                found.push((name, directory));
            }
        }
    }
    found.sort();
    found
}

fn workspace() -> Scan {
    let mut scan = Scan::default();
    for (name, directory) in crates() {
        scan.read_crate(&name, &format!("{directory}/src"), &read);
    }
    scan
}

#[test]
fn every_public_error_can_grow_and_every_report_asks_to_be_read() {
    let problems = problems(&workspace(), &rows(LISTED));
    assert!(problems.is_empty(), "\n- {}\n", problems.join("\n- "));
}

/// `ENGINE_REFUSAL_CLASSES` is a list and no `match`, so it is held to the variants by their names.
#[test]
fn every_engine_refusal_has_its_class_in_the_list() {
    let scan = workspace();
    let refusal = scan.named("oce-replay", "EngineRefusal");
    let [refusal] = refusal.as_slice() else {
        panic!("one `EngineRefusal`, got {refusal:?}");
    };
    let scan::Shape::Enum(variants) = &refusal.shape else {
        panic!("`EngineRefusal` is an enum");
    };
    let classes: Vec<String> = variants.iter().map(|v| kebab(&v.name)).collect();
    assert_eq!(classes, oce_verify::ENGINE_REFUSAL_CLASSES);
}

/// `InputNonFinite` as `input-non-finite`.
fn kebab(name: &str) -> String {
    let mut text = String::new();
    for letter in name.chars() {
        if letter.is_uppercase() && !text.is_empty() {
            text.push('-');
        }
        text.extend(letter.to_lowercase());
    }
    text
}

#[test]
fn no_mapping_of_an_error_drops_a_case_without_a_word() {
    let problems = mappings::problems(&workspace(), &rows(LISTED), &mappings(LAST_ARMS));
    assert!(problems.is_empty(), "\n- {}\n", problems.join("\n- "));
}
