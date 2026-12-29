//! The rules between the two files: curation is additive, names only what exists, and leaves
//! nothing undescribed. Each refusal is a typed [`VocabError`]; the seed itself is pinned.

use crate::expected_error::expected;
use std::collections::{BTreeMap, BTreeSet};

use oce_vocab::{
    CURATED_JSON, CuratedClass, CuratedDescription, CuratedVocabulary, GENERATED_JSON,
    GeneratedVocabulary, Note, NoteKind, TextOrigin, VocabError, Vocabulary, class_vocab,
    vocabulary,
};

fn generated() -> GeneratedVocabulary {
    GeneratedVocabulary::from_json(GENERATED_JSON).expect("generated.json")
}

fn curated() -> CuratedVocabulary {
    CuratedVocabulary::from_json(CURATED_JSON).expect("curated.json")
}

/// The join's refusal of the embedded generated file with an edited curated file.
fn refused(edit: impl FnOnce(&mut CuratedVocabulary)) -> VocabError {
    let mut curated = curated();
    edit(&mut curated);
    // The edit must survive the reader, so the refusal is the join's.
    let curated = CuratedVocabulary::from_json(&curated.to_json()).expect("still readable");
    Vocabulary::from_parts(generated(), curated).expect_err("refused")
}

fn class<'a>(curated: &'a mut CuratedVocabulary, class_path: &str) -> &'a mut CuratedClass {
    curated
        .classes
        .iter_mut()
        .find(|class| class.class_path == class_path)
        .unwrap_or_else(|| panic!("{class_path} is curated"))
}

fn description(subject: &str) -> CuratedDescription {
    CuratedDescription {
        evidence: "a test".to_owned(),
        subject: subject.to_owned(),
        text: "A better description".to_owned(),
    }
}

fn note(subject: &str) -> Note {
    Note {
        evidence: "a test".to_owned(),
        kind: NoteKind::Pitfall,
        subject: subject.to_owned(),
        text: "A note".to_owned(),
    }
}

fn about(class: &str, subject: &str) -> (String, String) {
    (class.to_owned(), subject.to_owned())
}

#[test]
fn the_embedded_files_join() {
    Vocabulary::from_json(GENERATED_JSON, CURATED_JSON).expect("the embedded pair joins");
    assert_eq!(vocabulary().generated(), &generated());
    assert_eq!(vocabulary().curated(), &curated());
}

#[test]
fn a_curated_description_never_replaces_a_generated_one() {
    for (class_path, subject) in [
        ("CDL.Reals.Subtract", "u1"),
        ("CDL.Reals.Sources.Constant", "k"),
        ("CDL.Discrete.UnitDelay", "y_start"),
        ("CDL.Logical.TrueDelay", "delayTime"),
    ] {
        let error = refused(|curated| {
            class(curated, class_path)
                .descriptions
                .push(description(subject));
        });
        let (class, subject) = about(class_path, subject);
        assert_eq!(
            error,
            expected!(VocabError::CuratedReplacesGenerated { class, subject })
        );
    }
}

#[test]
fn a_curated_entry_names_only_an_existing_class_and_subject() {
    let error = refused(|curated| {
        curated.classes.push(CuratedClass {
            class_path: "CDL.Reals.Subtracts".to_owned(),
            descriptions: Vec::new(),
            notes: vec![note("")],
        });
    });
    assert_eq!(
        error,
        expected!(VocabError::UnknownClass {
            class: "CDL.Reals.Subtracts".to_owned()
        })
    );
    // A reserved lowering identity is not a vocabulary class.
    let error = refused(|curated| {
        curated.classes.push(CuratedClass {
            class_path: "urn:oce:lowering#PassThrough.Real".to_owned(),
            descriptions: Vec::new(),
            notes: vec![note("")],
        });
    });
    assert!(
        matches!(error, VocabError::UnknownClass { .. }),
        "{error:?}"
    );

    for subject in ["u3", "U1", "u", "Y", "k_<i>"] {
        let (class_path, subject_owned) = about("CDL.Reals.Subtract", subject);
        let expected = expected!(VocabError::UnknownSubject {
            class: class_path,
            subject: subject_owned,
        });
        let by_note = refused(|curated| {
            class(curated, "CDL.Reals.Subtract")
                .notes
                .push(note(subject));
        });
        assert_eq!(by_note, expected);
        let by_description = refused(|curated| {
            class(curated, "CDL.Reals.Subtract")
                .descriptions
                .push(description(subject));
        });
        assert_eq!(by_description, expected);
    }
    // A note may name the class (the empty subject), a connector or a parameter.
    for subject in ["", "u", "y", "delayTime", "delayOnInit"] {
        let mut curated = curated();
        class(&mut curated, "CDL.Logical.TrueDelay")
            .notes
            .push(note(subject));
        assert!(
            Vocabulary::from_parts(generated(), curated).is_ok(),
            "{subject}"
        );
    }
}

