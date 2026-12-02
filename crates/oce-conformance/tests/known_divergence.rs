//! Evidence-policy tests for the private known-divergence register reader.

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
