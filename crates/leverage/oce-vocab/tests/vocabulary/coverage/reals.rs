//! Direct Real coverage, excluding the separate Sources namespace.
#[test]
fn a_weight_template_breaks_both_the_note_and_the_catalog_join() {
    use super::{VocabError, Vocabulary, generated, generated_class, missing};
    let path = "CDL.Reals.MultiSum";
    let mut file = generated();
    generated_class(&mut file, path).parameters[1].name = "k_i".to_owned();
    let mut notes = curated();
    assert_eq!(
        Vocabulary::from_parts(file.clone(), notes.clone()).unwrap_err(),
        expected!(VocabError::UnknownSubject {
            class: path.to_owned(),
            subject: "k".to_owned()
        })
    );
    notes.classes.retain(|c| c.class_path != path);
    assert_eq!(
        Vocabulary::from_parts(file, notes).unwrap_err(),
        missing(path, "k")
    );
}

use super::{assert_sourced_notes, curated};
use crate::expected_error::expected;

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
        "CDL.Reals.MultiMax",
        "CDL.Reals.MultiMin",
        "CDL.Reals.MultiSum",
        "CDL.Reals.MatrixGain",
        "CDL.Reals.MatrixMax",
        "CDL.Reals.MatrixMin",
        "CDL.Reals.Sort",
        "CDL.Reals.Limiter",
        "CDL.Reals.Line",
        "CDL.Reals.Greater",
        "CDL.Reals.GreaterThreshold",
        "CDL.Reals.Hysteresis",
        "CDL.Reals.Less",
        "CDL.Reals.LessThreshold",
        "CDL.Reals.Switch",
        "CDL.Reals.IntegratorWithReset",
        "CDL.Reals.Derivative",
        "CDL.Reals.LimitSlewRate",
        "CDL.Reals.MovingAverage",
        "CDL.Reals.Ramp",
        "CDL.Reals.PID",
        "CDL.Reals.PIDWithReset",
    ];
    assert_eq!(paths.len(), 45);
    assert_sourced_notes(&["CDL.Reals"], &paths);
}
