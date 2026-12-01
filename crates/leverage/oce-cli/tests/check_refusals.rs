//! `oce check`'s refusals of hostile input through the built binary (check note
//! `docs/design/check.md`, "Test plan", item 1): an over-size file refused from its metadata
//! before a byte is read, in each form, an over-size stdin cut off one byte past its bound, and
//! binary junk, a line too long and nesting too deep refused by the text and wire readers. Each
//! is exit 2 with one typed error, nothing on stderr, `form` set, no `stages` (no validation stage
//! ran) and no load key. The large inputs are made here, as sparse files or in memory; none is
//! checked in.

mod support;

use std::fs::File;

use oce_api::MAX_CXF_BYTES;
use oce_author::{MAX_LINE_BYTES, MAX_TEXT_BYTES, MAX_WIRE_BYTES, MAX_WIRE_DEPTH};
use serde_json::Value;
use support::{CHECK_LOAD_KEYS as LOAD_KEYS, Run, oce_in, scratch};

/// The run's one error, after checking the shape every refusal here shares: exit 2, nothing on
/// stderr, `form` as given, no `stages` and no load key.
fn refused(run: &Run, form: &str) -> Value {
    assert_eq!(run.code, 2, "{}", run.transcript());
    assert!(run.stderr.is_empty(), "{}", run.transcript());
    let report = run.report();
    assert_eq!(report["command"], "check");
    assert_eq!(report["form"], form, "{}", run.transcript());
    assert!(report.get("stages").is_none(), "{}", run.transcript());
    for key in LOAD_KEYS {
        assert!(report.get(key).is_none(), "{key}");
    }
    let errors = report["errors"].as_array().expect("errors");
    assert_eq!(errors.len(), 1, "{}", run.transcript());
    errors[0].clone()
}

#[test]
fn an_over_size_file_is_refused_from_its_metadata_in_each_form() {
    let dir = scratch("check_over_size");
    for (name, form, bound) in [
        ("big.oce", "text", MAX_TEXT_BYTES),
        ("big.json", "wire", MAX_WIRE_BYTES),
        ("big.jsonld", "cxf", MAX_CXF_BYTES),
        ("big.cxf.json", "cxf", MAX_CXF_BYTES),
    ] {
        // A sparse file one byte over its form's bound: its size is in the metadata, no data.
        let size = u64::try_from(bound + 1).expect("small");
        File::create(dir.join(name))
            .and_then(|file| file.set_len(size))
            .expect("create a sparse file");
        let error = refused(&oce_in(&dir, &["check", name], b""), form);
        assert_eq!(error["code"], "input-too-large", "{name}");
        assert_eq!(
            error["detail"],
            format!("the input is {size} bytes; at most {bound} are read"),
            "{name}"
        );
    }
}

#[test]
fn an_over_size_stdin_is_cut_off_one_byte_past_its_bound() {
    let dir = scratch("check_stdin_over");
    for (form, bound) in [("text", MAX_TEXT_BYTES), ("cxf", MAX_CXF_BYTES)] {
        let over = vec![b' '; bound + 1];
        let run = oce_in(&dir, &["check", "-", "--from", form], &over);
        let error = refused(&run, form);
        assert_eq!(error["code"], "input-too-large");
        assert_eq!(
            error["detail"],
            format!("the input is larger than {bound} bytes")
        );
    }
}

#[test]
fn junk_a_long_line_and_deep_nesting_are_refused_by_the_readers() {
    let dir = scratch("check_junk");
    let junk: Vec<u8> = (0..4096u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    let long_line = format!(
        "sequence s\nderived_from none\n# {}\n",
        "x".repeat(MAX_LINE_BYTES + 1)
    );
    let depth = MAX_WIRE_DEPTH + 4;
    let deep = format!(
        "{{\"sequence\": {}{}}}",
        "[".repeat(depth),
        "]".repeat(depth)
    );
    let cases: [(&str, &[u8], &str, &str); 4] = [
        ("junk.oce", &junk, "text", "not-utf8"),
        ("junk.json", &junk, "wire", "not-utf8"),
        ("long.oce", long_line.as_bytes(), "text", "line-too-long"),
        ("deep.json", deep.as_bytes(), "wire", "nesting-too-deep"),
    ];
    for (name, bytes, form, code) in cases {
        std::fs::write(dir.join(name), bytes).expect("write");
        let file = refused(&oce_in(&dir, &["check", name], b""), form);
        assert_eq!(file["code"], code, "{name}");
        let stdin = refused(&oce_in(&dir, &["check", "-", "--from", form], bytes), form);
        assert_eq!(stdin, file, "{name}: stdin and the file agree");
        // `id` refuses the same input under the same code: one pipeline.
        let id = oce_in(&dir, &["id", name], b"").report();
        assert_eq!(id["errors"][0]["code"], code, "{name}");
    }
}
