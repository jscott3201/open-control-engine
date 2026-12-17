//! Direct Real coverage, excluding the separate Sources namespace.
use super::{BTreeSet, catalog, curated};

#[test]
fn direct_reals_have_unique_sourced_notes_in_catalog_order() {
    let paths = [
        "CDL.Reals.Add",
        "CDL.Reals.Subtract",
        "CDL.Reals.Multiply",
        "CDL.Reals.Divide",
        "CDL.Reals.Sqrt",
        "CDL.Reals.Sin",
        "CDL.Reals.Cos",
        "CDL.Reals.Tan",
        "CDL.Reals.Asin",
        "CDL.Reals.Acos",
        "CDL.Reals.Atan",
        "CDL.Reals.Atan2",
        "CDL.Reals.Exp",
        "CDL.Reals.Log",
        "CDL.Reals.Log10",
        "CDL.Reals.Average",
        "CDL.Reals.Modulo",
        "CDL.Reals.Round",
        "CDL.Reals.AddParameter",
        "CDL.Reals.MultiplyByParameter",
        "CDL.Reals.Abs",
        "CDL.Reals.Min",
        "CDL.Reals.Max",
        "CDL.Reals.Greater",
        "CDL.Reals.Less",
    ];
    let direct = |p: &str| p.rsplit_once('.').unwrap().0 == "CDL.Reals";
    let entries: Vec<_> = catalog()
        .iter()
        .filter(|c| !c.reserved && direct(c.class_path))
        .map(|c| c.class_path)
        .collect();
    assert_eq!(entries.len(), 45);
    let file = curated();
    let mut texts = BTreeSet::new();
    let mut names = Vec::new();
    for c in file.classes.iter().filter(|c| direct(&c.class_path)) {
        assert!(c.descriptions.is_empty());
        assert_eq!(c.notes.len(), 1);
        assert!(texts.insert(&c.notes[0].text));
        assert!(c.notes[0].evidence.contains("engine_agreement"));
        names.push(c.class_path.as_str());
    }
    assert_eq!(names, paths);
    assert_eq!(
        entries
            .into_iter()
            .filter(|p| paths.contains(p))
            .collect::<Vec<_>>(),
        paths
    );
}