#[test]
fn a_class_or_a_described_subject_is_curated_once_and_in_catalog_order() {
    let error = refused(|curated| {
        let again = curated.classes[0].clone();
        curated.classes.insert(1, again);
    });
    assert_eq!(
        error,
        expected!(VocabError::DuplicateClass {
            class: "CDL.Reals.Sources.Constant".to_owned()
        })
    );
    let error = refused(|curated| curated.classes.swap(0, 1));
    assert_eq!(
        error,
        expected!(VocabError::CuratedOutOfOrder {
            class: "CDL.Reals.Sources.Constant".to_owned()
        })
    );
    let error = refused(|curated| {
        let hold = class(curated, "CDL.Logical.TrueHoldWithReset");
        let again = hold.descriptions[0].clone();
        hold.descriptions.push(again);
    });
    let (class_path, subject) = about("CDL.Logical.TrueHoldWithReset", "u");
    assert_eq!(
        error,
        expected!(VocabError::DuplicateSubject {
            class: class_path,
            subject
        })
    );
    let error = refused(|curated| {
        let subtract = class(curated, "CDL.Reals.Subtract");
        subtract.notes.clear();
    });
    assert_eq!(
        error,
        expected!(VocabError::EmptyCuratedClass {
            class: "CDL.Reals.Subtract".to_owned()
        })
    );
}

#[test]
fn every_connector_and_parameter_is_described_after_the_merge() {
    for (class_path, subject) in [
        ("CDL.Logical.TrueHoldWithReset", "u"),
        ("CDL.Logical.TrueHoldWithReset", "clr"),
        ("CDL.Logical.TrueHoldWithReset", "y"),
        ("CDL.Logical.TrueHoldWithReset", "duration"),
    ] {
        let error = refused(|curated| {
            let curated_class = class(curated, class_path);
            curated_class.descriptions.retain(|d| d.subject != subject);
        });
        let (class, subject) = about(class_path, subject);
        assert_eq!(error, expected!(VocabError::Undescribed { class, subject }));
    }
    // These are exactly the generated entries with no text.
    let undescribed: Vec<(String, String)> = generated()
        .classes
        .iter()
        .flat_map(|class| {
            let connectors = class.connectors.iter().map(|c| (&c.name, &c.description));
            let parameters = class.parameters.iter().map(|p| (&p.name, &p.description));
            connectors
                .chain(parameters)
                .filter(|(_, description)| description.is_empty())
                .map(|(name, _)| (class.class_path.clone(), name.clone()))
                .collect::<Vec<_>>()
        })
        .collect();
    let described: Vec<(String, String)> = curated()
        .classes
        .iter()
        .flat_map(|class| {
            class
                .descriptions
                .iter()
                .map(|d| (class.class_path.clone(), d.subject.clone()))
        })
        .collect();
    // Four since issue #773 removed `MatrixGain`'s `nin` and `nout`, the other two.
    assert_eq!(undescribed.len(), 4);
    assert_eq!(
        undescribed.iter().collect::<BTreeSet<_>>(),
        described.iter().collect::<BTreeSet<_>>()
    );
}

