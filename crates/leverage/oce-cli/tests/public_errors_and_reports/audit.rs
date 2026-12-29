//! The rules that the list and the attributes have to meet, each problem in words that say what
//! to add.

use std::collections::{BTreeMap, BTreeSet};

use crate::scan::{PublicType, Scan, Shape, last};

/// Where the list is, for the messages.
pub const LIST: &str = "crates/leverage/oce-cli/tests/fixtures/public_errors_and_reports.tsv";

/// What every report's `#[must_use]` says in words, before it names what (warnings, failures) and
/// where a host reads it.
pub const CAN_HOLD: &str = "can hold";

/// What a type is, as its row says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// It says why a call failed, or is a part of a type that does.
    Error,
    /// An error that an implementation of a public trait returns, so code outside the crate has to
    /// be able to build it.
    ImplementerError,
    /// It says how a call went that did not fail, and can hold warnings.
    Report,
    /// A report whose `findings` can hold an error too: the one that the note says.
    ReportWithErrors,
    /// Neither, for the reason in the note.
    Neither,
}

/// One row of the list.
#[derive(Clone, Debug)]
pub struct Row {
    pub path: String,
    pub verdict: Verdict,
    pub note: String,
}

/// Read the list: `type`, `verdict` and `note`, with a tab between them, in the order of the
/// types. A line that starts with `#` is a comment.
pub fn rows(text: &str) -> Vec<Row> {
    let lines = text.lines().filter(|line| !line.starts_with('#'));
    let rows: Vec<Row> = lines
        .map(|line| {
            let mut parts = line.splitn(3, '\t');
            let mut next = || parts.next().unwrap_or_default().to_owned();
            let (path, verdict, note) = (next(), next(), next());
            let verdict = match verdict.as_str() {
                "error" => Verdict::Error,
                "implementer-error" => Verdict::ImplementerError,
                "report" => Verdict::Report,
                "report-with-errors" => Verdict::ReportWithErrors,
                "neither" => Verdict::Neither,
                other => panic!("{LIST}: `{path}` has the unknown verdict `{other}`"),
            };
            Row {
                path,
                verdict,
                note,
            }
        })
        .collect();
    for pair in rows.windows(2) {
        let (first, second) = (&pair[0].path, &pair[1].path);
        assert!(
            first < second,
            "{LIST}: `{second}` belongs before `{first}`"
        );
    }
    rows
}

/// Every problem of `scan` against `list`, one sentence each.
pub fn problems(scan: &Scan, list: &[Row]) -> Vec<String> {
    let listed: BTreeMap<&str, &Row> = list.iter().map(|row| (row.path.as_str(), row)).collect();
    let known: BTreeSet<&str> = scan.types.iter().map(|t| t.path.as_str()).collect();
    let mut problems = Vec::new();
    for row in list {
        if !known.contains(row.path.as_str()) {
            problems.push(format!(
                "`{}` is in {LIST}, but no public type has that path: correct or remove the row",
                row.path
            ));
        }
    }
    let mut held = held_by_listed(scan, &listed);
    for found in &scan.types {
        let Some(row) = listed.get(found.path.as_str()) else {
            let mut reasons = signals(scan, found);
            reasons.extend(held.remove(&found.path).unwrap_or_default());
            if !reasons.is_empty() {
                problems.push(format!(
                    "`{}` is not in {LIST}, and it can be an error or a report: {}. Add a row \
                     that says `error`, `report`, or `neither` with the reason",
                    found.path,
                    reasons.join("; ")
                ));
            }
            continue;
        };
        if matches!(row.verdict, Verdict::Error | Verdict::ImplementerError) {
            name_problems(found, &mut problems);
        }
        match row.verdict {
            Verdict::Error => {
                error_problems(found, &mut problems);
                if let Some(site) = sites(scan, &scan.returned_by_implementers, found).first() {
                    problems.push(format!(
                        "code outside the crate implements `{site}` and has to build its error \
                         `{}`: its row in {LIST} has to say `implementer-error`",
                        found.path
                    ));
                }
            }
            Verdict::ImplementerError => implementer_problems(scan, found, &mut problems),
            Verdict::Report => {
                report_problems(found, &mut problems);
                if has_member(found, "findings") {
                    problems.push(format!(
                        "the list `findings` of the report `{}` can hold only warnings, as its row \
                         in {LIST} says: call it `warnings`, or let the row say \
                         `report-with-errors` and which error",
                        found.path
                    ));
                }
            }
            Verdict::ReportWithErrors => {
                report_problems(found, &mut problems);
                error_list_problems(found, row, &mut problems);
            }
            Verdict::Neither => {
                if row.note.is_empty() {
                    problems.push(format!("{LIST}: `{}` needs a reason", found.path));
                }
                if is_an_error(scan, found) {
                    problems.push(format!(
                        "`{}` implements `Error`, so its row in {LIST} has to say `error`",
                        found.path
                    ));
                }
            }
        }
    }
    problems
}

