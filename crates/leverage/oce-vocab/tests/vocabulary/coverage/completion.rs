//! The embedded file has a stronger coverage contract than the general join.
use super::{BTreeSet, CuratedVocabulary, catalog, curated};

// Mechanical backstop for review, not a measure of the quality of advice.
fn complete(file: &CuratedVocabulary) -> Result<(), &str> {
    let mut expected = catalog()
        .iter()
        .filter(|e| !e.reserved)
        .map(|e| e.class_path);
    let mut texts = BTreeSet::new();
    for class in &file.classes {
        let path = class.class_path.as_str();
        if expected.next() != Some(path) || class.notes.is_empty() {
            return Err(path);
        }
        for note in &class.notes {
            let text = note
                .text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            if text.split_whitespace().count() < 5
                || !note.evidence.contains("engine_agreement")
                || note.evidence.split_whitespace().count() < 2
                || [&text, &note.evidence].iter().any(|s| {
                    s.split(|c: char| !c.is_alphanumeric()).any(|w| {
                        matches!(
                            w.to_ascii_lowercase().as_str(),
                            "todo" | "tbd" | "placeholder" | "fixme"
                        )
                    })
                })
                || !texts.insert(text)
            {
                return Err(path);
            }
        }
    }
    match expected.next() {
        Some(missing) => Err(missing),
        None => Ok(()),
    }
}

#[test]
fn every_authorable_class_has_distinct_advice_and_evidence_in_catalog_order() {
    assert_eq!(complete(&curated()), Ok(()));
}

#[test]
fn omissions_substitutions_and_filler_cannot_complete_the_inventory() {
    let original = curated();
    let mut file = original.clone();
    file.classes.pop();
    assert_eq!(complete(&file), Err("CDL.Utilities.SunRiseSet"));
    let reserved = catalog().iter().find(|e| e.reserved).unwrap().class_path;
    file.classes[0].class_path = reserved.into();
    assert_eq!(complete(&file), Err(reserved));
    let mut file = original.clone();
    file.classes.swap(0, 1);
    assert_eq!(complete(&file), Err("CDL.Reals.Sources.CivilTime"));
    let mut file = original.clone();
    file.classes[0].notes.clear();
    assert_eq!(complete(&file), Err("CDL.Reals.Sources.Constant"));
    for bad in [
        "   ",
        "TBD: supply actual class advice here",
        &original.classes[3].notes[0].text,
    ] {
        let mut file = original.clone();
        file.classes.last_mut().unwrap().notes[0].text = bad.into();
        assert_eq!(complete(&file), Err("CDL.Utilities.SunRiseSet"));
    }
    for bad in [
        " ",
        "engine_agreement",
        "Placeholder for engine_agreement case",
    ] {
        let mut file = original.clone();
        file.classes[0].notes[0].evidence = bad.into();
        assert_eq!(complete(&file), Err("CDL.Reals.Sources.Constant"));
    }
}