#[test]
fn a_repeated_generated_class_or_name_is_refused() {
    let mut twice = generated();
    let again = twice.classes[0].clone();
    twice.classes.push(again);
    assert_eq!(
        Vocabulary::from_parts(twice, curated()).expect_err("refused"),
        expected!(VocabError::DuplicateClass {
            class: "CDL.Reals.Sources.Constant".to_owned()
        })
    );
    // A parameter named like a connector: a curated subject could not tell them apart.
    let mut clash = generated();
    clash.classes[0].parameters[0].name = "y".to_owned();
    let (class, subject) = about("CDL.Reals.Sources.Constant", "y");
    assert_eq!(
        Vocabulary::from_parts(clash, curated()).expect_err("refused"),
        expected!(VocabError::DuplicateSubject { class, subject })
    );
}

#[test]
fn note_kinds_are_the_closed_set_of_five() {
    let spelled: Vec<&str> = NoteKind::ALL.iter().map(|kind| kind.as_str()).collect();
    assert_eq!(
        spelled,
        ["convention", "pitfall", "port-order", "loop", "units"]
    );
    // Each spelling reads back as its kind through the file reader.
    for kind in NoteKind::ALL {
        let mut curated = curated();
        curated.classes[0].notes[0].kind = kind;
        let read = CuratedVocabulary::from_json(&curated.to_json()).expect("readable");
        assert_eq!(read.classes[0].notes[0].kind, kind);
    }
}

/// Full class path to the kinds and subjects of its notes, in file order.
fn note_inventory(file: &CuratedVocabulary) -> BTreeMap<String, Vec<(NoteKind, String)>> {
    file.classes
        .iter()
        .filter(|class| !class.notes.is_empty())
        .map(|class| {
            let notes = class
                .notes
                .iter()
                .map(|note| (note.kind, note.subject.clone()))
                .collect();
            (class.class_path.clone(), notes)
        })
        .collect()
}

