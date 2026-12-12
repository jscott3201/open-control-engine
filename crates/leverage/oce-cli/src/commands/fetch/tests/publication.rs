//! Private staging, interruption, cleanup and publication races.
use super::*;

#[cfg(unix)]
#[test]
fn setgid_parent_keeps_published_files_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("setgid");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o2700)).unwrap();
    let path = dir.join("A");
    Destination::open(&path)
        .unwrap()
        .publish(&Files::from([("mutants/x".into(), vec![1])]), deadline())
        .unwrap();
    for child in [&path, &path.join("mutants")] {
        let mode = child.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0);
        #[cfg(target_os = "linux")]
        assert_ne!(mode & 0o2000, 0);
    }
    assert_eq!(
        path.join("mutants/x")
            .metadata()
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn non_private_stage_is_refused() {
    use crate::commands::steps::with_adversary;
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("privacy");
    let path = dir.join("A");
    let dest = Destination::open(&path).unwrap();
    for mode in [0o750, 0o707] {
        let watched = dir.clone();
        with_adversary(Some(Box::new(move || {
            let stage = watched.read_dir().unwrap().next().unwrap().unwrap().path();
            fs::set_permissions(stage, fs::Permissions::from_mode(mode)).unwrap();
        })));
        let result = dest.publish(&Files::new(), deadline());
        with_adversary(None);
        let error = result.unwrap_err();
        assert_eq!(error.code, "write-failed");
        assert!(error.detail.contains("private"));
        assert_eq!(dir.read_dir().unwrap().count(), 0);
    }
    fs::remove_dir(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn cleanup_preserves_a_same_size_replacement_file() {
    let dir = scratch("replacement-file");
    let path = dir.join("A");
    let dest = Destination::open(&path).unwrap();
    let files = Files::from([("a".into(), vec![1])]);
    let error = dest
        .stage(&files, || {
            if let Some(entry) = dir.read_dir().unwrap().next() {
                let root = entry.unwrap().path().join("bundle");
                if root.join("a").exists() {
                    fs::write(root.join("other"), [2]).unwrap();
                    fs::rename(root.join("other"), root.join("a")).unwrap();
                    return Err(Error::limit("deadline"));
                }
            }
            Ok(())
        })
        .unwrap_err();
    let stage = dir.read_dir().unwrap().next().unwrap().unwrap().path();
    assert_eq!(error.code, "write-failed");
    assert!(error.detail.contains(stage.to_str().unwrap()));
    assert_eq!(fs::read(stage.join("bundle/a")).unwrap(), [2]);
    assert!(!path.exists());
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn cleanup_never_removes_a_substituted_empty_directory() {
    let dir = scratch("replacement");
    let path = dir.join("A");
    let destination = Destination::open(&path).unwrap();
    let error = destination
        .stage(&Files::new(), || {
            if let Some(entry) = dir.read_dir().unwrap().next() {
                let root = entry.unwrap().path().join("bundle");
                fs::rename(&root, root.with_file_name("original")).unwrap();
                fs::create_dir(root).unwrap();
                return Err(Error::limit("deadline"));
            }
            Ok(())
        })
        .unwrap_err();
    assert_eq!(error.code, "write-failed");
    let stage = dir.read_dir().unwrap().next().unwrap().unwrap().path();
    assert!(stage.join("bundle").is_dir());
    assert!(error.detail.contains(".oce-fetch-"));
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn changed_directories_are_preserved_and_reported_during_setup() {
    use crate::commands::steps::with_adversary;
    for component in ["bundle", "bundle/mutants"] {
        let dir = scratch("not-fresh");
        let watched = dir.clone();
        let path = dir.join("A");
        let dest = Destination::open(&path).unwrap();
        with_adversary(Some(Box::new(move || {
            if let Some(stage) = watched.read_dir().unwrap().next() {
                let child = stage.unwrap().path().join(component);
                if child.is_dir() {
                    fs::write(child.join("foreign"), b"keep").unwrap();
                }
            }
        })));
        let result = dest.publish(
            &Files::from([("a".into(), vec![0]), ("mutants/x".into(), vec![1])]),
            deadline(),
        );
        with_adversary(None);
        let e = result.unwrap_err();
        assert_eq!(e.code, "write-failed");
        assert!(
            e.detail.contains(".oce-fetch-") && e.detail.contains("directory changed"),
            "{e:?}"
        );
        let stage = dir.read_dir().unwrap().next().unwrap().unwrap().path();
        assert_eq!(
            fs::read(stage.join(component).join("foreign")).unwrap(),
            b"keep"
        );
        assert!(!stage.join("bundle/a").exists());
        assert!(!path.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn interruption_and_competing_creation_never_publish_a_partial_tree() {
    let dir = scratch("race");
    let path = dir.join("A");
    let files = Files::from([("a".into(), vec![1]), ("mutants/b".into(), vec![2])]);
    let dest = Destination::open(&path).unwrap();
    let mut checks = 0;
    let result = dest.stage(&files, || {
        checks += 1;
        if checks == 4 {
            return Err(Error::limit("deadline"));
        }
        Ok(())
    });
    assert_eq!(result.unwrap_err().code, "fetch-limit-exceeded");
    assert_eq!(dir.read_dir().unwrap().count(), 0);
    checks = 0;
    let identity = || {
        crate::commands::directory::Directory::open(&path)
            .unwrap()
            .metadata()
            .unwrap()
            .identity
    };
    let mut rival = None;
    let error = dest
        .stage(&files, || {
            checks += 1;
            // Initial check, two files, pre-reopen, then immediately before rename.
            if checks == 5 {
                fs::create_dir(&path).unwrap();
                rival = Some(identity());
            }
            Ok(())
        })
        .unwrap_err();
    assert_eq!(error.code, "output-not-a-file");
    assert_eq!(rival.unwrap(), identity());
    assert_eq!(path.read_dir().unwrap().count(), 0);
    assert_eq!(dir.read_dir().unwrap().count(), 1);
    drop(dest);
    fs::remove_dir_all(dir).unwrap();
}
#[cfg(unix)]
#[test]
fn parent_swap_and_dangling_target_are_refused() {
    use std::os::unix::fs::symlink;
    let dir = scratch("links");
    let parent = dir.join("parent");
    fs::create_dir(&parent).unwrap();
    let path = parent.join("A");
    let dest = Destination::open(&path).unwrap();
    fs::rename(&parent, dir.join("old")).unwrap();
    fs::create_dir(dir.join("other")).unwrap();
    symlink("other", &parent).unwrap();
    assert!(
        dest.publish(&Files::from([("a".into(), vec![0])]), deadline())
            .is_err()
    );
    assert_eq!(parent.read_dir().unwrap().count(), 0);
    Destination::open(&path)
        .unwrap()
        .publish(&Files::from([("a".into(), vec![0])]), deadline())
        .unwrap();
    assert_eq!(fs::read(dir.join("other/A/a")).unwrap(), [0]);
    symlink("missing", dir.join("target")).unwrap();
    assert!(
        Destination::open(&dir.join("target"))
            .err()
            .unwrap()
            .detail
            .contains("target")
    );
    fs::remove_dir_all(dir).unwrap();
}
