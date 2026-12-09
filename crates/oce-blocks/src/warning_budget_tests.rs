//! Independent pins for the registry warning inventory and its per-instance upper bounds.

use super::*;
use std::{collections::BTreeMap, fs, path::Path};

// The two branches of each extractor are mutually exclusive. Log/Log10 have two
// callers of the same emitting helper, so pin the callers as well as the statement.
const SITES: &[(&str, &str)] = &[
    (
        "logical.rs",
        r#"ctx.warn("CDL.Logical.Sources.SampleTrigger",SAMPLE_SPAN_WARNING);"#,
    ),
    (
        "reals_filters.rs",
        r#"ctx.warn("CDL.Reals.Derivative",crate::warning_budget::DERIVATIVE_WARNING);"#,
    ),
    (
        "reals_moving_average.rs",
        r#"ctx.warn("CDL.Reals.MovingAverage",COALESCED_WARNING);"#,
    ),
    (
        "reals_sources.rs",
        "ctx.warn(self.signature().class_path,crate::warning_budget::CALENDAR_WARNING);",
    ),
    (
        "reals_transcendental.rs",
        r#"ctx.warn("CDL.Reals.Atan2",crate::warning_budget::ATAN2_WARNING);"#,
    ),
    ("reals_transcendental.rs", "ctx.warn(class_path,message);"),
    (
        "reals_transcendental.rs",
        r#"warn_if_not_positive(ctx,"CDL.Reals.Log",LOG_DOMAIN_WARNING,u);"#,
    ),
    (
        "reals_transcendental.rs",
        r#"warn_if_not_positive(ctx,"CDL.Reals.Log10",LOG10_DOMAIN_WARNING,u);"#,
    ),
    (
        "routing.rs",
        "ctx.warn(self.signature().class_path,EXTRACTOR_WARNING);",
    ),
    (
        "routing.rs",
        "ctx.warn(self.signature().class_path,EXTRACTOR_WARNING);",
    ),
    (
        "routing_boolean.rs",
        "ctx.warn(self.signature().class_path,EXTRACTOR_WARNING);",
    ),
    (
        "routing_boolean.rs",
        "ctx.warn(self.signature().class_path,EXTRACTOR_WARNING);",
    ),
    (
        "routing_integer.rs",
        "ctx.warn(self.signature().class_path,EXTRACTOR_WARNING);",
    ),
    (
        "routing_integer.rs",
        "ctx.warn(self.signature().class_path,EXTRACTOR_WARNING);",
    ),
    (
        "utilities.rs",
        "ctx.warn(self.signature().class_path,crate::warning_budget::SOLAR_WARNING);",
    ),
    (
        "utilities.rs",
        "ctx.warn(self.signature().class_path,&self.message);",
    ),
];

fn statements(text: &str) -> Vec<String> {
    let compact: String = text
        .lines()
        .map(|line| line.split("//").next().unwrap_or(""))
        .flat_map(|line| line.chars().filter(|c| !c.is_whitespace()))
        .collect();
    let mut result = Vec::new();
    for prefix in ["ctx.warn(", "warn_if_not_positive(ctx,"] {
        for (start, _) in compact.match_indices(prefix) {
            let (call, _) = compact[start..]
                .split_once(';')
                .expect("warning call terminator");
            result.push(format!("{};", call.replace(",)", ")")));
        }
    }
    result.sort();
    result
}

fn collect_sources(dir: &Path, root: &Path, files: &mut BTreeMap<String, String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_sources(&path, root, files);
        } else if path.extension().is_some_and(|ext| ext == "rs")
            && !path
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .ends_with("_tests")
        {
            files.insert(
                path.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
                fs::read_to_string(path).unwrap(),
            );
        }
    }
}

#[test]
fn warning_statements_and_shared_helper_callers_match_the_reservation_inventory() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = BTreeMap::new();
    collect_sources(&root, &root, &mut files);
    let actual: Vec<_> = files
        .iter()
        .flat_map(|(file, text)| {
            statements(text)
                .into_iter()
                .map(move |call| (file.as_str(), call))
        })
        .collect();
    let mut expected: Vec<_> = SITES
        .iter()
        .map(|&(file, stmt)| (file, stmt.to_owned()))
        .collect();
    expected.sort();
    assert_eq!(actual, expected);
}

#[test]
fn every_registry_class_contributes_its_exact_maximum_or_nothing() {
    let text = "温⚠";
    let params = ParamTable {
        values: vec![("message".into(), Value::String(text.into()))],
    };
    let actual: BTreeMap<_, _> = crate::registry::all_entries()
        .filter_map(|entry| {
            warning_message_bytes(entry.class_path, &params).map(|n| (entry.class_path, n))
        })
        .collect();
    let expected = BTreeMap::from([
        ("CDL.Reals.Atan2", 89),
        ("CDL.Reals.Log", 74),
        ("CDL.Reals.Log10", 76),
        ("CDL.Reals.Sources.CalendarTime", 80),
        ("CDL.Reals.Derivative", 96),
        ("CDL.Reals.MovingAverage", 120),
        ("CDL.Logical.Sources.SampleTrigger", 141),
        ("CDL.Utilities.SunRiseSet", 78),
        ("CDL.Utilities.Assert", 6),
        ("CDL.Routing.RealExtractor", 38),
        ("CDL.Routing.BooleanExtractor", 38),
        ("CDL.Routing.IntegerExtractor", 38),
    ]);
    assert_eq!(actual, expected);
}