#[test]
fn notes_match_the_reviewed_classes_kinds_and_subjects() {
    let class_note = |kind: NoteKind| (kind, String::new());
    let pitfall = |subject: &str| vec![(NoteKind::Pitfall, subject.to_owned())];
    let order = |subject: &str| vec![(NoteKind::PortOrder, subject.to_owned())];
    let expected: BTreeMap<String, Vec<(NoteKind, String)>> = [
        ("CDL.Utilities.Assert", pitfall("u")),
        ("CDL.Utilities.SunRiseSet", pitfall("nextSunSet")),
        ("CDL.Psychrometrics.DewPoint_TDryBulPhi", pitfall("phi")),
        (
            "CDL.Psychrometrics.SpecificEnthalpy_TDryBulPhi",
            vec![(NoteKind::Units, "pAtm".to_owned())],
        ),
        (
            "CDL.Psychrometrics.WetBulb_TDryBulPhi",
            vec![(NoteKind::Units, "phi".to_owned())],
        ),
        ("CDL.Reals.Sources.Constant", pitfall("k")),
        ("CDL.Reals.Sources.CivilTime", pitfall("y")),
        ("CDL.Reals.Sources.Pulse", pitfall("amplitude")),
        ("CDL.Reals.Sources.Ramp", pitfall("height")),
        ("CDL.Reals.Sources.Sin", pitfall("phase")),
        ("CDL.Reals.Sources.CalendarTime", pitfall("zerTim")),
        ("CDL.Reals.Sources.TimeTable", pitfall("table")),
        ("CDL.Logical.Sources.Constant", pitfall("k")),
        ("CDL.Logical.Sources.Pulse", pitfall("width")),
        ("CDL.Logical.Sources.TimeTable", pitfall("period")),
        ("CDL.Logical.Sources.SampleTrigger", pitfall("period")),
        ("CDL.Integers.Sources.Constant", pitfall("k")),
        ("CDL.Integers.Sources.Pulse", pitfall("offset")),
        ("CDL.Integers.Sources.TimeTable", pitfall("table")),
        // Rule 5, port order.
        ("CDL.Reals.Subtract", vec![class_note(NoteKind::PortOrder)]),
        ("CDL.Reals.Divide", vec![class_note(NoteKind::PortOrder)]),
        ("CDL.Reals.Greater", vec![class_note(NoteKind::PortOrder)]),
        ("CDL.Reals.Less", vec![class_note(NoteKind::PortOrder)]),
        ("CDL.Reals.Add", pitfall("")),
        ("CDL.Reals.Multiply", pitfall("")),
        ("CDL.Reals.Sqrt", pitfall("u")),
        ("CDL.Reals.Sin", pitfall("u")),
        ("CDL.Reals.Cos", pitfall("u")),
        ("CDL.Reals.Tan", pitfall("u")),
        ("CDL.Reals.Asin", pitfall("u")),
        ("CDL.Reals.Acos", pitfall("u")),
        ("CDL.Reals.Atan", pitfall("y")),
        ("CDL.Reals.Atan2", order("")),
        ("CDL.Reals.Exp", pitfall("")),
        ("CDL.Reals.Log", pitfall("u")),
        ("CDL.Reals.Log10", pitfall("u")),
        ("CDL.Reals.Average", pitfall("")),
        ("CDL.Reals.Modulo", order("u2")),
        ("CDL.Reals.Round", pitfall("n")),
        ("CDL.Reals.AddParameter", pitfall("p")),
        ("CDL.Reals.MultiplyByParameter", pitfall("k")),
        ("CDL.Reals.Abs", pitfall("")),
        ("CDL.Reals.Min", pitfall("")),
        ("CDL.Reals.Max", pitfall("")),
        ("CDL.Reals.MultiMax", pitfall("nin")),
        ("CDL.Reals.MultiMin", pitfall("nin")),
        ("CDL.Reals.MultiSum", pitfall("k")),
        ("CDL.Reals.MatrixGain", order("K")),
        ("CDL.Reals.MatrixMax", pitfall("rowMax")),
        ("CDL.Reals.MatrixMin", pitfall("rowMin")),
        ("CDL.Reals.Sort", order("yIdx")),
        ("CDL.Reals.Limiter", pitfall("uMin")),
        ("CDL.Reals.Line", pitfall("limitBelow")),
        ("CDL.Reals.GreaterThreshold", pitfall("h")),
        ("CDL.Reals.Hysteresis", pitfall("pre_y_start")),
        ("CDL.Reals.LessThreshold", pitfall("h")),
        ("CDL.Reals.Switch", order("u2")),
        ("CDL.Reals.IntegratorWithReset", pitfall("trigger")),
        ("CDL.Reals.Derivative", pitfall("T")),
        (
            "CDL.Reals.LimitSlewRate",
            vec![
                (NoteKind::Pitfall, "Td".to_owned()),
                (NoteKind::Pitfall, "raisingSlewRate".to_owned()),
            ],
        ),
        ("CDL.Reals.MovingAverage", pitfall("delta")),
        ("CDL.Reals.Ramp", pitfall("active")),
        ("CDL.Reals.PID", pitfall("reverseActing")),
        ("CDL.Reals.PIDWithReset", pitfall("y_reset")),
        ("CDL.Logical.And", pitfall("")),
        ("CDL.Logical.Or", pitfall("")),
        ("CDL.Logical.MultiAnd", pitfall("nin")),
        ("CDL.Logical.MultiOr", pitfall("nin")),
        ("CDL.Logical.Not", pitfall("")),
        ("CDL.Logical.Nand", pitfall("")),
        ("CDL.Logical.Nor", pitfall("")),
        ("CDL.Logical.Xor", pitfall("")),
        (
            "CDL.Logical.Switch",
            vec![(NoteKind::PortOrder, "u2".to_owned())],
        ),
        ("CDL.Logical.Edge", pitfall("pre_u_start")),
        ("CDL.Logical.Proof", pitfall("debounce")),
        (
            "CDL.Logical.VariablePulse",
            vec![
                (NoteKind::Pitfall, "period".to_owned()),
                (NoteKind::Pitfall, "minTruFalHol".to_owned()),
            ],
        ),
        ("CDL.Logical.FallingEdge", pitfall("pre_u_start")),
        ("CDL.Logical.Change", pitfall("pre_u_start")),
        ("CDL.Logical.Toggle", pitfall("clr")),
        ("CDL.Logical.Timer", pitfall("passed")),
        ("CDL.Logical.TimerAccumulating", pitfall("reset")),
        ("CDL.Logical.TrueHoldWithReset", pitfall("clr")),
        // Rule 7, the library convention, and rule 9, which classes break a loop.
        (
            "CDL.Logical.TrueDelay",
            vec![
                (NoteKind::Convention, "delayOnInit".to_owned()),
                class_note(NoteKind::Loop),
            ],
        ),
        ("CDL.Logical.Pre", vec![class_note(NoteKind::Loop)]),
        ("CDL.Logical.Latch", vec![class_note(NoteKind::Loop)]),
        (
            "CDL.Logical.TrueFalseHold",
            vec![class_note(NoteKind::Loop)],
        ),
        ("CDL.Discrete.UnitDelay", vec![class_note(NoteKind::Loop)]),
        (
            "CDL.Discrete.ZeroOrderHold",
            vec![class_note(NoteKind::Loop)],
        ),
        (
            "CDL.Discrete.FirstOrderHold",
            vec![class_note(NoteKind::Pitfall)],
        ),
        (
            "CDL.Discrete.TriggeredMax",
            vec![(NoteKind::Pitfall, "trigger".to_owned())],
        ),
        (
            "CDL.Discrete.TriggeredMovingMean",
            vec![(NoteKind::Pitfall, "n".to_owned())],
        ),
        (
            "CDL.Discrete.TriggeredSampler",
            vec![(NoteKind::Pitfall, "y_start".to_owned())],
        ),
        (
            "CDL.Discrete.Sampler",
            vec![class_note(NoteKind::Pitfall), class_note(NoteKind::Loop)],
        ),
        ("CDL.Conversions.BooleanToInteger", pitfall("integerTrue")),
        ("CDL.Conversions.BooleanToReal", pitfall("realFalse")),
        ("CDL.Conversions.IntegerToReal", pitfall("")),
        ("CDL.Conversions.RealToInteger", pitfall("")),
        ("CDL.Integers.Abs", pitfall("")),
        ("CDL.Integers.Add", pitfall("")),
        ("CDL.Integers.Subtract", order("")),
        ("CDL.Integers.Multiply", pitfall("")),
        ("CDL.Integers.AddParameter", pitfall("p")),
        ("CDL.Integers.Max", pitfall("")),
        ("CDL.Integers.Min", pitfall("")),
        ("CDL.Integers.MultiSum", pitfall("k")),
        ("CDL.Integers.Switch", order("u2")),
        ("CDL.Integers.Equal", pitfall("")),
        ("CDL.Integers.Greater", order("")),
        ("CDL.Integers.GreaterThreshold", pitfall("t")),
        ("CDL.Integers.GreaterEqual", order("")),
        ("CDL.Integers.GreaterEqualThreshold", pitfall("t")),
        ("CDL.Integers.Less", order("")),
        ("CDL.Integers.LessThreshold", pitfall("t")),
        ("CDL.Integers.LessEqual", order("")),
        ("CDL.Integers.LessEqualThreshold", pitfall("t")),
        ("CDL.Integers.OnCounter", pitfall("reset")),
        ("CDL.Integers.Change", pitfall("pre_u_start")),
        ("CDL.Routing.BooleanExtractSignal", order("extract")),
        ("CDL.Routing.BooleanExtractor", pitfall("index")),
        ("CDL.Routing.BooleanScalarReplicator", pitfall("nout")),
        ("CDL.Routing.BooleanVectorFilter", pitfall("msk")),
        ("CDL.Routing.BooleanVectorReplicator", order("y")),
        ("CDL.Routing.IntegerExtractSignal", order("extract")),
        ("CDL.Routing.IntegerExtractor", pitfall("index")),
        ("CDL.Routing.IntegerScalarReplicator", pitfall("nout")),
        ("CDL.Routing.IntegerVectorFilter", pitfall("msk")),
        ("CDL.Routing.IntegerVectorReplicator", order("y")),
        ("CDL.Routing.RealExtractSignal", order("extract")),
        ("CDL.Routing.RealExtractor", pitfall("index")),
        ("CDL.Routing.RealScalarReplicator", pitfall("nout")),
        ("CDL.Routing.RealVectorFilter", pitfall("msk")),
        ("CDL.Routing.RealVectorReplicator", order("y")),
        // Issue #874: a zero hold that stops following its input, as OpenModelica confirms.
        (
            "CDL.Integers.Stage",
            vec![(NoteKind::Pitfall, "holdDuration".to_owned())],
        ),
    ]
    .into_iter()
    .map(|(class, notes)| (class.to_owned(), notes))
    .collect();
    assert_eq!(expected.len(), 133);
    assert_eq!(note_inventory(&curated()), expected);
    let mut wrong_kind = curated();
    class(&mut wrong_kind, "CDL.Utilities.Assert").notes[0].kind = NoteKind::Loop;
    assert_ne!(note_inventory(&wrong_kind), expected);
    let mut wrong_event = curated();
    class(&mut wrong_event, "CDL.Utilities.SunRiseSet").notes[0].subject = "nextSunRise".into();
    assert_ne!(note_inventory(&wrong_event), expected);

    // The join permits generated-only classes. The independent inventory must still
    // catch losing a whole entry, a single note or a valid but wrong subject.
    let mut omitted = curated();
    omitted
        .classes
        .retain(|c| c.class_path != "CDL.Discrete.FirstOrderHold");
    Vocabulary::from_parts(generated(), omitted.clone()).expect("valid but incomplete");
    assert_ne!(note_inventory(&omitted), expected);
    let mut partial = curated();
    class(&mut partial, "CDL.Discrete.Sampler").notes.remove(0);
    assert_ne!(note_inventory(&partial), expected);
    let mut moved = curated();
    class(&mut moved, "CDL.Discrete.TriggeredSampler").notes[0].subject = "trigger".to_owned();
    assert_ne!(note_inventory(&moved), expected);

    // Descriptions alone used to count for the engine-local hold. The join still
    // accepts them, but the reviewed inventory must reject that regression.
    let mut descriptions_only = curated();
    class(&mut descriptions_only, "CDL.Logical.TrueHoldWithReset")
        .notes
        .clear();
    Vocabulary::from_parts(generated(), descriptions_only.clone()).expect("valid but incomplete");
    assert_ne!(note_inventory(&descriptions_only), expected);
    let mut duplicate = curated();
    let switch = class(&mut duplicate, "CDL.Logical.Switch");
    switch.notes.push(switch.notes[0].clone());
    assert_ne!(note_inventory(&duplicate), expected);
    let mut wrong = curated();
    class(&mut wrong, "CDL.Logical.Switch").notes[0].subject = "u1".to_owned();
    assert_ne!(note_inventory(&wrong), expected);

    let mut incomplete = curated();
    incomplete
        .classes
        .retain(|c| c.class_path != "CDL.Conversions.RealToInteger");
    Vocabulary::from_parts(generated(), incomplete.clone()).expect("valid but incomplete");
    assert_ne!(note_inventory(&incomplete), expected);
    let mut misplaced = curated();
    class(&mut misplaced, "CDL.Integers.OnCounter").notes[0].subject = "trigger".to_owned();
    assert_ne!(note_inventory(&misplaced), expected);
}

