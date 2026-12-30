//! What `oce import` says on stderr about a sequence that `oce validate` refuses (GitHub issue
//! #1430), beyond the transcripts of `import_runs.rs`: which findings give a warning, that stdout,
//! the exit and the file are those of an import without one, and that a hostile document gives a
//! short, escaped text. `import_corpus.rs` holds the warning to the validator's answer over every
//! tracked CXF fixture.

mod support;

use std::time::Duration;

use serde_json::{Value, json};
use support::cxf_edit::{ROOT, econ, node, real, threshold};
use support::{Run, input, oce, oce_in, oce_in_guarded, scratch};

/// A hang guard for the hostile documents, far longer than any of them takes.
const GUARD: Duration = Duration::from_secs(60);

/// The most a warning may take on stderr for a short file name: ten findings at 160 and 480 bytes
/// of subject and detail, with room for the code and the name on each line, and two more lines.
const MOST_BYTES: usize = 10 * (160 + 480 + 100) + 200;

fn stderr(run: &Run) -> &str {
    std::str::from_utf8(&run.stderr).expect("stderr is UTF-8")
}

/// The CXF of a tracked `.oce` input, by the emitter alone: `oce emit` refuses one with an error
/// finding.
fn cxf_of(name: &str) -> Vec<u8> {
    let text = std::fs::read_to_string(support::crate_dir().join(input(name))).expect("input");
    let sequence = oce_author::parse_text(&text).expect("the input parses");
    oce_author::emit(&sequence, &oce_author::EmitOptions::new()).expect("stage 1 accepts it")
}

// --- which sequences give a warning ---

#[test]
fn the_warning_is_the_same_whatever_render_says_and_the_rendering_follows_it() {
    let cxf = threshold("-1.0");
    let plain = oce(&["import", "-"], &cxf);
    assert_eq!(plain.code, 0);
    let named = "-: warning[parameter-out-of-range] hys.h: ";
    assert!(stderr(&plain).starts_with(named), "{}", stderr(&plain));
    let never = oce(&["import", "-", "--render", "never"], &cxf);
    assert_eq!(stderr(&never), stderr(&plain));
    let always = oce(&["import", "-", "--render", "always"], &cxf);
    let rendering = stderr(&always)
        .strip_prefix(stderr(&plain))
        .expect("the warning comes first");
    assert!(rendering.starts_with("oce import -: "), "{rendering}");
    assert_eq!(rendering.lines().count(), 1, "{rendering}");
    assert_eq!(never.stdout, plain.stdout);
    assert_eq!(always.stdout, plain.stdout);
}

#[test]
fn both_forms_and_the_output_flag_give_the_same_warning_and_an_unchanged_report() {
    let dir = scratch("import_warning_forms");
    std::fs::write(dir.join("in.cxf.json"), threshold("-1.0")).expect("write");
    let text = oce_in(&dir, &["import", "in.cxf.json"], b"");
    let wire = oce_in(&dir, &["import", "in.cxf.json", "--wire"], b"");
    let file = oce_in(&dir, &["import", "in.cxf.json", "-o", "out.oce"], b"");
    for run in [&text, &wire, &file] {
        assert_eq!(run.code, 0, "{}", run.transcript());
        assert_eq!(stderr(run), stderr(&text));
        assert_eq!(stderr(run).lines().count(), 2, "{}", stderr(run));
    }
    assert_eq!(
        std::fs::read(dir.join("out.oce")).expect("the output"),
        text.stdout
    );
    // The report says what was written; it judges nothing.
    let report = file.report();
    assert_eq!(report["ok"], true);
    assert_eq!(report["findings"], json!([]));
    assert!(report.get("stages").is_none());
}

#[test]
fn a_finding_that_only_the_engine_gives_is_warned_about() {
    let run = oce(&["import", "-"], &cxf_of("unused_input.oce"));
    assert_eq!(run.code, 0, "{}", run.transcript());
    assert!(
        stderr(&run).starts_with("-: warning[unused-boundary-input] "),
        "{}",
        stderr(&run)
    );
}

