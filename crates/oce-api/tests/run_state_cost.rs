//! What a run state of the whole budget costs the engine that holds it, in requested bytes (issue
//! #1471). `docs/host-responsibilities.md` states each figure as a number of state arenas: checked
//! execution, the default, keeps a second arena for the frame it is computing beside the live one.

use allocation_counter::measure;
use oce_api::{Engine, Value};

/// The words of a run state budget, in bytes.
const ARENA: u64 = oce_graph::MAX_STATE_WORDS as u64 * 8;

/// A `TriggeredMovingMean` whose window fills the run state budget but for a few words.
const WINDOW: &str = r#"{"@context":{"S231":"http://data.ashrae.org/S231#"},"@graph":[
{"@id":"urn:M","@type":"S231:Block","S231:containsBlock":{"@id":"urn:w"},"S231:hasInput":[{"@id":"urn:M.u"},{"@id":"urn:M.t"}],"S231:hasOutput":{"@id":"urn:M.y"}},
{"@id":"urn:M.u","@type":"S231:RealInput","S231:isConnectedTo":{"@id":"urn:w.u"}},
{"@id":"urn:M.t","@type":"S231:BooleanInput","S231:isConnectedTo":{"@id":"urn:w.trigger"}},
{"@id":"urn:M.y","@type":"S231:RealOutput"},
{"@id":"urn:w","@type":"http://example.org#Buildings.Controls.OBC.CDL.Discrete.TriggeredMovingMean","S231:hasParameter":{"@id":"urn:w.n"},"S231:hasInput":[{"@id":"urn:w.u"},{"@id":"urn:w.trigger"}],"S231:hasOutput":{"@id":"urn:w.y"}},
{"@id":"urn:w.n","S231:value":4194300},
{"@id":"urn:w.u","@type":"S231:RealInput"},
{"@id":"urn:w.trigger","@type":"S231:BooleanInput"},
{"@id":"urn:w.y","@type":"S231:RealOutput","S231:isConnectedTo":{"@id":"urn:M.y"}}]}"#;

/// `bytes` is `arenas` arenas, and at most 256 KiB more for all the rest.
fn assert_arenas(what: &str, bytes: u64, arenas: u64) {
    let about = arenas * ARENA - 1_024..=arenas * ARENA + 256 * 1_024;
    assert!(
        about.contains(&bytes),
        "{what}: {bytes}, not {arenas} arenas"
    );
}

#[test]
fn a_run_state_is_held_twice_and_a_second_program_beside_it() {
    let mut engine = Engine::new();
    let load = measure(|| {
        let _ = engine.load_cxf(WINDOW.as_bytes()).expect("loads");
    });
    assert_arenas("held after a load", load.bytes_current as u64, 2);
    assert_arenas("the load", load.bytes_max, 2);
    // Each of these is above what the engine holds already.
    let blob = measure(|| {
        let _ = engine.compile_blob().expect("compiles");
    });
    assert_arenas("a blob, above the program", blob.bytes_max, 1);
    let reload = measure(|| {
        let _ = engine.load_cxf(WINDOW.as_bytes()).expect("loads again");
    });
    assert_arenas("a reload, above the program", reload.bytes_max, 2);
    engine.halt().expect("halts");
    engine
        .set_param("urn:w.n", Value::Integer(4_194_299))
        .expect("a window one shorter");
    let resume = measure(|| {
        let _ = engine.resume().expect("resumes");
    });
    assert_arenas(
        "a resume with an edit, above the program",
        resume.bytes_max,
        2,
    );
}