#[test]
fn a_missing_route_or_a_mask_note_on_the_wrong_subject_is_detectable() {
    let expected = note_inventory(&curated());
    let mut omitted = curated();
    omitted
        .classes
        .retain(|c| c.class_path != "CDL.Routing.IntegerExtractor");
    Vocabulary::from_parts(generated(), omitted.clone()).expect("valid but incomplete");
    assert_ne!(note_inventory(&omitted), expected);

    let path = "CDL.Routing.RealVectorFilter";
    let mut moved = curated();
    class(&mut moved, path).notes[0].subject = "nout".to_owned();
    Vocabulary::from_parts(generated(), moved.clone()).expect("valid but misplaced");
    assert_ne!(note_inventory(&moved), expected);
    let error = refused(|file| class(file, path).notes[0].subject = "msk_2".to_owned());
    let (class, subject) = about(path, "msk_2");
    assert_eq!(
        error,
        expected!(VocabError::UnknownSubject { class, subject })
    );
}

#[test]
fn a_controller_reset_parameter_is_not_an_integrator_input() {
    let path = "CDL.Reals.PIDWithReset";
    let error = refused(|file| class(file, path).notes[0].subject = "y_reset_in".to_owned());
    let (class, subject) = about(path, "y_reset_in");
    assert_eq!(
        error,
        expected!(VocabError::UnknownSubject { class, subject })
    );
}

