//! Process-level counterexamples for the strict assembly canonicalization boundary.

use super::verifier_adversarial_tests::{ClaimedTempDir, copy_tree};
use crate::open_modelica_tool_artifacts::{LINE_TOOL, ToolArtifactDir};
use std::os::fd::OwnedFd;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn assert_strict_boundary_rejects(label: &str, mutate: impl FnOnce(&mut Vec<u8>), expected: &str) {
    let temporary = ClaimedTempDir::new(&format!("oce-line-assembly-{label}"));
    let copied = temporary.path().join("arm64");
    copy_tree(&super::fixture("arm64"), &copied);
    let raw = copied.join("line-run-a.raw.csv");
    let mut bytes = std::fs::read(&raw).unwrap();
    mutate(&mut bytes);
    std::fs::write(raw, bytes).unwrap();
    let root = super::repository_root();
    let artifacts = ToolArtifactDir::claim(LINE_TOOL);
    let output = artifacts
        .isolate(&mut Command::new("cargo"))
        .args(["run", "--manifest-path"])
        .arg(root.join("tools/openmodelica-line-reference/Cargo.toml"))
        .args([
            "--offline",
            "--locked",
            "--quiet",
            "--",
            "verify-architecture-canonical",
        ])
        .arg(&copied)
        .current_dir(root)
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .unwrap();
    assert!(!output.status.success(), "{label}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(expected),
        "{label}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn numeric_cell_over_128_bytes_is_refused_before_assembly() {
    assert_strict_boundary_rejects(
        "long-cell",
        |bytes| {
            let body = String::from_utf8(bytes.clone()).unwrap();
            *bytes = body
                .replacen("0,1.25,", &format!("0,{},", "1".repeat(129)), 1)
                .into_bytes();
        },
        "CellType",
    );
}

#[test]
fn crlf_raw_records_are_refused_before_assembly() {
    assert_strict_boundary_rejects(
        "crlf",
        |bytes| {
            *bytes = String::from_utf8(bytes.clone())
                .unwrap()
                .replace('\n', "\r\n")
                .into_bytes();
        },
        "CsvSyntax",
    );
}

#[test]
fn missing_final_lf_is_refused_before_assembly() {
    assert_strict_boundary_rejects(
        "missing-final-lf",
        |bytes| {
            assert_eq!(bytes.pop(), Some(b'\n'));
        },
        "CsvSyntax",
    );
}

/// A script in a process group of its own. Dropping it kills the group, so that no process the
/// script started outlives the test, whether the test passes, fails or panics.
struct Script(Child);

impl Drop for Script {
    fn drop(&mut self) {
        // The script alone would not do: a child of it that waits on a FIFO waits on without it.
        // An empty group is an error of `kill`, and the usual case.
        let _ = Command::new("sh")
            .args(["-c", "kill -s KILL -- \"-$1\"", "sh"])
            .arg(self.0.id().to_string())
            .stderr(Stdio::null())
            .status();
        let _ = self.0.wait();
    }
}

/// The writing end of the FIFO at `path`, if a process has it open for reading or waits in that
/// `open`: a writer that does not wait gets in only then.
fn writer_beside_a_reader(path: &Path) -> Option<OwnedFd> {
    use rustix::fs::{Mode, OFlags, open};
    let flags = OFlags::WRONLY | OFlags::NONBLOCK | OFlags::CLOEXEC;
    match open(path, flags, Mode::empty()) {
        Ok(writer) => Some(writer),
        Err(rustix::io::Errno::NXIO) => None,
        Err(other) => panic!("the FIFO cannot be probed: {other}"),
    }
}

/// Whether two probes in a row, half a second apart, both find a reader. One is not enough: the
/// assembly opens each entry for an instant, without waiting, to see what it is. The first probe
/// stays open for the second, because a reader that waits would otherwise meet the end of the file
/// and go on.
fn a_reader_stays(path: &Path) -> bool {
    let Some(_writer) = writer_beside_a_reader(path) else {
        return false;
    };
    std::thread::sleep(Duration::from_millis(500));
    writer_beside_a_reader(path).is_some()
}

/// When the test starts to look for a reader of the FIFO.
const READER_LIMIT: Duration = Duration::from_secs(5);
/// When it gives up on an assembly that has not ended and has no reader, as one that waits to write
/// to the FIFO. An assembly that refuses the FIFO ends in a small part of a second.
const OUTER_LIMIT: Duration = Duration::from_secs(60);

/// Nothing ever writes to the FIFO, so an assembly that opens it like a file never ends.
///
/// The limits are times and not counts of work (issue #1464), because a process that waits for the
/// other end does no work to count: only that it does not end tells it from one that refused. The
/// first alone does not fail the test, though. A busy machine can hold up an assembly that waits
/// for nothing, so past it the test fails when a reader stays at the FIFO, and otherwise waits on
/// until the outer limit.
#[test]
fn fifo_input_fails_before_copy_without_blocking() {
    let temporary = ClaimedTempDir::new("oce-line-assembly-fifo");
    let copied = temporary.path().join("arm64");
    copy_tree(&super::fixture("arm64"), &copied);
    let log = copied.join("run-a.log");
    std::fs::remove_file(&log).unwrap();
    assert!(Command::new("mkfifo").arg(&log).status().unwrap().success());
    let root = super::repository_root();
    let destination = temporary.path().join("assembled");
    let artifacts = ToolArtifactDir::claim(LINE_TOOL);
    let mut script = Script(
        artifacts
            .isolate(&mut Command::new("sh"))
            .arg(root.join("tools/openmodelica-line-reference/line/assemble.sh"))
            .arg(&copied)
            .arg(super::fixture("amd64"))
            .arg(&destination)
            .current_dir(root)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap(),
    );
    let started = Instant::now();
    let status = loop {
        if let Some(status) = script.0.try_wait().unwrap() {
            break status;
        }
        let elapsed = started.elapsed();
        assert!(
            elapsed <= READER_LIMIT || !a_reader_stays(&log),
            "assembly blocked on a FIFO input"
        );
        assert!(
            elapsed <= OUTER_LIMIT,
            "assembly has not ended after {OUTER_LIMIT:?}, and nothing reads the FIFO input: it may \
             wait to write to it"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(!status.success());
    assert!(!destination.exists());
}
