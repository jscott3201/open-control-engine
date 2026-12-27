//! Each refusal's code and the start of its text. No other crate can build one (issue #1379).

use super::*;

#[test]
fn each_refusal_has_its_code_and_names_its_side() {
    let oce_api::OcError::Blob {
        source: refusal, ..
    } = oce_api::inspect_blob(b"").unwrap_err()
    else {
        panic!("expected a blob refusal");
    };
    let errors = [
        DiffError::OutsideRoot {
            side: Side::Base,
            root: String::new(),
            path: String::new(),
            delimiter: None,
        },
        DiffError::UnresolvedPorts {
            side: Side::Base,
            block: String::new(),
            class: String::new(),
        },
        DiffError::UnreadableBlob {
            side: Side::Head,
            refusal,
        },
        DiffError::UnexpectedRefusal {
            side: Side::Head,
            message: String::new(),
        },
    ];
    let codes: Vec<&str> = errors.iter().map(DiffError::code).collect();
    assert_eq!(codes, DiffError::CODES);
    assert!(errors[0].to_string().starts_with("base: "));
    let boxed: Box<dyn std::error::Error> = Box::new(errors[1].clone());
    assert!(boxed.to_string().starts_with("base: the ports"));
    assert_eq!(
        errors[2].to_string(),
        format!("head: the blob has no summary: {refusal}")
    );
    assert!(
        errors[3]
            .to_string()
            .starts_with("head: the facade refused")
    );
}