#[test]
fn a_real_note_cannot_silently_move_to_another_valid_port() {
    let mut moved = curated();
    class(&mut moved, "CDL.Reals.Modulo").notes[0].subject = "u1".to_owned();
    Vocabulary::from_parts(generated(), moved.clone()).expect("valid but misplaced");
    assert_ne!(note_inventory(&moved), note_inventory(&curated()));
}

#[test]
fn a_weight_note_names_the_declared_array_not_a_resolved_element() {
    for (path, element) in [
        ("CDL.Integers.MultiSum", "k_1"),
        ("CDL.Reals.MultiSum", "k_2"),
        ("CDL.Reals.MatrixGain", "K_1_2"),
        ("CDL.Reals.Sort", "yIdx_1"),
    ] {
        let error = refused(|file| class(file, path).notes[0].subject = element.to_owned());
        let (class, subject) = about(path, element);
        assert_eq!(
            error,
            expected!(VocabError::UnknownSubject { class, subject })
        );
    }
}

#[test]
fn a_stale_logical_seed_and_a_reordered_pair_are_refused() {
    let error = refused(|file| {
        class(file, "CDL.Logical.Edge").notes[0].subject = "pre_y_start".to_owned();
    });
    let (class, subject) = about("CDL.Logical.Edge", "pre_y_start");
    assert_eq!(
        error,
        expected!(VocabError::UnknownSubject { class, subject })
    );
    let error = refused(|file| {
        let i = file
            .classes
            .iter()
            .position(|c| c.class_path == "CDL.Logical.And")
            .unwrap();
        file.classes.swap(i, i + 1);
    });
    assert_eq!(
        error,
        expected!(VocabError::CuratedOutOfOrder {
            class: "CDL.Logical.And".to_owned()
        })
    );
}

