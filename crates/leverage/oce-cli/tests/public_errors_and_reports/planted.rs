//! The rules on small sources that break them, so that each is known to say something.

use crate::audit::{problems, rows};
use crate::mappings::{self, mappings};
use crate::scan::Scan;

/// Read crates from `(path, text)`; the crate of `crates/plant/src/lib.rs` is `plant`.
fn scan(files: &[(&str, &str)]) -> Scan {
    let read = |path: &str| {
        let found = files.iter().find(|(name, _)| *name == path);
        found.map(|(_, text)| (*text).to_owned())
    };
    let mut scan = Scan::default();
    for (path, _) in files {
        if let Some(src) = path.strip_suffix("/lib.rs") {
            let krate = src.trim_start_matches("crates/").trim_end_matches("/src");
            scan.read_crate(krate, src, &read);
        }
    }
    scan
}

/// The problems of the one file `source` in the crate `plant` against the rows `list`.
fn found(source: &str, list: &str) -> Vec<String> {
    problems(&scan(&[("crates/plant/src/lib.rs", source)]), &rows(list))
}

/// Assert that there is one problem, and that it holds each of `parts`.
#[track_caller]
fn assert_one(problems: &[String], parts: &[&str]) {
    assert_eq!(problems.len(), 1, "{problems:#?}");
    for part in parts {
        assert!(
            problems[0].contains(part),
            "{part:?} is not in {:?}",
            problems[0]
        );
    }
}

const PUMP_ERROR: &str = r#"
    /// Why the pump did not start.
    #[derive(Debug, thiserror::Error)]
    #[non_exhaustive]
    pub enum PumpError {
        /// No power.
        #[error("no power")]
        NoPower,
        /// Too hot.
        ///
        /// A long text about it, with `#[non_exhaustive]` in words.
        #[error("too hot: {celsius}")]
        MARK
        #[doc(alias = "heat")]
        /// More text.
        TooHot {
            /// The temperature.
            celsius: f64,
        },
    }
"#;

#[test]
fn a_variant_with_fields_needs_the_attribute_wherever_it_stands() {
    let marked = PUMP_ERROR.replace("MARK", "#[non_exhaustive]");
    assert_eq!(found(&marked, "plant::PumpError\terror\t"), [""; 0]);

    let unmarked = PUMP_ERROR.replace("MARK", "");
    assert_one(
        &found(&unmarked, "plant::PumpError\terror\t"),
        &[
            "the variant `TooHot` of the error `plant::PumpError` has fields",
            "add `#[non_exhaustive]` above the variant",
        ],
    );
}

#[test]
fn a_new_error_enum_needs_a_row_and_the_attribute() {
    let marked = PUMP_ERROR.replace("MARK", "#[non_exhaustive]");
    assert_one(
        &found(&marked, ""),
        &[
            "`plant::PumpError` is not in crates/leverage/oce-cli/tests/fixtures/",
            "it implements `Error`",
            "Add a row that says `error`, `report`, or `neither` with the reason",
        ],
    );

    let bare = "pub enum PumpError { NoPower }";
    assert_one(
        &found(bare, "plant::PumpError\terror\t"),
        &["add `#[non_exhaustive]` above `pub enum PumpError`"],
    );
}