#[test]
fn advice_that_the_validator_accepts_gives_no_warning() {
    // `stage-zero-hold` is a warning finding: `oce validate` exits 0 with it.
    let cxf = cxf_of("stage_zero_hold.oce");
    let run = oce(&["import", "-"], &cxf);
    assert_eq!((run.code, stderr(&run)), (0, ""));
    let validated = oce(&["validate", "-", "--from", "text"], &run.stdout);
    assert_eq!(validated.code, 0);
    assert_eq!(validated.report()["findings"][0]["severity"], "warning");
    // Beside an error finding it is still not one of the findings the warning names or counts.
    let run = oce(
        &["import", "-"],
        &cxf_of("stage_zero_hold_unused_input.oce"),
    );
    assert!(
        !stderr(&run).contains("stage-zero-hold"),
        "{}",
        stderr(&run)
    );
    assert!(stderr(&run).ends_with("refuses it: 1 error finding(s)\n"));
}

#[test]
fn a_run_that_writes_nothing_gives_no_warning() {
    // A value the validator refuses, in a sequence the text form cannot spell, and in one whose
    // output cannot be written: both are refusals, with the report alone.
    let unspellable = String::from_utf8(threshold("-1.0"))
        .expect("UTF-8")
        .replace("Reals.Subtract", "Reals.Sub tract");
    let run = oce(&["import", "-"], unspellable.as_bytes());
    assert_eq!((run.code, stderr(&run)), (2, ""));
    assert_eq!(run.report()["errors"][0]["code"], "unspellable");
    let dir = scratch("import_warning_failed_write");
    let args = ["import", "-", "-o", "missing/out"];
    let run = oce_in(&dir, &args, &threshold("-1.0"));
    assert_eq!((run.code, stderr(&run)), (2, ""));
    assert_eq!(run.report()["errors"][0]["code"], "write-failed");
}

// --- hostile documents ---

/// The worked example with `extra` more blocks of class `class`, the parameter `name` of each bound
/// to `value`.
fn with_blocks(extra: usize, class: &str, name: &str, value: &Value) -> Vec<u8> {
    let mut document: Value = serde_json::from_slice(&econ()).expect("JSON");
    let (mut nodes, mut references) = (Vec::new(), Vec::new());
    for index in 0..extra {
        let id = format!("{ROOT}.b{index}");
        references.push(json!({ "@id": id }));
        nodes.push(json!({
            "@id": id,
            "@type": format!("http://example.org#Buildings.Controls.OBC.CDL.{class}"),
            "S231:hasParameter": [{ "@id": format!("{id}.{name}") }],
        }));
        nodes.push(json!({ "@id": format!("{id}.{name}"), "S231:value": value }));
    }
    let list = |value: &mut Value, more: Vec<Value>| {
        value.as_array_mut().expect("a list").extend(more);
    };
    list(
        &mut node(&mut document, "")["S231:containsBlock"],
        references,
    );
    list(&mut document["@graph"], nodes);
    serde_json::to_vec(&document).expect("JSON")
}

/// Import `cxf` from a file under the guard, and hold the run to what every import that warns has:
/// exit 0, the document on stdout and a short warning.
fn import_hostile(name: &str, cxf: &[u8], flags: &[&str]) -> Run {
    assert!(cxf.len() <= oce_api::MAX_CXF_BYTES, "{name}: {}", cxf.len());
    let dir = scratch(&format!("import_warning_{name}"));
    std::fs::write(dir.join("in.cxf.json"), cxf).expect("write");
    let args = [&["import", "in.cxf.json"], flags].concat();
    let run = oce_in_guarded(&dir, &args, GUARD);
    assert_eq!(run.code, 0, "{name}: {}", stderr(&run));
    assert!(!run.stdout.is_empty(), "{name}");
    assert!(!run.stderr.is_empty(), "{name}");
    assert!(run.stderr.len() <= MOST_BYTES, "{name}: {}", stderr(&run));
    run
}

#[test]
fn very_many_refused_values_give_ten_lines_and_a_count() {
    // Most of the nodes a document may have, each block with a negative hysteresis.
    let blocks = 22_000;
    let cxf = with_blocks(blocks, "Reals.GreaterThreshold", "h", &real("-1.0"));
    let run = import_hostile("many_values", &cxf, &[]);
    let lines: Vec<&str> = stderr(&run).lines().collect();
    assert_eq!(lines.len(), 12);
    for (index, line) in lines[..10].iter().enumerate() {
        let named = format!("in.cxf.json: warning[parameter-out-of-range] b{index}.h: ");
        assert!(line.starts_with(&named), "{line}");
    }
    assert_eq!(
        lines[10],
        "in.cxf.json: 21990 more not shown; oce validate lists them all"
    );
    assert!(lines[11].ends_with(": 22000 error finding(s)"), "{lines:?}");
}

