//! All source roots in catalog order, including the three matrix-shaped tables.
use super::{GeneratedVocabulary, VocabError, Vocabulary, curated, generated};
use crate::expected_error::expected;

// A missing or swapped source first breaks its note. Keep required descriptions
// only to exercise the separate generated-to-catalog order and omission checks.
pub(super) fn catalog_refusal(edit: fn(&mut GeneratedVocabulary)) -> VocabError {
    let mut file = generated();
    edit(&mut file);
    let mut notes = curated();
    notes.classes.retain(|c| !c.descriptions.is_empty());
    Vocabulary::from_parts(
        GeneratedVocabulary::from_json(&file.to_json()).unwrap(),
        notes,
    )
    .unwrap_err()
}

#[test]
fn source_loss_or_reordering_also_breaks_the_curated_join() {
    assert_eq!(
        super::refused(|g| {
            g.classes.remove(4);
        }),
        expected!(VocabError::UnknownClass {
            class: "CDL.Reals.Sources.Sin".to_owned()
        })
    );
    assert_eq!(
        super::refused(|g| g.classes.swap(1, 2)),
        expected!(VocabError::CuratedOutOfOrder {
            class: "CDL.Reals.Sources.Pulse".to_owned()
        })
    );
}

#[test]
fn every_source_has_distinct_sourced_notes() {
    super::assert_sourced_notes(
        &[
            "CDL.Reals.Sources",
            "CDL.Logical.Sources",
            "CDL.Integers.Sources",
        ],
        &[
            "CDL.Reals.Sources.Constant",
            "CDL.Reals.Sources.CivilTime",
            "CDL.Reals.Sources.Pulse",
            "CDL.Reals.Sources.Ramp",
            "CDL.Reals.Sources.Sin",
            "CDL.Reals.Sources.CalendarTime",
            "CDL.Reals.Sources.TimeTable",
            "CDL.Logical.Sources.Constant",
            "CDL.Logical.Sources.Pulse",
            "CDL.Logical.Sources.TimeTable",
            "CDL.Logical.Sources.SampleTrigger",
            "CDL.Integers.Sources.Constant",
            "CDL.Integers.Sources.Pulse",
            "CDL.Integers.Sources.TimeTable",
        ],
    );
}
