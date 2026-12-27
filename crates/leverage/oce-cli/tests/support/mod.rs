//! Shared test support: run the built `oce` binary and compare its runs with goldens.
//!
//! Every run starts in the crate directory, so inputs are named by relative paths (the fixtures
//! of `oce-author` are referenced in place, `../oce-author/tests/fixtures/...`) and no absolute
//! path can reach an output. Goldens regenerate only with `OCE_BLESS_CLI=1` (the repository's one
//! truthiness policy, `oce-bless`).

#![allow(dead_code)]

pub mod building33;
pub mod commission;
pub mod cxf_edit;
pub mod diff_inputs;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use oce_api::{CatalogDefault, ClassMetadata, ValueType};

/// The golden switch.
pub const BLESS_VAR: &str = "OCE_BLESS_CLI";

/// Preserve the vector set's relative mutant paths in a scratch copy.
pub fn copy_library_mutants(from: &Path, dir: &Path) {
    let target = dir.join("mutants");
    std::fs::create_dir(&target).expect("mutants directory");
    for entry in std::fs::read_dir(from.join("mutants")).expect("library mutants") {
        let entry = entry.expect("mutant");
        std::fs::copy(entry.path(), target.join(entry.file_name())).expect("copy mutant");
    }
}

/// One finished run of the binary.
#[derive(Debug)]
pub struct Run {
    /// The exit status.
    pub code: i32,
    /// Everything written to stdout.
    pub stdout: Vec<u8>,
    /// Everything written to stderr.
    pub stderr: Vec<u8>,
}

impl Run {
    /// stdout as UTF-8 (panics in the test on anything else).
    pub fn stdout_text(&self) -> &str {
        std::str::from_utf8(&self.stdout).expect("stdout is UTF-8")
    }

    /// stdout parsed as one JSON report.
    pub fn report(&self) -> serde_json::Value {
        serde_json::from_slice(&self.stdout).expect("stdout is one JSON document")
    }

    /// The run as the golden spells it: the exit status, then stdout, then stderr.
    pub fn transcript(&self) -> String {
        format!(
            "exit: {}\n--- stdout\n{}--- stderr\n{}",
            self.code,
            String::from_utf8_lossy(&self.stdout),
            String::from_utf8_lossy(&self.stderr)
        )
    }
}

/// The crate directory every run starts in.
pub fn crate_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Run `oce` with `args` in `dir`, feeding `stdin`.
pub fn oce_in(dir: &Path, args: &[&str], stdin: &[u8]) -> Run {
    let mut child = Command::new(env!("CARGO_BIN_EXE_oce"))
        .args(args)
        .current_dir(dir)
        .env_remove(BLESS_VAR)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the oce binary starts");
    let mut pipe = child.stdin.take().expect("stdin is piped");
    // The binary may stop reading early (a refused over-size stdin); a broken pipe is expected.
    let _ = pipe.write_all(stdin);
    drop(pipe);
    let output = child.wait_with_output().expect("the oce binary finishes");
    Run {
        code: output
            .status
            .code()
            .expect("the binary exits with a status"),
        stdout: output.stdout,
        stderr: output.stderr,
    }
}

/// Run `oce` with `args` in `dir` with `stdin` opened on the file `stdin_file` (as a shell's
/// `< file` does), not on a pipe.
pub fn oce_in_with_stdin_file(dir: &Path, args: &[&str], stdin_file: &Path) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_oce"))
        .args(args)
        .current_dir(dir)
        .env_remove(BLESS_VAR)
        .stdin(Stdio::from(
            std::fs::File::open(stdin_file).expect("the stdin file opens"),
        ))
        .output()
        .expect("the oce binary runs");
    Run {
        code: output
            .status
            .code()
            .expect("the binary exits with a status"),
        stdout: output.stdout,
        stderr: output.stderr,
    }
}

