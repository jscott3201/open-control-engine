//! Isolated filesystem outcomes after publication, including refused rollback and cleanup.

use super::*;
use rustix::io::Errno;
use std::fs;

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
    let result = finish_exchange(&dir, temp, target, read, formatted, |_, _, _| {
        Err(Errno::IO)
    });
    assert!(matches!(result, Err(Failure::Recovery)));
    assert_eq!(fs::read(root.join(temp)).unwrap(), b"other");
    assert_eq!(fs::read(root.join(target)).unwrap(), b"formatted");

    // Even if the rollback reports success, only our own temporary may be unlinked.
    let result = finish_exchange(&dir, temp, target, read, formatted, |_, _, _| {
        fs::rename(root.join(target), root.join("saved")).unwrap();
        fs::rename(root.join(temp), root.join(target)).unwrap();
        fs::write(root.join(temp), b"foreign").unwrap();
        Ok(())
    });
    assert!(matches!(result, Err(Failure::Recovery)));
    assert_eq!(fs::read(root.join(temp)).unwrap(), b"foreign");
    assert_eq!(fs::read(root.join(target)).unwrap(), b"other");
    fs::remove_file(root.join(temp)).unwrap();
    let missing = finish_exchange(&dir, temp, target, read, formatted, |_, _, _| {
        panic!("no rollback without metadata")
    });
    assert!(matches!(missing, Err(Failure::Recovery)));
    assert_eq!(fs::read(root.join(target)).unwrap(), b"other");
    fs::remove_dir_all(root).unwrap();
}
