//! The text and the causes of each error case whose field had no name before issue #1387, as they
//! were recorded before it got one. A host logs these texts and walks the causes, so a name must
//! change neither.

use std::error::Error;

use super::ExprError;

#[test]
fn a_named_field_leaves_the_text_and_adds_no_cause() {
    for (error, text) in [
        (
            ExprError::Parse {
                detail: "trailing input after expression".to_string(),
            },
            "expression parse error: trailing input after expression",
        ),
        (
            ExprError::UnsupportedFunction {
                name: "Modelica.Math.asin".to_string(),
            },
            "unsupported function in binding: Modelica.Math.asin",
        ),
        (
            ExprError::UnknownIdent {
                name: "missing".to_string(),
            },
            "unknown identifier: missing",
        ),
        (
            ExprError::DomainError {
                detail: "sqrt of a negative value",
            },
            "domain error: sqrt of a negative value",
        ),
        (
            ExprError::ShapeMismatch {
                detail: "array dimension index must be at least 1",
            },
            "shape mismatch: array dimension index must be at least 1",
        ),
    ] {
        assert_eq!(error.to_string(), text);
        assert!(error.source().is_none(), "the cause of {text:?}");
    }
}