/// Run `oce` with `args` in `dir`, killing it if it has not finished after `guard`. The guard
/// catches a run that would never return (a regression that blocks on a named pipe, say) so the
/// test fails instead of hanging; it is a hang guard, never an assertion on speed, and is meant to
/// be far longer than any run takes.
pub fn oce_in_guarded(dir: &Path, args: &[&str], guard: std::time::Duration) -> Run {
    use std::io::Read;
    let mut child = Command::new(env!("CARGO_BIN_EXE_oce"))
        .args(args)
        .current_dir(dir)
        .env_remove(BLESS_VAR)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the oce binary starts");
    // Drained on their own threads, so a full pipe never looks like a hang.
    let drain = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            bytes
        })
    };
    let stdout = drain(Box::new(child.stdout.take().expect("stdout is piped")));
    let stderr = drain(Box::new(child.stderr.take().expect("stderr is piped")));
    let started = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().expect("the child can be polled") {
            break status;
        }
        if started.elapsed() > guard {
            let _ = child.kill();
            let _ = child.wait();
            panic!("oce {args:?} did not finish: it hung");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    Run {
        code: status.code().expect("the binary exits with a status"),
        stdout: stdout.join().expect("stdout drained"),
        stderr: stderr.join().expect("stderr drained"),
    }
}

/// Run `oce` with `args` in the crate directory.
pub fn oce(args: &[&str], stdin: &[u8]) -> Run {
    oce_in(crate_dir(), args, stdin)
}

/// A fixture of `oce-author`, referenced in place, as a path relative to the crate directory.
pub fn author_fixture(relative: &str) -> String {
    format!("../oce-author/tests/fixtures/{relative}")
}

/// This crate's own input fixture, relative to the crate directory.
pub fn input(name: &str) -> String {
    format!("tests/fixtures/inputs/{name}")
}

/// The directories whose files `emit`, `id` and `check` are held to each other over:
/// `oce-author`'s text, wire and note fixtures and this crate's inputs (vector files and plain
/// text included).
pub const AUTHORED_FIXTURE_DIRS: [&str; 4] = [
    "../oce-author/tests/fixtures/text",
    "../oce-author/tests/fixtures/wire",
    "../oce-author/tests/fixtures/note",
    "tests/fixtures/inputs",
];

/// Every file under the [`AUTHORED_FIXTURE_DIRS`], sorted within each directory.
pub fn authored_fixtures() -> Vec<String> {
    let mut found = Vec::new();
    for dir in AUTHORED_FIXTURE_DIRS {
        files_under(dir, &mut found);
    }
    found
}

/// Every file under `dir` (relative to the crate directory), sorted, dot files left out.
pub fn files_under(dir: &str, found: &mut Vec<String>) {
    let mut entries: Vec<_> = std::fs::read_dir(crate_dir().join(dir))
        .unwrap_or_else(|_| panic!("directory {dir}"))
        .map(|entry| entry.expect("entry"))
        .collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = format!("{dir}/{name}");
        if entry.file_type().expect("file type").is_dir() {
            files_under(&path, found);
        } else if !name.starts_with('.') {
            found.push(path);
        }
    }
}

/// Every git-tracked `.jsonld` and `.cxf.json` under `crates/`, as sorted repository-relative
/// paths (from the crate directory, each is `../../../` and the path). `third_party/` is not
/// walked: the vendored tree moves with a pin advance, which must not move a leverage test. The
/// corpus is `git ls-files`, as in `oce-cxf`'s `parameter_grounding_corpus`, so an untracked
/// local file cannot join it.
pub fn tracked_cxf_documents() -> Vec<String> {
    let output = Command::new("git")
        .args(["ls-files", "-z", "--", "crates"])
        .current_dir(crate_dir().join("../../.."))
        .output()
        .expect("enumerate the tracked files");
    assert!(output.status.success(), "git ls-files failed");
    let mut paths: Vec<String> = output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8(path.to_vec()).expect("a tracked path is UTF-8"))
        .filter(|path| path.ends_with(".jsonld") || path.ends_with(".cxf.json"))
        .collect();
    paths.sort();
    paths
}

