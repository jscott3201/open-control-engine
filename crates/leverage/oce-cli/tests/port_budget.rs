//! Authored inputs stop at stage 1, before writing CXF or loading an engine.

mod support;

use serde_json::json;
use support::oce;

#[test]
fn oversized_port_sets_are_author_findings_in_text_and_wire() {
    let text = "sequence seq\nderived_from none\nblock wide = CDL.Reals.Sort(nin = 32768)\n";
    let wire = oce_author::to_wire_string(&oce_author::parse_text(text).unwrap()).unwrap();
    for (form, input) in [("text", text), ("wire", wire.as_str())] {
        let author = oce(
            &["validate", "--author-side", "-", "--from", form],
            input.as_bytes(),
        );
        assert_eq!(author.code, 1);
        assert_eq!(
            author.report()["findings"][0]["code"],
            "resource-limit-exceeded"
        );
        for verb in ["validate", "emit", "check", "points", "doc", "id"] {
            let run = oce(&[verb, "-", "--from", form], input.as_bytes());
            assert_eq!(
                run.code,
                if verb == "id" { 2 } else { 1 },
                "{}",
                run.transcript()
            );
            let report = run.report();
            assert_eq!(report["stages"], json!(["author"]), "{report}");
            assert_eq!(report["findings"][0]["code"], "resource-limit-exceeded");
            assert_eq!(report["findings"][0]["subject"], "wide");
            if verb == "id" {
                assert_eq!(report["errors"][0]["code"], "not-loadable");
            }
        }
    }
}
