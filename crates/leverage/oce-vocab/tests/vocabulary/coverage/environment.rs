//! Environment calculations and their parameter and port subjects.
#[test]
fn both_utilities_have_distinct_sourced_notes() {
    super::assert_sourced_notes(
        &["CDL.Utilities"],
        &["CDL.Utilities.Assert", "CDL.Utilities.SunRiseSet"],
    );
}

#[test]
fn every_psychrometric_class_has_a_distinct_sourced_note() {
    super::assert_sourced_notes(
        &["CDL.Psychrometrics"],
        &[
            "CDL.Psychrometrics.DewPoint_TDryBulPhi",
            "CDL.Psychrometrics.SpecificEnthalpy_TDryBulPhi",
            "CDL.Psychrometrics.WetBulb_TDryBulPhi",
        ],
    );
}

#[test]
fn atmospheric_pressure_is_a_parameter_not_an_input() {
    let path = "CDL.Psychrometrics.SpecificEnthalpy_TDryBulPhi";
    let error = super::refused(|g| super::generated_class(g, path).parameters.clear());
    assert_eq!(
        error,
        crate::expected_error::expected!(super::VocabError::UnknownSubject {
            class: path.to_owned(),
            subject: "pAtm".to_owned()
        })
    );
}
