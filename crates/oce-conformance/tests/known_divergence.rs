//! Evidence-policy tests for the private known-divergence register reader, the check that holds
//! a comparison file's registered rows to the register, and the read of an entry's evidence that
//! a comparison file holds to its tables.

use std::collections::BTreeSet;

#[path = "known_divergence/date.rs"]
mod date;
#[path = "known_divergence/producer_tests.rs"]
mod producer_tests;
#[path = "known_divergence/reader.rs"]
pub(crate) mod reader;
#[path = "known_divergence/repository.rs"]
mod repository;
#[path = "known_divergence/repository_tests.rs"]
mod repository_tests;
#[path = "known_divergence/schema_tests.rs"]
mod schema_tests;
#[path = "known_divergence/semantic_tests.rs"]
mod semantic_tests;
#[path = "known_divergence/test_data.rs"]
mod test_data;

use reader::{State, read_register};

/// The committed register, read by [`assert_rows_name_exactly_the_open_entries_compared_in`].
const REGISTER: &[u8] = include_bytes!("fixtures/known_divergence/register.json");

/// Holds one comparison file's registered rows to the register. `here` is the file's path from
/// the repository root, the register's `comparison_reference`, and `named` every id the file's
/// rows name.
///
/// Every named id must be an open entry whose comparison is `here`, and every open entry whose
/// comparison is `here` must be named. So a change that marks an entry resolved and keeps its
/// rows fails, and so does one that drops the rows and leaves the entry open.
///
/// # Panics
///
/// If the register does not validate, a named id is not registered, is not open or is compared
/// in another file, or an open entry compared in `here` is not named.
pub(crate) fn assert_rows_name_exactly_the_open_entries_compared_in(
    here: &str,
    named: &BTreeSet<&str>,
) {
    let register = read_register(REGISTER).expect("the register validates");
    for id in named {
        let entry = register
            .entries
            .iter()
            .find(|entry| entry.id == *id)
            .unwrap_or_else(|| panic!("{id} is registered"));
        assert_eq!(entry.state, State::Open, "{id} is open while rows name it");
        assert_eq!(
            entry.comparison_reference, here,
            "{id} is compared in {here}"
        );
    }
    let open_here: BTreeSet<&str> = register
        .entries
        .iter()
        .filter(|entry| entry.state == State::Open && entry.comparison_reference == here)
        .map(|entry| entry.id.as_str())
        .collect();
    assert_eq!(
        *named, open_here,
        "every open entry compared in {here} has rows"
    );
}

/// The state of the registered entry `id` and its evidence as `(path, sha256)` pairs in the
/// register's order, for a comparison file to hold against the tables it reads.
///
/// # Panics
///
/// If the register does not validate or `id` is not registered.
pub(crate) fn registered_evidence(id: &str) -> (State, Vec<(String, String)>) {
    let register = read_register(REGISTER).expect("the register validates");
    let entry = register
        .entries
        .iter()
        .find(|entry| entry.id == id)
        .unwrap_or_else(|| panic!("{id} is registered"));
    let evidence = entry
        .evidence
        .iter()
        .map(|evidence| (evidence.path.clone(), evidence.sha256.clone()))
        .collect();
    (entry.state, evidence)
}
