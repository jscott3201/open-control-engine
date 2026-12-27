//! The text and the causes of each error case whose field had no name before issue #1387, as they
//! were recorded before it got one. A host logs these texts and walks the causes, so a name must
//! change neither.

use std::error::Error;

use oce_api::OcError;

use crate::{LimitError, ReplayError, SourceError};

#[test]
fn an_error_in_another_keeps_its_text_and_is_no_cause() {
    let limit = LimitError::AboveMaximum {
        limit: "max_rows",
        requested: 9,
        maximum: 8,
    };
    let text = limit.to_string();
    let engine = OcError::StalePreparedFrame;
    let engine_text = format!("engine: {engine}");
    let cases: [(Box<dyn Error>, &str); 4] = [
        (
            Box::new(SourceError::Limit {
                source: limit.clone(),
            }),
            &text,
        ),
        (Box::new(ReplayError::Limit { source: limit }), &text),
        (
            Box::new(ReplayError::Source {
                source: SourceError::Ragged { row: 7 },
            }),
            "row 7 has a different field count",
        ),
        (
            Box::new(ReplayError::Engine { source: engine }),
            &engine_text,
        ),
    ];
    for (error, text) in cases {
        assert_eq!(error.to_string(), text);
        assert!(error.source().is_none(), "the cause of {text:?}");
    }
}