#[test]
fn ten_findings_are_all_shown_and_an_eleventh_is_counted() {
    for (blocks, more) in [(10, None), (11, Some("in.cxf.json: 1 more not shown; "))] {
        let cxf = with_blocks(blocks, "Reals.GreaterThreshold", "h", &real("-1.0"));
        let run = import_hostile(&format!("{blocks}_values"), &cxf, &[]);
        let lines: Vec<&str> = stderr(&run).lines().collect();
        assert_eq!(lines.len(), 11 + usize::from(more.is_some()), "{lines:?}");
        assert_eq!(more.is_some(), lines[10].contains("not shown"));
        assert!(more.is_none_or(|more| lines[10].starts_with(more)));
    }
}

#[test]
fn a_very_long_name_is_cut() {
    // The class path is quoted in the detail. A word of the text form takes at most 256 bytes, so
    // this path is long by its words.
    let class = format!("Reals{}", format!(".{}", "K".repeat(250)).repeat(15));
    for (form, flags) in [("text", &[][..]), ("wire", &["--wire"][..])] {
        let cxf = with_blocks(12, &class, "k", &real("1.0"));
        let run = import_hostile(&format!("long_name_{form}"), &cxf, flags);
        let lines: Vec<&str> = stderr(&run).lines().collect();
        assert_eq!(lines.len(), 12, "{lines:?}");
        assert!(lines[0].contains("warning[class-not-found] b0: "));
        for line in &lines[..10] {
            assert!(line.ends_with('…') && line.len() < 560, "{line}");
        }
        // The document has each name whole.
        assert!(run.stdout.len() > 12 * class.len(), "{form}");
        // At the bound, not only below it: the text is ASCII up to the mark.
        for (index, line) in lines[..10].iter().enumerate() {
            let named = format!("in.cxf.json: warning[class-not-found] b{index}: ");
            let detail = line.strip_prefix(&named).expect("the subject is whole");
            assert_eq!(detail.len(), 480, "{detail}");
        }
    }
    // A block and a parameter, each shorter than the bound, whose subject is not.
    let (block, parameter) = ("b".repeat(121), "p".repeat(121));
    let one = with_blocks(1, "Reals.GreaterThreshold", &parameter, &real("1.0"));
    let one = String::from_utf8(one)
        .expect("UTF-8")
        .replace(&format!("{ROOT}.b0"), &format!("{ROOT}.{block}"));
    let run = import_hostile("long_subject", one.as_bytes(), &[]);
    let line = stderr(&run).lines().next().expect("a warning");
    let rest = line
        .strip_prefix("in.cxf.json: warning[unknown-parameter] ")
        .unwrap_or_else(|| panic!("{line}"));
    let (subject, _) = rest.split_once(": ").expect("a subject and a detail");
    assert_eq!(subject, format!("{block}.{}…", "p".repeat(160 - 122 - 3)));
    assert_eq!(subject.len(), 160);
}

/// The importer refuses an invisible character in every name and value it reads, so the one string
/// here that can hold one is the caller's file name.
#[cfg(unix)]
#[test]
fn a_file_name_that_would_move_the_cursor_is_escaped() {
    let dir = scratch("import_warning_escapes");
    let name = "a\u{1b}[2J\n\u{202e}.jsonld";
    std::fs::write(dir.join(name), threshold("-1.0")).expect("write");
    let run = oce_in(&dir, &["import", name], b"");
    assert_eq!(run.code, 0, "{}", stderr(&run));
    let lines: Vec<&str> = stderr(&run).lines().collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    let escaped = "a\\u{001B}[2J\\u{000A}\\u{202E}.jsonld: warning";
    assert!(lines.iter().all(|line| line.contains(escaped)), "{lines:?}");
    let visible = |c| !oce_api::is_cxf_invisible(c);
    assert!(lines.iter().all(|line| line.chars().all(visible)));
}

#[test]
fn widths_past_every_resource_limit_are_named_without_being_built() {
    // Each block asks for 1,048,576 inputs. The validator stops at the sequence's own limit.
    let cxf = with_blocks(20_000, "Reals.MultiSum", "nin", &json!(1_048_576));
    let run = import_hostile("wide_blocks", &cxf, &[]);
    assert!(
        stderr(&run).contains("warning[resource-limit-exceeded] "),
        "{}",
        stderr(&run)
    );
}