#[test]
fn the_view_serves_curated_text_only_where_the_generated_text_is_empty() {
    let mut curated_subjects = Vec::new();
    for class in vocabulary().classes() {
        let connectors = class
            .connectors
            .iter()
            .map(|c| (c.name, c.description, c.origin));
        let parameters = class
            .parameters
            .iter()
            .map(|p| (p.name, p.description, p.origin));
        for (name, description, origin) in connectors.chain(parameters) {
            assert!(!description.is_empty(), "{} {name}", class.class_path);
            if origin == TextOrigin::Curated {
                curated_subjects.push(format!("{}.{name}", class.class_path));
            }
        }
    }
    assert_eq!(
        curated_subjects,
        [
            "CDL.Logical.TrueHoldWithReset.u",
            "CDL.Logical.TrueHoldWithReset.clr",
            "CDL.Logical.TrueHoldWithReset.y",
            "CDL.Logical.TrueHoldWithReset.duration",
        ]
    );
    let hold = class_vocab("CDL.Logical.TrueHoldWithReset").expect("a class");
    assert!(!hold.upstream && hold.links.is_none());
    assert_eq!(
        hold.connectors[1].description,
        "Clear input: while true the output is false and the hold is cancelled"
    );
    let delay = class_vocab("CDL.Logical.TrueDelay").expect("a class");
    assert_eq!(delay.notes.len(), 2);
    assert_eq!(delay.notes_about("delayOnInit").count(), 1);
    assert_eq!(delay.notes_about("").count(), 1);
    assert_eq!(delay.notes_about("delayTime").count(), 0);
    let constant = class_vocab("CDL.Reals.Sources.Constant").expect("a class");
    assert_eq!(constant.notes_about("k").count(), 1);
    assert_eq!(constant.notes_about("y").count(), 0);
}
