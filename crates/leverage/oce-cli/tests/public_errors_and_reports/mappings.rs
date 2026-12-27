//! No case of an error is dropped without a word: a `match` over an error of another crate either
//! names every case, or a row of the list says which cases take its last arm, or why any may.

use std::collections::{BTreeMap, BTreeSet};

use crate::audit::{Row, Verdict};
use crate::matches::Cases;
use crate::scan::{PublicType, Scan, Shape};

/// Where the list is, for the messages.
pub const LIST: &str = "crates/leverage/oce-cli/tests/fixtures/error_cases_of_a_last_arm.tsv";

/// The cases of `error` that the last arm of the `match` in `place` takes.
#[derive(Clone, Debug)]
pub struct Mapping {
    pub place: String,
    pub error: String,
    pub last_arm: LastArm,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LastArm {
    /// Any case, a new one too, for the reason in the note.
    Any,
    /// These cases. A new one has to be named or added here.
    Cases(BTreeSet<String>),
}

/// Read the list: `place`, `error`, `last arm` and `note`, with a tab between them, in the order
/// of the places. A line that starts with `#` is a comment.
pub fn mappings(text: &str) -> Vec<Mapping> {
    let lines = text.lines().filter(|line| !line.starts_with('#'));
    let mappings: Vec<Mapping> = lines
        .map(|line| {
            let mut parts = line.splitn(4, '\t');
            let mut next = || parts.next().unwrap_or_default().to_owned();
            let (place, error, last_arm, note) = (next(), next(), next(), next());
            let last_arm = if last_arm == "any" {
                LastArm::Any
            } else {
                LastArm::Cases(last_arm.split(", ").map(str::to_owned).collect())
            };
            Mapping {
                place,
                error,
                last_arm,
                note,
            }
        })
        .collect();
    for pair in mappings.windows(2) {
        let key = |row: &Mapping| (row.place.clone(), row.error.clone());
        assert!(
            key(&pair[0]) < key(&pair[1]),
            "{LIST}: `{}` belongs before `{}`",
            pair[1].place,
            pair[0].place
        );
    }
    mappings
}

/// Every problem of the matches in `scan` against `mappings`, one sentence each.
pub fn problems(scan: &Scan, list: &[Row], mappings: &[Mapping]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut used = BTreeSet::new();
    for ((place, path), (error, named)) in &named_by_place(scan, list) {
        let Shape::Enum(variants) = &error.shape else {
            continue;
        };
        let cases = variants.iter().map(|variant| variant.name.clone());
        let rest: BTreeSet<String> = cases.filter(|case| !named.contains(case)).collect();
        if rest.is_empty() {
            continue;
        }
        let row = mappings
            .iter()
            .position(|row| row.place == *place && row.error == *path);
        used.extend(row);
        problems.extend(problem(place, error, &rest, row.map(|i| &mappings[i])));
    }
    for (index, row) in mappings.iter().enumerate() {
        if !used.contains(&index) {
            problems.push(format!(
                "{LIST} has a row for `{}` and `{}`, but no `match` there leaves a case of it to \
                 its last arm: remove the row",
                row.place, row.error
            ));
        }
    }
    problems
}

/// Each place and each listed error that a `match` there takes apart, with the cases it names. Two
/// of one function count as one: the last arm of the first is often the second.
fn named_by_place<'s>(
    scan: &'s Scan,
    list: &[Row],
) -> BTreeMap<(String, String), (&'s PublicType, BTreeSet<String>)> {
    let mut places: BTreeMap<_, (&PublicType, BTreeSet<String>)> = BTreeMap::new();
    for found in &scan.matches {
        let mut record = |error: &'s PublicType, cases: &Cases| {
            let key = (found.place.clone(), error.path.clone());
            let (_, named) = places.entry(key).or_insert((error, BTreeSet::new()));
            let whole = cases.iter().filter(|(_, whole)| **whole);
            named.extend(whole.map(|(case, _)| case.clone()));
        };
        for (name, cases) in &found.cases {
            for error in errors(scan, list, &found.krate, name) {
                if cases.keys().all(|case| has(error, case)) {
                    record(error, cases);
                }
            }
        }
        for name in &found.globs {
            for error in errors(scan, list, &found.krate, name) {
                let mut cases = found.alone.clone();
                cases.retain(|case, _| has(error, case));
                if !cases.is_empty() {
                    record(error, &cases);
                }
            }
        }
    }
    places
}

/// Whether `error` is an enum with the case `case`.
fn has(error: &PublicType, case: &str) -> bool {
    match &error.shape {
        Shape::Enum(variants) => variants.iter().any(|variant| variant.name == case),
        Shape::Struct(_) => false,
    }
}

/// What is wrong with a `match` whose last arm takes the cases `rest` of `error`.
fn problem(
    place: &str,
    error: &PublicType,
    rest: &BTreeSet<String>,
    row: Option<&Mapping>,
) -> Option<String> {
    let names = |cases: &BTreeSet<String>| {
        let names: Vec<String> = cases.iter().map(|case| format!("`{case}`")).collect();
        names.join(", ")
    };
    let path = &error.path;
    let Some(row) = row else {
        return Some(format!(
            "the last arm of the `match` in `{place}` takes these cases of the error `{path}` \
             without a word: {}. Name them in the `match`, or add a row to {LIST} that lists them, \
             or `any` with the reason",
            names(rest)
        ));
    };
    match &row.last_arm {
        LastArm::Any if row.note.is_empty() => Some(format!(
            "{LIST}: the row for `{place}` and `{path}` says `any` and needs a reason"
        )),
        LastArm::Any => None,
        LastArm::Cases(listed) if listed == rest => None,
        LastArm::Cases(listed) => {
            let new: BTreeSet<_> = rest.difference(listed).cloned().collect();
            let gone: BTreeSet<_> = listed.difference(rest).cloned().collect();
            let mut parts = Vec::new();
            if !new.is_empty() {
                parts.push(format!(
                    "its last arm takes {} and no row says so: name the case in the `match`, or \
                     add it to the row in {LIST}",
                    names(&new)
                ));
            }
            if !gone.is_empty() {
                parts.push(format!(
                    "the row in {LIST} lists {}, which the last arm does not take: remove it",
                    names(&gone)
                ));
            }
            Some(format!(
                "the `match` in `{place}` over the error `{path}`: {}",
                parts.join("; ")
            ))
        }
    }
}

/// The listed errors of other crates that `name` can mean in `krate`.
fn errors<'s>(scan: &'s Scan, list: &[Row], krate: &str, name: &str) -> Vec<&'s PublicType> {
    let is_error = |found: &&PublicType| {
        let mut rows = list.iter().filter(|row| row.path == found.path);
        rows.any(|row| matches!(row.verdict, Verdict::Error | Verdict::ImplementerError))
    };
    let named = scan.named(krate, name).into_iter();
    named
        .filter(|found| found.krate != krate)
        .filter(is_error)
        .collect()
}