/// The keys only a `check` report of a loaded document carries (exit 0). The crate's unit tests
/// hold `check.rs`'s own list to what its builder adds.
pub const CHECK_LOAD_KEYS: [&str; 7] = [
    "block_count",
    "content_id",
    "inputs",
    "load_warnings",
    "load_warnings_total",
    "outputs",
    "parameters",
];

/// The text of a sequence `big`: `u` through a chain of `blocks` `MultiplyByParameter` gains to
/// `y`. A block takes about 60 bytes as text and about 1.2 KB as CXF, so the chain is how a test
/// reaches the engine's 8 MiB document limit from a text file well under the text form's 4 MiB.
pub fn gain_chain(blocks: usize) -> String {
    let mut text = String::from("sequence big\nderived_from none\nin u : Real\nout y : Real\n");
    for i in 0..blocks {
        text.push_str(&format!(
            "block g{i} = CDL.Reals.MultiplyByParameter(k = 1.0)\n"
        ));
    }
    text.push_str("u -> g0.u\n");
    for i in 1..blocks {
        text.push_str(&format!("g{}.y -> g{i}.u\n", i - 1));
    }
    text.push_str(&format!("g{}.y -> y\n", blocks - 1));
    text
}

/// The oracle: name `cxf` in a fresh Reference engine, including models a Checked host refuses.
pub fn engine_id(cxf: &[u8]) -> String {
    let mut engine = oce_api::Engine::with_execution_mode(oce_api::ExecutionMode::Reference);
    let _ = engine.load_cxf(cxf).expect("the document loads");
    engine
        .content_id()
        .expect("a loaded model has an id")
        .to_string()
}

