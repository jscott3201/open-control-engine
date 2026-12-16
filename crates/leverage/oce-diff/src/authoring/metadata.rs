//! The document-level metadata: the sequence name, what it derives from, and the comments above
//! the `sequence` line and after the last statement. (Comments on statements, semantic fields and
//! spellings are added by the module that compares the statement.)

use oce_author::Sequence;

use crate::changes::MetadataChange;

use super::blocks::commented;

/// Add the document-level metadata entries.
pub(super) fn document(base: &Sequence, head: &Sequence, metadata: &mut Vec<MetadataChange>) {
    if base.name != head.name || base.root_prefix != head.root_prefix {
        metadata.push(MetadataChange::SequenceRenamed {
            subject: "sequence".to_owned(),
            old: Some(base.qualified_name()),
            new: Some(head.qualified_name()),
        });
    }
    let switch = |s: &Sequence| s.io.as_ref()?.generate_pointlist.map(|v| v.to_string());
    let label = |s: &Sequence| s.io.as_ref()?.controlled_device.clone();
    for (field, old, new) in [
        ("generatePointlist", switch(base), switch(head)),
        ("controlledDevice", label(base), label(head)),
    ] {
        if old != new {
            metadata.push(MetadataChange::SemanticChanged {
                subject: format!("io.{field}"),
                old,
                new,
            });
        }
    }
    if base.origin_root != head.origin_root {
        metadata.push(MetadataChange::SemanticChanged {
            subject: "originRoot".into(),
            old: base.origin_root.clone(),
            new: head.origin_root.clone(),
        });
    }
    if base.derived_from != head.derived_from {
        let id = |sequence: &Sequence| {
            sequence
                .derived_from
                .as_ref()
                .map(|id| id.as_str().to_owned())
        };
        metadata.push(MetadataChange::DerivedFromChanged {
            subject: "derived_from".to_owned(),
            old: id(base),
            new: id(head),
        });
    }
    commented(
        "sequence",
        &base.annotations.comments,
        &head.annotations.comments,
        metadata,
    );
    commented(
        "sequence.trailing",
        &base.trailing_comments,
        &head.trailing_comments,
        metadata,
    );
}
