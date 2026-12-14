//! Isolated filesystem outcomes after publication, including refused rollback and cleanup.

use super::*;
use rustix::io::Errno;
use std::fs;

#[test]
fn uncertain_emit_names_the_destination_and_retained_sibling_without_success_fields() {
    use crate::commands::steps::with_adversary;
    let _serial = super::tests::COUNTER.lock().unwrap();
    let root = std::env::temp_dir().join(format!("oce-emit-recovery-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let output_dir = root.join("out\nfolder");
    fs::create_dir(&output_dir).unwrap();
    let source = root.join("source.oce");
    fs::copy("../oce-author/tests/fixtures/text/econ_enable.oce", &source).unwrap();
    let destination = output_dir.join("result.cxf.json");
    let sibling = temporary_path(&destination, peek_counter());
    let stage = sibling.clone();
    let saved = root.join("saved");
    with_adversary(Some(Box::new(move || {
        if stage.exists() && !saved.exists() {
            fs::rename(&stage, &saved).unwrap();
            fs::write(&stage, b"foreign").unwrap();
        }
    })));
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let exit = crate::run(
        [
            OsStr::new("oce"),
            OsStr::new("emit"),
            source.as_os_str(),
            OsStr::new("-o"),
            destination.as_os_str(),
        ],
        &mut crate::Streams {
            stdin: &mut std::io::empty(),
            stdout: &mut stdout,
            stderr: &mut stderr,
            stderr_is_terminal: true,
        },
    );
    with_adversary(None);
    assert_eq!(exit.code(), 2);
    let report: serde_json::Value = serde_json::from_slice(&stdout).unwrap();
    assert_eq!(report["input"], source.to_str().unwrap());
    assert_eq!(report["ok"], false);
    assert!(report.get("output").is_none() && report.get("bytes").is_none());
    assert_eq!(report["errors"][0]["code"], codes::WRITE_FAILED);
    let detail = report["errors"][0]["detail"].as_str().unwrap();
    assert!(detail.contains(&format!("destination `{}`", destination.display())));
    assert!(detail.contains(&format!(
        "sibling `{}`",
        sibling.file_name().unwrap().to_string_lossy()
    )));
    assert!(
        String::from_utf8(stderr)
            .unwrap()
            .contains(r"out\u{000A}folder")
    );
    assert!(!destination.exists());
    assert_eq!(fs::read(sibling).unwrap(), b"foreign");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn cleanup_failure_after_commit_or_rollback_keeps_both_entries() {
    let root = std::env::temp_dir().join(format!("oce-cleanup-{}", std::process::id()));
    let target = OsStr::new("target");
    let temp = OsStr::new("sibling");
    for matched in [true, false] {
        fs::create_dir(&root).unwrap();
        let dir = Directory::open(&root).unwrap();
        fs::write(root.join(target), b"formatted").unwrap();
        fs::write(root.join(temp), b"displaced").unwrap();
        fs::write(root.join("original"), b"read").unwrap();
        let formatted = dir.entry(target, false).unwrap().identity;
        let read = dir
            .entry(
                if matched {
                    temp
                } else {
                    OsStr::new("original")
                },
                false,
            )
            .unwrap();
        let mut cleanup_called = false;
        let result = finish_exchange(
            &dir,
            temp,
            target,
            read,
            formatted,
            |_, _, _| {
                assert!(!matched);
                fs::rename(root.join(target), root.join("saved")).unwrap();
                fs::rename(root.join(temp), root.join(target)).unwrap();
                fs::rename(root.join("saved"), root.join(temp)).unwrap();
                Ok(())
            },
            |directory, leaf, expected| {
                cleanup_called = true;
                assert_eq!(leaf, temp);
                assert_eq!(expected, if matched { read.identity } else { formatted });
                assert_eq!(directory.entry(leaf, false).unwrap().identity, expected);
                Err(Failure::Io(ErrorKind::PermissionDenied.into()))
            },
        );
        assert!(cleanup_called && matches!(result, Err(Failure::Recovery)));
        let (new, old) = if matched {
            (target, temp)
        } else {
            (temp, target)
        };
        assert_eq!(fs::read(root.join(new)).unwrap(), b"formatted");
        assert_eq!(fs::read(root.join(old)).unwrap(), b"displaced");
        fs::remove_dir_all(&root).unwrap();
    }
}

#[test]
fn a_changed_recovery_sibling_stops_rollback_before_either_entry_is_touched() {
    use crate::commands::steps::with_adversary;
    let root = std::env::temp_dir().join(format!("oce-sibling-{}", std::process::id()));
    let target = OsStr::new("target");
    let temp = OsStr::new("sibling");
    for replaced in [false, true] {
        fs::create_dir(&root).unwrap();
        let dir = Directory::open(&root).unwrap();
        fs::write(root.join("read"), b"original").unwrap();
        fs::write(root.join(target), b"formatted").unwrap();
        fs::write(root.join(temp), b"displaced").unwrap();
        let read = dir.entry(OsStr::new("read"), false).unwrap();
        let formatted = dir.entry(target, false).unwrap().identity;
        let sibling = root.join(temp);
        let saved = root.join("saved");
        with_adversary(Some(Box::new(move || {
            fs::rename(&sibling, &saved).unwrap();
            if replaced {
                fs::write(&sibling, b"foreign").unwrap();
            }
        })));
        let result = finish_exchange(
            &dir,
            temp,
            target,
            read,
            formatted,
            |_, _, _| panic!("the displaced entry was no longer there"),
            |_, _, _| panic!("no cleanup when rollback is uncertain"),
        );
        with_adversary(None);
        assert!(matches!(result, Err(Failure::Recovery)));
        assert_eq!(fs::read(root.join(target)).unwrap(), b"formatted");
        assert_eq!(fs::read(root.join("saved")).unwrap(), b"displaced");
        if replaced {
            assert_eq!(fs::read(root.join(temp)).unwrap(), b"foreign");
        } else {
            assert!(!root.join(temp).exists());
        }
        fs::remove_dir_all(&root).unwrap();
    }
}

#[test]
fn uncertain_publication_or_unconfirmed_rollback_never_reaches_cleanup() {
    let root = std::env::temp_dir().join(format!("oce-uncertain-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dir = Directory::open(&root).unwrap();
    let target = OsStr::new("target");
    let temp = OsStr::new("sibling");
    fs::write(root.join(temp), b"displaced").unwrap();
    fs::write(root.join(target), b"later").unwrap();
    fs::write(root.join("formatted"), b"formatted").unwrap();
    let read = dir.entry(temp, false).unwrap();
    let formatted = dir.entry(OsStr::new("formatted"), false).unwrap();
    let refused = finish_exchange(
        &dir,
        temp,
        target,
        read,
        formatted.identity,
        |_, _, _| panic!("no rollback of an unexpected destination"),
        |_, _, _| panic!("cannot discard the original"),
    );
    assert!(matches!(refused, Err(Failure::Recovery)));
    let mut attempted = false;
    let refused = finish_exchange(
        &dir,
        temp,
        target,
        formatted,
        dir.entry(target, false).unwrap().identity,
        |_, _, _| {
            attempted = true;
            Ok(())
        },
        |_, _, _| panic!("rollback reported success without restoring the displaced entry"),
    );
    assert!(attempted && matches!(refused, Err(Failure::Recovery)));
    assert_eq!(fs::read(root.join(temp)).unwrap(), b"displaced");
    assert_eq!(fs::read(root.join(target)).unwrap(), b"later");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn unsupported_exchange_is_distinct_from_operational_failure() {
    for error in [Errno::INVAL, Errno::NOTSUP, Errno::OPNOTSUPP, Errno::NOSYS] {
        assert!(unsupported(error));
    }
    for error in [Errno::ACCESS, Errno::NOENT, Errno::IO, Errno::PERM] {
        assert!(!unsupported(error));
    }
}

#[test]
fn unsupported_exchange_rechecks_the_target_before_plain_rename() {
    let _serial = super::tests::COUNTER.lock().unwrap();
    let root = std::env::temp_dir().join(format!("oce-fallback-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dir = Directory::open(&root).unwrap();
    let target = OsStr::new("target");
    let path = root.join(target);
    for changed in [false, true] {
        fs::write(&path, b"original").unwrap();
        let (_original, read) = dir.read(target, false).unwrap();
        let plan = Plan {
            destination: Some(&path),
            lend: Lend::Read(read.mode),
            unchanged: Some(read),
            made: &[],
        };
        let mut attempted = false;
        let result = write_with(&dir, target, b"formatted", &plan, |_, staged, name| {
            attempted = true;
            assert_eq!(name, target);
            assert_eq!(fs::read(root.join(staged)).unwrap(), b"formatted");
            if changed {
                // The first check has passed. A different regular file of the same size
                // now occupies the target before the unsupported-operation fallback.
                let other = root.join("other");
                fs::write(&other, b"replaced").unwrap();
                fs::rename(other, &path).unwrap();
            }
            Err(Errno::NOTSUP)
        });
        assert!(attempted);
        if changed {
            let (code, detail) = result.unwrap_err();
            assert_eq!(code, codes::WRITE_FAILED);
            assert!(detail.contains("changed after it was read"));
            assert_eq!(fs::read(&path).unwrap(), b"replaced");
        } else {
            result.unwrap();
            assert_eq!(fs::read(&path).unwrap(), b"formatted");
            assert_ne!(dir.entry(target, false).unwrap().identity, read.identity);
        }
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rollback_errors_and_foreign_cleanup_entries_preserve_data() {
    let root = std::env::temp_dir().join(format!("oce-recovery-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dir = Directory::open(&root).unwrap();
    let target = OsStr::new("target");
    let temp = OsStr::new("displaced");
    fs::write(root.join("read"), b"original").unwrap();
    let read = dir.entry(OsStr::new("read"), false).unwrap();
    fs::write(root.join(target), b"formatted").unwrap();
    let formatted = dir.entry(target, false).unwrap().identity;
    fs::write(root.join(temp), b"other").unwrap();
    let result = finish_exchange(
        &dir,
        temp,
        target,
        read,
        formatted,
        |_, _, _| Err(Errno::IO),
        remove,
    );
    assert!(matches!(result, Err(Failure::Recovery)));
    assert_eq!(fs::read(root.join(temp)).unwrap(), b"other");
    assert_eq!(fs::read(root.join(target)).unwrap(), b"formatted");

    // Even if the rollback reports success, only our own temporary may be unlinked.
    let result = finish_exchange(
        &dir,
        temp,
        target,
        read,
        formatted,
        |_, _, _| {
            fs::rename(root.join(target), root.join("saved")).unwrap();
            fs::rename(root.join(temp), root.join(target)).unwrap();
            fs::write(root.join(temp), b"foreign").unwrap();
            Ok(())
        },
        remove,
    );
    assert!(matches!(result, Err(Failure::Recovery)));
    assert_eq!(fs::read(root.join(temp)).unwrap(), b"foreign");
    assert_eq!(fs::read(root.join(target)).unwrap(), b"other");
    fs::remove_file(root.join(temp)).unwrap();
    let missing = finish_exchange(
        &dir,
        temp,
        target,
        read,
        formatted,
        |_, _, _| panic!("no rollback without metadata"),
        remove,
    );
    assert!(matches!(missing, Err(Failure::Recovery)));
    assert_eq!(fs::read(root.join(target)).unwrap(), b"other");
    fs::remove_dir_all(root).unwrap();
}
