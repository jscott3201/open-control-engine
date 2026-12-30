//! Process-level counterexamples for the strict assembly canonicalization boundary.

use super::verifier_adversarial_tests::{ClaimedTempDir, copy_tree};
use crate::open_modelica_tool_artifacts::{LINE_TOOL, ToolArtifactDir};
use std::process::Stdio;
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
        .isolate(&mut std::process::Command::new("cargo"))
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

/// Whether a process has the FIFO at `path` open for reading, or waits in that `open`: a writer
/// that does not wait gets in only then. A process that waited goes on once this returns.
fn has_a_reader(path: &std::path::Path) -> bool {
    use rustix::fs::{Mode, OFlags, open};
    match open(path, OFlags::WRONLY | OFlags::NONBLOCK, Mode::empty()) {
        Ok(_) => true,
        Err(rustix::io::Errno::NXIO) => false,
        Err(other) => panic!("the FIFO cannot be probed: {other}"),
    }
}

/// Nothing ever writes to the FIFO, so an assembly that opens it like a file never ends.
///
/// The limit is a time and not a count of work (issue #1464), because a process that waits for a
/// writer does no work to count: only that it does not end tells it from one that refused. The time
/// alone does not fail the test, though. A busy machine can hold up an assembly that waits for
/// nothing, so past the limit the test fails when the FIFO has a reader, and otherwise waits on.
#[test]
fn fifo_input_fails_before_copy_without_blocking() {
    let temporary = ClaimedTempDir::new("oce-line-assembly-fifo");
    let copied = temporary.path().join("arm64");
    copy_tree(&super::fixture("arm64"), &copied);
    let log = copied.join("run-a.log");
    std::fs::remove_file(&log).unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&log)
            .status()
            .unwrap()
            .success()
    );
    let root = super::repository_root();
    let destination = temporary.path().join("assembled");
    let artifacts = ToolArtifactDir::claim(LINE_TOOL);
    let mut child = artifacts
        .isolate(&mut std::process::Command::new("sh"))
        .arg(root.join("tools/openmodelica-line-reference/line/assemble.sh"))
        .arg(&copied)
        .arg(super::fixture("amd64"))
        .arg(&destination)
        .current_dir(root)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > Duration::from_secs(5) && has_a_reader(&log) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("assembly blocked on a FIFO input");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(!status.success());
    assert!(!destination.exists());
}