#[test]
fn an_error_is_found_by_the_call_that_returns_it_and_by_the_error_that_shows_it() {
    let returned = "
        type Result<T> = std::result::Result<T, Trip>;
        pub enum Trip { Low }
        pub struct Pump;
        impl Pump { pub fn start(&self) -> Result<()> { Ok(()) } }
    ";
    assert_one(
        &found(returned, ""),
        &["`plant::Trip`", "`Pump::start` returns it as an error"],
    );

    let shown = "
        #[non_exhaustive]
        pub enum PumpError { #[non_exhaustive] Trip(Cause) }
        pub enum Cause { Low }
    ";
    assert_one(
        &found(shown, "plant::PumpError\terror\t"),
        &["`plant::Cause`", "the error `plant::PumpError` shows it"],
    );
}

#[test]
fn an_error_struct_needs_the_attribute_for_its_public_fields_alone() {
    let public = "pub struct Refused { pub row: usize }";
    assert_one(
        &found(public, "plant::Refused\terror\t"),
        &["has public fields", "above `pub struct Refused`"],
    );
    let private = "pub struct Refused { row: usize }";
    assert_eq!(found(private, "plant::Refused\terror\t"), [""; 0]);
}

#[test]
fn a_new_report_needs_a_row_and_words_that_say_what_it_can_hold() {
    let report = "MARK pub struct StartReport { pub warnings: Vec<String> }";
    let row = "plant::StartReport\treport\t";
    assert_one(
        &found(&report.replace("MARK", ""), ""),
        &["`plant::StartReport` is not in", "can hold warnings"],
    );
    assert_one(
        &found(&report.replace("MARK", ""), row),
        &[
            "a host that drops the report `plant::StartReport`",
            "add `#[must_use = ",
        ],
    );
    assert_one(
        &found(&report.replace("MARK", "#[must_use]"), row),
        &[
            "has to say in words what the report can hold",
            "it says \"\"",
        ],
    );
    let marked = report.replace("MARK", "#[must_use = \"it can hold warnings: read them\"]");
    assert_eq!(found(&marked, row), [""; 0]);
}

#[test]
fn a_type_that_holds_a_report_is_asked_about_too() {
    let source = "
        #[must_use = \"it can hold warnings\"]
        pub struct StartReport { pub warnings: Vec<String> }
        pub struct Started { pub how: StartReport }
    ";
    assert_one(
        &found(source, "plant::StartReport\treport\t"),
        &[
            "`plant::Started`",
            "its `how` holds the report `plant::StartReport`",
        ],
    );
}

#[test]
fn a_struct_that_holds_an_error_is_asked_about_too() {
    let source = "
        #[non_exhaustive]
        pub enum PumpError { NoPower }
        pub struct Summary { pub serial: u32, pub refusal: Option<PumpError> }
    ";
    let row = "plant::PumpError\terror\t";
    assert_one(
        &found(source, row),
        &[
            "`plant::Summary` is not in",
            "its `refusal` holds the error `plant::PumpError`",
        ],
    );
    assert_one(
        &found(source, &format!("{row}\nplant::Summary\treport\t")),
        &["a host that drops the report `plant::Summary`"],
    );
    // The error of a call is no part of the type, and the error of another crate is not this one.
    let calls = "
        #[non_exhaustive]
        pub enum PumpError { NoPower }
        pub struct Pump { pub log: other::PumpError }
        impl Pump { pub fn start(&self) -> Result<u8, PumpError> { Ok(1) } }
    ";
    assert_eq!(found(calls, row), [""; 0]);
}

#[test]
fn a_private_module_behind_a_new_name_is_read() {
    let files = [
        (
            "crates/plant/src/lib.rs",
            "mod inner; pub use inner::deep::Bad as PumpError;",
        ),
        ("crates/plant/src/inner/mod.rs", "pub(crate) mod deep;"),
        (
            "crates/plant/src/inner/deep.rs",
            "#[non_exhaustive] pub enum Bad { Hot(f64) } impl std::error::Error for Bad {}",
        ),
    ];
    assert_one(
        &problems(&scan(&files), &rows("plant::inner::deep::Bad\terror\t")),
        &["the variant `Hot` of the error `plant::inner::deep::Bad`"],
    );
}

#[test]
fn an_error_that_a_macro_declares_is_read() {
    let source = "
        macro_rules! refusals { ($($name:ident),*) => {
            #[non_exhaustive]
            pub enum Refusal { $(#[doc = \"x\"] $name,)* Wrapped { inner: u8 } }
            impl std::error::Error for Refusal {}
        } }
        refusals!(One, Two);
    ";
    assert_one(
        &found(source, "plant::Refusal\terror\t"),
        &["the variant `Wrapped` of the error `plant::Refusal`"],
    );
    assert_one(&found(source, ""), &["`plant::Refusal` is not in"]);
}

#[test]
fn code_that_no_host_sees_is_left_out() {
    let source = "
        #[cfg(test)] mod tests { pub enum FakeError { A(u8) } }
        pub(crate) enum InnerError { A(u8) }
        enum OwnError { A(u8) }
    ";
    assert_eq!(found(source, ""), [""; 0]);
}

#[test]
fn the_list_holds_no_row_without_a_type_or_a_reason() {
    assert_one(
        &found("", "plant::Gone\terror\t"),
        &["no public type has that path"],
    );
    let source = "pub struct Receipt;";
    assert_one(
        &found(source, "plant::Receipt\tneither\t"),
        &["needs a reason"],
    );
    let error = "pub struct Trip; impl std::error::Error for Trip {}";
    assert_one(
        &found(error, "plant::Trip\tneither\ta reason"),
        &["has to say `error`"],
    );
}

#[test]
fn an_error_that_a_host_returns_stays_one_that_it_can_build() {
    let source = "
        #[non_exhaustive]
        pub enum StoreError { MARK Full(u8) }
        pub trait Store { fn put(&self) -> Result<(), StoreError>; }
    ";
    let open = source.replace("MARK", "");
    let closed = source.replace("MARK", "#[non_exhaustive]");
    assert_eq!(
        found(&open, "plant::StoreError\timplementer-error\t"),
        [""; 0]
    );
    assert_one(
        &found(&closed, "plant::StoreError\timplementer-error\t"),
        &[
            "can not build it",
            "remove `#[non_exhaustive]` from the variant",
        ],
    );
    assert_one(
        &found(&closed, "plant::StoreError\terror\t"),
        &["`Store::put`", "has to say `implementer-error`"],
    );
}

/// `plant::PumpError` and a function of the crate `host` that maps it.
fn mapped(arms: &str, list: &str) -> Vec<String> {
    mapped_under("use plant::PumpError as Refused;", "", arms, list)
}

/// The same with the imports of the file and of the function. The crate `host` has an error of the
/// same name, and the crate `facade` hands the one of `plant` on beside one of its own.
fn mapped_under(imports: &str, inner: &str, arms: &str, list: &str) -> Vec<String> {
    let host = format!(
        "{imports}
         mod own {{ #[non_exhaustive] pub enum PumpError {{ NoPower }} }}
         pub struct Log;
         impl Log {{ fn code(error: &Any) -> u8 {{ {inner} match error {{ {arms} }} }} }}"
    );
    let files = [
        (
            "crates/plant/src/lib.rs",
            "#[non_exhaustive]
             pub enum PumpError { NoPower, #[non_exhaustive] Hot(f64), #[non_exhaustive] Dry(f64) }",
        ),
        (
            "crates/facade/src/lib.rs",
            "pub use plant::PumpError as Refusal;
             pub mod own { #[non_exhaustive] pub enum Refusal { NoPower } }",
        ),
        ("crates/host/src/lib.rs", host.as_str()),
    ];
    let rows = rows(
        "facade::own::Refusal\terror\t\nhost::own::PumpError\terror\t\nplant::PumpError\terror\t",
    );
    mappings::problems(&scan(&files), &rows, &mappings(list))
}

const PLACE: &str = "crates/host/src/lib.rs::Log::code\tplant::PumpError";

#[test]
fn a_case_that_the_last_arm_takes_is_named_in_the_match_or_in_the_list() {
    let all = "Refused::NoPower => 1, Refused::Hot { .. } | Refused::Dry { .. } => 2, _ => 0";
    assert_eq!(mapped(all, ""), [""; 0]);

    let one = "Refused::NoPower => 1, _ => 0";
    assert_one(
        &mapped(one, ""),
        &[
            "`crates/host/src/lib.rs::Log::code`",
            "of the error `plant::PumpError` without a word: `Dry`, `Hot`",
        ],
    );
    assert_eq!(mapped(one, &format!("{PLACE}\tDry, Hot\t")), [""; 0]);
    assert_one(
        &mapped(one, &format!("{PLACE}\tHot\t")),
        &["its last arm takes `Dry` and no row says so"],
    );
    assert_one(
        &mapped(one, &format!("{PLACE}\tDry, Hot, Wet\t")),
        &["lists `Wet`, which the last arm does not take"],
    );
}

#[test]
fn a_name_means_the_error_of_the_crate_that_it_comes_from() {
    for (imports, inner, arm) in [
        ("use plant::PumpError;", "", "PumpError::NoPower"),
        (
            "use plant::PumpError as Refused;",
            "use Refused as R;",
            "R::NoPower",
        ),
        (
            "use plant::{self as p, Other};",
            "",
            "p::PumpError::NoPower",
        ),
        ("use facade::Refusal;", "", "Refusal::NoPower"),
        ("", "", "facade::Refusal::NoPower"),
        ("", "use plant::PumpError::NoPower;", "NoPower"),
        ("", "use plant::PumpError::*;", "NoPower"),
    ] {
        assert_one(
            &mapped_under(imports, inner, &format!("{arm} => 1, _ => 0"), ""),
            &["of the error `plant::PumpError` without a word: `Dry`, `Hot`"],
        );
    }
    // The error of the crate itself: the compiler holds it to every case.
    let own = "PumpError::NoPower => 1, _ => 0";
    assert_eq!(mapped_under("use own::PumpError;", "", own, ""), [""; 0]);
}

#[test]
fn a_case_behind_an_if_or_a_value_is_not_handled() {
    let both = "Refused::NoPower => 1, Refused::Dry { .. } => 2";
    for arm in [
        "Refused::Hot { 0: celsius, .. } if *celsius > 90.0 => 3",
        "Refused::Hot { 0: 90.0, .. } => 3",
        "Refused::Hot { 0: Some(limit), .. } => 3",
    ] {
        assert_one(
            &mapped(&format!("{both}, {arm}, _ => 0"), ""),
            &["without a word: `Hot`"],
        );
        let rest = "Refused::Hot { 0: celsius, .. } => 4";
        assert_eq!(
            mapped(&format!("{both}, {arm}, {rest}, _ => 0"), ""),
            [""; 0]
        );
    }
    // No case at all is handled here.
    assert_one(
        &mapped("Refused::Hot { .. } if late => 3, _ => 0", ""),
        &["without a word: `Dry`, `Hot`, `NoPower`"],
    );
}

#[test]
fn a_last_arm_for_any_case_needs_a_reason_and_a_row_needs_its_match() {
    let one = "Refused::NoPower => 1, _ => 0";
    assert_eq!(
        mapped(one, &format!("{PLACE}\tany\tit shows the text")),
        [""; 0]
    );
    assert_one(
        &mapped(one, &format!("{PLACE}\tany\t")),
        &["needs a reason"],
    );
    let all = "Refused::NoPower | Refused::Hot { .. } | Refused::Dry { .. } => 2, _ => 0";
    assert_one(
        &mapped(all, &format!("{PLACE}\tany\tit shows the text")),
        &["remove the row"],
    );
}