/// Compare `actual` with the golden at `tests/fixtures/<relative>`, or write it when blessing.
pub fn compare_or_bless(relative: &str, actual: &str) {
    let path = crate_dir().join("tests/fixtures").join(relative);
    if oce_bless::enabled(BLESS_VAR) {
        std::fs::create_dir_all(path.parent().expect("a fixture directory")).expect("mkdir");
        std::fs::write(&path, actual).expect("write golden");
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing golden {relative}; bless with {BLESS_VAR}=1"));
    assert_eq!(
        actual, expected,
        "golden {relative} differs; bless with {BLESS_VAR}=1"
    );
}

/// Run one golden case in the crate directory: check its exit status, then compare its
/// transcript with `tests/fixtures/runs/<name>.txt` (or write it when blessing).
pub fn case(name: &str, expected_exit: i32, args: &[&str], stdin: &[u8]) {
    let run = oce(args, stdin);
    assert_eq!(
        run.code,
        expected_exit,
        "{name}: exit status\n{}",
        run.transcript()
    );
    compare_or_bless(&format!("runs/{name}.txt"), &run.transcript());
}

/// Run one golden case in `dir` (a scratch directory with its inputs copied in, named by relative
/// paths): check its exit status, then compare its transcript with
/// `tests/fixtures/runs/<name>.txt` (or write it when blessing).
pub fn case_in(dir: &Path, name: &str, expected_exit: i32, args: &[&str]) {
    let run = oce_in(dir, args, b"");
    assert_eq!(
        run.code,
        expected_exit,
        "{name}: exit status\n{}",
        run.transcript()
    );
    compare_or_bless(&format!("runs/{name}.txt"), &run.transcript());
}

/// `--param` arguments that give every required scalar parameter of the class a value of its
/// type (1, `true`, a one-letter string, an enumeration's first member), so that the class
/// resolves wherever such a table satisfies its rules. A required array (the `TimeTable`
/// sources' `table_<row>_<col>`) is left out, and such a class does not resolve.
pub fn required_params(meta: &ClassMetadata) -> Vec<String> {
    meta.parameters
        .iter()
        .filter(|parameter| parameter.default == CatalogDefault::Required)
        .filter(|parameter| !parameter.name.contains('<'))
        .filter_map(|parameter| {
            let value = match parameter.value_type {
                ValueType::Real | ValueType::Integer => "1",
                ValueType::Boolean => "true",
                ValueType::String => "x",
                ValueType::Enum(id) => oce_api::enumeration_by_id(id)?.members.first()?,
            };
            Some(format!("{}={value}", parameter.name))
        })
        .collect()
}

/// `oce catalog CLASS` at [`required_params`], as text or as JSON.
pub fn describe(meta: &ClassMetadata, json: bool) -> Run {
    let params = required_params(meta);
    let mut args = vec!["catalog", meta.class_path];
    for param in &params {
        args.extend(["--param", param.as_str()]);
    }
    if json {
        args.push("--json");
    }
    oce(&args, b"")
}

/// The classes [`describe`] leaves unresolved, in catalog order.
pub const TIMETABLES: [&str; 3] = [
    "CDL.Reals.Sources.TimeTable",
    "CDL.Logical.Sources.TimeTable",
    "CDL.Integers.Sources.TimeTable",
];

/// Resolve the table separately from the scalar-only [`required_params`] fixture.
pub fn describe_timetable(path: &str, json: bool) -> Run {
    let mut args = vec![
        "catalog",
        path,
        "--param",
        "table_1_1=0",
        "--param",
        "table_1_2=1",
        "--param",
        "table_2_1=2",
        "--param",
        "table_2_2=0",
    ];
    if path != "CDL.Reals.Sources.TimeTable" {
        args.extend(["--param", "period=4"]);
    }
    if json {
        args.push("--json");
    }
    oce(&args, b"")
}

/// A scratch directory isolated from other processes sharing cargo's target, removed on drop.
pub struct ProcessScratch(PathBuf);

impl ProcessScratch {
    /// Give the layout builder a process-specific name. Use distinct names within one process.
    pub fn new(name: &str, layout: impl FnOnce(&str) -> PathBuf) -> Self {
        Self(layout(&format!("{name}-{}", std::process::id())))
    }
}

impl std::ops::Deref for ProcessScratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for ProcessScratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A fresh scratch directory for one test, under cargo's per-crate temporary directory.
pub fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("oce-cli")
        .join(name);
    // An earlier run's directory must go: a clear that fails would leave its files beside this
    // run's, and the test would read them.
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("clear the scratch directory `{name}`: {error}"),
    }
    std::fs::create_dir_all(&dir).expect("create the scratch directory");
    dir
}

/// The environment variable that lets a race test skip, with a note, on a file system that
/// refuses an atomic exchange; unset, the test fails instead, so a missing exchange never passes
/// for a race that ran (issue #771's review). CI's Linux runners (ext4) and macOS (APFS) support
/// the exchange; set it to `1` only where the file system under cargo's target directory cannot,
/// knowing the rules are then untested there.
pub const ALLOW_NO_EXCHANGE: &str = "OCE_TESTS_ALLOW_NO_EXCHANGE";

/// The answer of a race test whose atomic exchange was refused with `error`: a skip note when
/// [`ALLOW_NO_EXCHANGE`] is `1`, a failure otherwise.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn skip_without_exchange(error: rustix::io::Errno) {
    if std::env::var_os(ALLOW_NO_EXCHANGE).is_some_and(|value| value == "1") {
        #[allow(
            clippy::print_stderr,
            reason = "an explicit skip note in the test output"
        )]
        {
            eprintln!("skipped: no atomic exchange on this file system ({error:?})");
        }
        return;
    }
    panic!(
        "no atomic exchange on this file system ({error:?}): the race cannot run; set \
         {ALLOW_NO_EXCHANGE}=1 to skip it, knowing the rule is then untested here"
    );
}
