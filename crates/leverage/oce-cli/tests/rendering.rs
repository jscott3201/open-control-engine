//! The human-readable rendering on stderr never carries a format, control or separator
//! character a document wrote (GitHub #688). A wire file's strings may hold a zero-width
//! space or a line separator, and a finding quotes them: `class-not-found` names the class as written. Until
//! #688 `oce validate` and `oce emit` wrote such a string to the terminal as it was, so a wire
//! file could reorder or hide part of the line a person reads. Each is now written as a
//! `\u{…}` escape, in the engine's spelling; the JSON report on stdout still carries the string
//! exactly.

mod support;

use support::{author_fixture, crate_dir, oce};

/// A zero-width space, a line separator, a paragraph separator, a
/// soft hyphen and a byte-order mark: none is a control character, so the wire reader carries
/// every one.
const HOSTILE: &str = "\u{200b}\u{2028}\u{2029}\u{ad}\u{feff}\u{FE0F}\u{A0}";
/// The same characters as the rendering writes them.
const ESCAPED: &str = "\\u{200B}\\u{2028}\\u{2029}\\u{00AD}\\u{FEFF}\\u{FE0F}\\u{00A0}";

#[test]
fn bidi_in_a_class_is_refused_before_rendering() {
    let wire = String::from_utf8(wire_with_a_hostile_class()).unwrap();
    for spelling in ["\u{202e}", r"\u202e"] {
        let input = wire.replace(HOSTILE, spelling);
        let run = oce(
            &["validate", "-", "--from", "wire", "--render", "always"],
            input.as_bytes(),
        );
        assert_eq!(run.code, 2);
        assert_eq!(run.report()["errors"][0]["code"], "control-character");
        assert!(carries_none(std::str::from_utf8(&run.stderr).unwrap()));
    }
}

/// The worked example's wire form with a block class that carries [`HOSTILE`].
fn wire_with_a_hostile_class() -> Vec<u8> {
    let wire = std::fs::read_to_string(crate_dir().join(author_fixture("wire/econ_enable.json")))
        .expect("fixture");
    let edited = wire.replace(
        "CDL.Reals.Subtract",
        &format!("CDL.Reals.Sub{HOSTILE}tract"),
    );
    assert_ne!(edited, wire, "the fixture names CDL.Reals.Subtract");
    edited.into_bytes()
}

fn carries_none(rendered: &str) -> bool {
    !rendered
        .chars()
        .any(|c| c != '\n' && oce_api::is_cxf_invisible(c))
}