/// Why an unlisted type can be an error or a report, from the type itself and the calls that
/// return it. A type may be neither: its row then says why.
fn signals(scan: &Scan, found: &PublicType) -> Vec<String> {
    let mut reasons = Vec::new();
    if is_an_error(scan, found) {
        reasons.push("it implements `Error`".to_owned());
    }
    if let Some(site) = sites(scan, &scan.returned_as_error, found).first() {
        reasons.push(format!("`{site}` returns it as an error"));
    }
    for word in ["Error", "Fault", "Refusal", "Failure", "Report", "Receipt"] {
        if found.name.contains(word) {
            reasons.push(format!("its name says `{word}`"));
        }
    }
    if matches!(found.shape, Shape::Struct(_)) {
        for member in &found.members {
            let by_name = [
                "warnings",
                "findings",
                "diagnostics",
                "refusals",
                "failures",
            ];
            let by_type = |path: &String| {
                let name = last(path);
                name.contains("Finding") || name.contains("Warning") || name == "Diagnostic"
            };
            if by_name.contains(&member.name.as_str()) || member.types.iter().any(by_type) {
                reasons.push(format!("its `{}` can hold warnings", member.name));
            }
        }
    }
    reasons
}

/// Why each type is a part of a listed error, or holds a listed error or report. A struct with an
/// error in it can say that something went wrong although the call did not fail.
fn held_by_listed(scan: &Scan, listed: &BTreeMap<&str, &Row>) -> BTreeMap<String, Vec<String>> {
    let verdict = |found: &PublicType| listed.get(found.path.as_str()).map(|row| row.verdict);
    let mut held: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for holder in &scan.types {
        for member in &holder.members {
            for part in member
                .types
                .iter()
                .flat_map(|n| scan.named(&holder.krate, n))
            {
                let (path, reason) = match (verdict(holder), verdict(part)) {
                    (Some(Verdict::Error | Verdict::ImplementerError), None) => (
                        &part.path,
                        format!("the error `{}` shows it in `{}`", holder.path, member.name),
                    ),
                    (None, Some(of)) if matches!(holder.shape, Shape::Struct(_)) => {
                        let what = match of {
                            Verdict::Error | Verdict::ImplementerError => "error",
                            Verdict::Report | Verdict::ReportWithErrors => "report",
                            Verdict::Neither => continue,
                        };
                        (
                            &holder.path,
                            format!("its `{}` holds the {what} `{}`", member.name, part.path),
                        )
                    }
                    _ => continue,
                };
                let reasons = held.entry(path.clone()).or_default();
                if !reasons.contains(&reason) {
                    reasons.push(reason);
                }
            }
        }
    }
    held
}

fn is_an_error(scan: &Scan, found: &PublicType) -> bool {
    let key = (found.krate.clone(), found.name.clone());
    found.derives_error || scan.error_impls.contains(&key)
}

/// The calls of `table` that return `found`, in its own crate and in every other.
fn sites(
    scan: &Scan,
    table: &BTreeMap<(String, String), BTreeSet<String>>,
    found: &PublicType,
) -> Vec<String> {
    let mut sites = Vec::new();
    for ((krate, name), calls) in table {
        let named = scan.named(krate, name);
        if named.iter().any(|named| named.path == found.path) {
            sites.extend(calls.iter().cloned());
        }
    }
    sites
}

