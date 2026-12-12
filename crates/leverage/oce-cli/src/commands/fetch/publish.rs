//! All writes go to a private sibling. No check-then-replacing-rename fallback.
use super::super::{
    atomic_write::{Plan, write_in},
    directory::{Directory, MakeError},
};
use super::{Deadline, Error, Files, Result};
use std::{
    ffi::{OsStr, OsString},
    io,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

pub(super) struct Destination<'a> {
    parent: Directory,
    path: &'a Path,
    name: &'a OsStr,
    #[cfg(windows)]
    _locks: Vec<std::fs::File>,
}

impl<'a> Destination<'a> {
    pub(super) fn open(path: &'a Path) -> Result<Self> {
        let name = path.file_name().ok_or_else(Error::target)?;
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        #[cfg(unix)]
        let parent = Directory::open_unlinked_path(dir).map_err(|_| Error::target())?;
        #[cfg(windows)]
        let locks = lock_parents(dir)?;
        #[cfg(not(unix))]
        let parent = Directory::open(dir).map_err(|_| Error::target())?;
        match parent.entry(name, false) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self {
                parent,
                path,
                name,
                #[cfg(windows)]
                _locks: locks,
            }),
            _ => Err(Error::target()),
        }
    }

    pub(super) fn publish(&self, files: &Files, deadline: Deadline) -> Result<()> {
        self.stage(files, || deadline.remaining().map(|_| ()))
    }

    pub(super) fn stage(&self, files: &Files, mut check: impl FnMut() -> Result<()>) -> Result<()> {
        check()?;
        // Rename out of an open private directory: a sibling substituted in
        // the destination parent can never become the source of the rename.
        let (name, stage) = staging(&self.parent, self.name)?;
        let result = (|| {
            #[cfg(windows)]
            let _lock = lock(&self.parent.join(&name))?;
            #[cfg(unix)]
            if stage.metadata().map_err(Error::write)?.mode != Some(0o700) {
                return Err(Error::target());
            }
            self.fill(&stage, files, check)
        })();
        #[cfg(unix)]
        if !matches!((self.parent.entry(&name,false),stage.metadata()),(Ok(a),Ok(b)) if a.identity==b.identity)
        {
            return result;
        }
        remove(&self.parent, &name, true);
        result
    }

    fn fill(
        &self,
        stage: &Directory,
        files: &Files,
        mut check: impl FnMut() -> Result<()>,
    ) -> Result<()> {
        let name = OsStr::new("bundle");
        let root = stage
            .make_mode(name, 0o700)
            .map_err(|_| Error::write("Cannot create bundle directory."))?;
        let mut mutants = None;
        let mut written = Vec::new();
        let result = (|| {
            #[cfg(unix)]
            if root.metadata().map_err(Error::write)?.mode != Some(0o700) {
                return Err(Error::target());
            }
            #[cfg(windows)]
            let _root_lock = lock(&stage.join(name))?;
            #[cfg(windows)]
            let mut _mutant_lock = None;
            for (path, data) in files {
                check()?;
                // The checked manifest permits only top-level files and mutants/<file>.
                let (dir, leaf) = if let Some(leaf) = path.strip_prefix("mutants/") {
                    if mutants.is_none() {
                        mutants = Some(
                            root.make_mode(OsStr::new("mutants"), 0o700)
                                .map_err(|_| Error::write("Cannot create mutants directory."))?,
                        );
                        #[cfg(windows)]
                        {
                            _mutant_lock = Some(lock(&root.join(OsStr::new("mutants")))?);
                        }
                    }
                    (mutants.as_ref().ok_or_else(Error::target)?, leaf)
                } else {
                    (&root, path.as_str())
                };
                let plan = Plan {
                    made: &[stage, &root, dir],
                    ..Plan::PLAIN
                };
                write_in(dir, OsStr::new(leaf), data, &plan)
                    .map_err(|(_, detail)| Error::write(detail))?;
                written.push(path);
            }
            #[cfg(unix)]
            {
                let fresh = Self::open(self.path)?;
                if fresh.parent.metadata().map_err(Error::write)?.identity
                    != self.parent.metadata().map_err(Error::write)?.identity
                    || stage.entry(name, false).map_err(Error::write)?.identity
                        != root.metadata().map_err(Error::write)?.identity
                {
                    return Err(Error::target());
                }
            }
            check()?;
            #[cfg(windows)]
            {
                drop(_mutant_lock);
                drop(_root_lock);
            }
            self.rename(stage, name).map_err(|e| {
                if e.kind() == io::ErrorKind::AlreadyExists {
                    Error::target()
                } else {
                    Error::write(e)
                }
            })
        })();
        if result.is_err() {
            for file in written {
                if let Some(leaf) = file.strip_prefix("mutants/") {
                    if let Some(dir) = &mutants {
                        remove(dir, OsStr::new(leaf), false);
                    }
                } else {
                    remove(&root, OsStr::new(file), false);
                }
            }
            if mutants.is_some() {
                remove(&root, OsStr::new("mutants"), true);
            }
            remove(stage, name, true);
        }
        result
    }

    #[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
    fn rename(&self, stage: &Directory, from: &OsStr) -> io::Result<()> {
        use rustix::fs::{RenameFlags, renameat_with};
        Ok(renameat_with(
            stage.fd(),
            from,
            self.parent.fd(),
            self.name,
            RenameFlags::NOREPLACE,
        )?)
    }
    #[cfg(windows)]
    fn rename(&self, stage: &Directory, from: &OsStr) -> io::Result<()> {
        renamore::rename_exclusive(stage.join(from), self.path)
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_vendor = "apple",
        windows
    )))]
    fn rename(&self, _stage: &Directory, _from: &OsStr) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

fn staging(parent: &Directory, target: &OsStr) -> Result<(OsString, Directory)> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    for _ in 0..16 {
        let name = OsString::from(format!(
            ".oce-fetch-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if name.eq_ignore_ascii_case(target) {
            continue;
        }
        match parent.make_mode(&name, 0o700) {
            Ok(dir) => return Ok((name, dir)),
            Err(MakeError::Exists) => continue,
            Err(_) => break,
        }
    }
    Err(Error::write("Cannot create private staging directory."))
}
fn remove(dir: &Directory, name: &OsStr, directory: bool) {
    #[cfg(unix)]
    {
        use rustix::fs::{AtFlags, unlinkat};
        let _ = unlinkat(
            dir.fd(),
            name,
            if directory {
                AtFlags::REMOVEDIR
            } else {
                AtFlags::empty()
            },
        );
    }
    #[cfg(not(unix))]
    let _ = if directory {
        std::fs::remove_dir(dir.join(name))
    } else {
        std::fs::remove_file(dir.join(name))
    };
}

// Open the reparse point itself and deny delete sharing for the duration
// of the operation, so an inspected ancestor cannot be renamed underneath us.
#[cfg(windows)]
fn lock(path: &Path) -> Result<std::fs::File> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    const BACKUP_SEMANTICS: u32 = 0x02000000;
    const OPEN_REPARSE_POINT: u32 = 0x00200000;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| Error::target())?;
    let meta = file.metadata().map_err(Error::write)?;
    if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 {
        return Err(Error::target());
    }
    Ok(file)
}
#[cfg(windows)]
fn lock_parents(dir: &Path) -> Result<Vec<std::fs::File>> {
    let path = std::env::current_dir().map_err(Error::write)?.join(dir);
    let mut parents = path.ancestors().collect::<Vec<_>>();
    parents.reverse();
    parents.into_iter().map(lock).collect()
}