#[test]
fn wire_keys_and_type_tokens_are_bounded_and_escaped_in_both_outputs() {
    let token = format!("x\u{FE0F}{}", "a".repeat(2048));
    let wire =
        std::fs::read_to_string(crate_dir().join(author_fixture("wire/econ_enable.json"))).unwrap();
    for (code, input) in [
        ("unknown-key", format!(r#"{{"{token}":0}}"#)),
        ("duplicate-key", format!(r#"{{"{token}":0,"{token}":1}}"#)),
        ("wrong-type", {
            let mut input: serde_json::Value = serde_json::from_str(&wire).unwrap();
            input["inputs"][0]["type"] = token.clone().into();
            input.to_string()
        }),
    ] {
        let run = oce(
            &["validate", "-", "--from", "wire", "--render", "always"],
            input.as_bytes(),
        );
        assert_eq!(run.code, 2);
        let report = run.report();
        let error = &report["errors"][0];
        assert_eq!(error["code"], code, "{error}");
        for output in [
            error["detail"].as_str().unwrap(),
            std::str::from_utf8(&run.stderr).unwrap(),
        ] {
            assert!(
                output.contains("x\\u{FE0F}") && output.contains('…'),
                "{code}"
            );
            assert!(carries_none(output) && output.len() < 1024, "{code}");
        }
    }
    // A parameter's type is open to enumeration names, checked during validation.
    let input = wire.replacen("\"Real\"", &format!("\"{token}\""), 1);
    let run = oce(
        &["validate", "-", "--from", "wire", "--render", "always"],
        input.as_bytes(),
    );
    assert_eq!(run.code, 1);
    let report = run.report();
    let finding = &report["findings"][0];
    assert_eq!(finding["code"], "unknown-enum-type");
    for output in [
        finding["detail"].as_str().unwrap(),
        std::str::from_utf8(&run.stderr).unwrap(),
    ] {
        assert!(output.contains("x\\u{FE0F}") && output.contains('…'));
        assert!(carries_none(output) && output.len() < 1024);
    }
}

#[test]
fn a_finding_that_quotes_a_wire_files_class_is_rendered_with_escapes() {
    let wire = wire_with_a_hostile_class();
    for command in ["validate", "emit"] {
        let run = oce(
            &[command, "-", "--from", "wire", "--render", "always"],
            &wire,
        );
        assert_eq!(run.code, 1, "{command}: {}", run.transcript());
        // The report carries the class exactly as the file wrote it.
        let report = run.report();
        let finding = &report["findings"][0];
        assert_eq!(finding["code"], "class-not-found", "{command}");
        assert!(
            finding["detail"]
                .as_str()
                .expect("detail")
                .contains(HOSTILE),
            "{command}: the report quotes the class"
        );
        // The rendering quotes it too, every such character escaped: two lines, as written.
        let rendered = String::from_utf8(run.stderr.clone()).expect("UTF-8");
        assert!(carries_none(&rendered), "{command}: {rendered:?}");
        assert!(
            rendered.contains(&format!("CDL.Reals.Sub{ESCAPED}tract")),
            "{command}: {rendered:?}"
        );
        assert_eq!(rendered.matches('\n').count(), 2, "{command}: {rendered:?}");
    }
}

#[test]
fn a_rendering_with_nothing_to_escape_is_the_bytes_it_was() {
    // The escape touches only those characters: the pinned `--render always` transcripts of
    // every command (`validate_render_always`, `id_render_refusal`, `verify_render_always`, …)
    // did not move with it, and a clean file still renders one plain verdict line.
    let run = oce(
        &[
            "validate",
            &author_fixture("wire/econ_enable.json"),
            "--render",
            "always",
        ],
        b"",
    );
    assert_eq!(run.code, 0, "{}", run.transcript());
    assert_eq!(
        String::from_utf8_lossy(&run.stderr),
        format!(
            "oce validate {}: clean\n",
            author_fixture("wire/econ_enable.json")
        )
    );
}

#[test]
fn a_diff_rendering_that_quotes_a_wire_files_class_is_written_with_escapes() {
    // GitHub issue #668: `oce diff --render` writes `oce_diff::render_text`, which spells a
    // control character as `\u{…}` but leaves a format or separator character as it is; the CLI
    // escapes each line of it as it escapes every other rendering. The diff never validates, so
    // the class the file wrote reaches the diff's text as written.
    let wire = wire_with_a_hostile_class();
    let base = author_fixture("wire/econ_enable.json");
    let run = oce(
        &["diff", &base, "-", "--from", "wire", "--render", "always"],
        &wire,
    );
    assert_eq!(run.code, 1, "{}", run.transcript());
    // The report carries the class exactly as the file wrote it.
    assert!(
        String::from_utf8(run.stdout.clone())
            .expect("UTF-8")
            .contains(
                &serde_json::to_string(&format!("CDL.Reals.Sub{HOSTILE}tract")).expect("a string")
            ),
        "{}",
        run.transcript()
    );
    let rendered = String::from_utf8(run.stderr.clone()).expect("UTF-8");
    assert!(carries_none(&rendered), "{rendered:?}");
    assert!(
        rendered.contains(&format!("CDL.Reals.Sub{ESCAPED}tract")),
        "{rendered:?}"
    );
    // Line for line what `render_text` writes, once each line is escaped.
    let parse = |bytes: &[u8]| oce_author::from_wire_bytes(bytes).expect("the wire reads");
    let base_bytes = std::fs::read(crate_dir().join(&base)).expect("fixture");
    let diff = oce_diff::diff(
        &parse(&base_bytes),
        &parse(&wire),
        &oce_diff::DiffOptions::default(),
    );
    let text = oce_diff::render_text(&diff);
    assert!(
        text.contains(HOSTILE),
        "render_text leaves them as they are"
    );
    assert_eq!(rendered.matches('\n').count(), text.matches('\n').count());
}