/// A host takes a field without a name by its number, and that number breaks when a field comes
/// before it.
fn name_problems(found: &PublicType, problems: &mut Vec<String>) {
    let path = &found.path;
    let advice = "give it the name that other errors use for the same meaning, such as `path`, or \
                  `source` for an error that the case only wraps";
    match &found.shape {
        Shape::Enum(variants) => {
            for variant in variants.iter().filter(|variant| variant.unnamed) {
                problems.push(format!(
                    "the variant `{}` of the error `{path}` has a field without a name: {advice}",
                    variant.name
                ));
            }
        }
        Shape::Struct(fields) => {
            for number in fields.iter().filter(|name| name.parse::<usize>().is_ok()) {
                problems.push(format!(
                    "the public field {number} of the error `{path}` has no name: {advice}"
                ));
            }
        }
    }
}

fn error_problems(found: &PublicType, problems: &mut Vec<String>) {
    let path = &found.path;
    match &found.shape {
        Shape::Enum(variants) => {
            if !found.non_exhaustive {
                problems.push(format!(
                    "the error `{path}` can not get another case without breaking a host: add \
                     `#[non_exhaustive]` above `pub enum {}`",
                    found.name
                ));
            }
            for variant in variants
                .iter()
                .filter(|v| v.has_fields && !v.non_exhaustive)
            {
                problems.push(format!(
                    "the variant `{}` of the error `{path}` has fields and can not get another \
                     one without breaking a host: add `#[non_exhaustive]` above the variant",
                    variant.name
                ));
            }
        }
        Shape::Struct(fields) => {
            if !fields.is_empty() && !found.non_exhaustive {
                problems.push(format!(
                    "the error `{path}` has public fields and can not get another one without \
                     breaking a host: add `#[non_exhaustive]` above `pub struct {}`",
                    found.name
                ));
            }
        }
    }
}

fn implementer_problems(scan: &Scan, found: &PublicType, problems: &mut Vec<String>) {
    let path = &found.path;
    if sites(scan, &scan.returned_by_implementers, found).is_empty() {
        problems.push(format!(
            "`{path}` is listed as an `implementer-error`, but no method of a public trait \
             returns it: its row in {LIST} has to say `error`"
        ));
    }
    if !found.non_exhaustive {
        problems.push(format!(
            "the error `{path}` can not get another case without breaking a host: add \
             `#[non_exhaustive]` above the type"
        ));
    }
    if let Shape::Enum(variants) = &found.shape {
        for variant in variants.iter().filter(|v| v.has_fields && v.non_exhaustive) {
            problems.push(format!(
                "code outside the crate returns the variant `{}` of `{path}` and can not build it: \
                 remove `#[non_exhaustive]` from the variant",
                variant.name
            ));
        }
    }
}

/// Whether a host can read `name` from the type, as a field or by a method.
fn has_member(found: &PublicType, name: &str) -> bool {
    found.members.iter().any(|member| member.name == name)
}

/// What a report that can hold an error needs beside the rules of every report.
fn error_list_problems(found: &PublicType, row: &Row, problems: &mut Vec<String>) {
    let path = &found.path;
    if row.note.is_empty() {
        problems.push(format!(
            "{LIST}: `{path}` needs the error that its list can hold"
        ));
    }
    if has_member(found, "warnings") || !has_member(found, "findings") {
        problems.push(format!(
            "the list of the report `{path}` can hold an error, as its row in {LIST} says: call it \
             `findings`"
        ));
    }
    let says_error = |text: &String| text.contains("error");
    if found
        .must_use
        .as_ref()
        .is_some_and(|text| !says_error(text))
    {
        problems.push(format!(
            "the `#[must_use]` of the report `{path}` has to say that it {CAN_HOLD} an error"
        ));
    }
}

fn report_problems(found: &PublicType, problems: &mut Vec<String>) {
    let path = &found.path;
    if matches!(&found.shape, Shape::Struct(fields) if !fields.is_empty()) && !found.non_exhaustive
    {
        problems.push(format!(
            "the report `{path}` has public fields and can not get another one without breaking a \
             host: add `#[non_exhaustive]` above `pub struct {}`",
            found.name
        ));
    }
    match &found.must_use {
        None => problems.push(format!(
            "a host that drops the report `{path}` does not hear about it: add \
             `#[must_use = \"the report {CAN_HOLD} warnings about ...: read `...`\"]` above the type"
        )),
        Some(text) if !text.contains(CAN_HOLD) => problems.push(format!(
            "the `#[must_use]` of the report `{path}` has to say in words what the report {CAN_HOLD} \
             (\"the report {CAN_HOLD} warnings about ...: read `...`\"); it says {text:?}"
        )),
        Some(_) => {}
    }
}
