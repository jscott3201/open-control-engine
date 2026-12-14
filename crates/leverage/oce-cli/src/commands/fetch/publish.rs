//! All writes go to a private sibling. No check-then-replacing-rename fallback.
use super::super::{
    atomic_write::{Lend, Plan, write_in},
    directory::{Directory, Entry, MakeError, cause},
};
use super::{Deadline, Error, Files, Result};
use std::{
    cell::Cell,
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
        let name = path.file_name().ok_or_else(|| Error::target(path))?;
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        #[cfg(windows)]
        let canonical = dir.canonicalize().map_err(|e| parent_error(dir, &e))?;
        #[cfg(windows)]
        let locks = lock_parents(&canonical)?;
        #[cfg(windows)]
        let dir = canonical.as_path();
        let parent = Directory::open(dir).map_err(|e| parent_error(dir, &e))?;
        match parent.entry(name, false) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self {
                parent,
                path,
                name,
                #[cfg(windows)]
                _locks: locks,
            }),
            Err(e) => Err(parent_error(path, &e)),
            Ok(_) => Err(Error::target(path)),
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
        let leftover = Cell::new(false);
        let result = (|| {
            let guard = Guard::new(&self.parent, &name, stage, &leftover)?;
            self.fill(&guard, files, check)
        })();
        if leftover.get() {
            let reason = result
                .err()
                .map_or_else(|| "Bundle published.".into(), |e| e.detail);
            return Err(Error::write(format!(
                "{reason} Could not safely remove staging tree {}.",
                self.path.with_file_name(name).display()
            )));
        }
        result
    }

    fn fill(
        &self,
        stage: &Guard<'_>,
        files: &Files,
        mut check: impl FnMut() -> Result<()>,
    ) -> Result<()> {
        let name = OsStr::new("bundle");
        let mut root = stage.child(name)?;
        let mut mutants = None;
        for (path, data) in files {
            check()?;
            // The registry permits only top-level files and mutants/<file>.
            let (dir, written, leaf) = if let Some(leaf) = path.strip_prefix("mutants/") {
                if mutants.is_none() {
                    mutants = Some(Guard::make(
                        &root.dir,
                        OsStr::new("mutants"),
                        stage.leftover,
                    )?);
                }
                let child = mutants
                    .as_mut()
                    .ok_or_else(|| Error::write("Cannot open mutants directory."))?;
                (&child.dir, &mut child.written, OsStr::new(leaf))
            } else {
                (&root.dir, &mut root.written, OsStr::new(path))
            };
            let staged = self.path.with_file_name(stage.name).join(name).join(path);
            let plan = Plan {
                destination: Some(&staged),
                lend: Lend::Read(None),
                made: &[&stage.dir, &root.dir, dir],
                ..Plan::PLAIN
            };
            match dir.entry(leaf, false) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => return Err(os_error(e)),
                Ok(_) => return Err(Error::write(format!("Unexpected staging entry: {path}."))),
            }
            write_in(dir, leaf, data, &plan).map_err(|(_, detail)| Error::write(detail))?;
            written.push((leaf.to_owned(), dir.entry(leaf, false).map_err(os_error)?));
        }
        check()?;
        let fresh = Self::open(self.path)?;
        if fresh.parent.metadata().map_err(os_error)?.identity
            != self.parent.metadata().map_err(os_error)?.identity
        {
            return Err(Error::target(self.path));
        }
        #[cfg(windows)]
        if fresh.parent.join(self.name) != self.parent.join(self.name) {
            return Err(Error::target(self.path));
        }
        if !stage.unchanged()
            || !root.unchanged()
            || mutants.as_ref().is_some_and(|m| !m.unchanged())
        {
            return Err(Error::write(
                "Staging directory changed before publication.",
            ));
        }
        #[cfg(windows)]
        {
            if let Some(m) = mutants.as_mut() {
                m.lock.take();
            }
            root.lock.take();
        }
        // Reopening can take time. Only the no-replace rename can exclude
        // a destination created after that last identity check.
        check()?;
        self.rename(&stage.dir, name).map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                Error::target(self.path)
            } else {
                os_error(e)
            }
        })?;
        root.published = true;
        if let Some(m) = mutants.as_mut() {
            m.published = true;
        }
        Ok(())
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
        renamore::rename_exclusive(stage.join(from), self.parent.join(self.name))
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

fn parent_error(path: &Path, e: &io::Error) -> Error {
    Error::new(
        crate::codes::OUTPUT_NOT_A_FILE,
        "out",
        format!("{}: {}", path.display(), cause(e)),
    )
}
fn os_error(e: io::Error) -> Error {
    Error::write(cause(&e))
}

// Guards nest in creation order. Never sweep a tree: unlink only recorded
// entries that still match, then let rmdir enforce emptiness. The outermost
// caller reads `leftover` after every guard (including partial setup) drops.
struct Guard<'a> {
    parent: &'a Directory,
    name: &'a OsStr,
    dir: Directory,
    created: Entry,
    written: Vec<(OsString, Entry)>,
    leftover: &'a Cell<bool>,
    published: bool,
    #[cfg(windows)]
    lock: Option<std::fs::File>,
}
impl<'a> Guard<'a> {
    fn new(
        parent: &'a Directory,
        name: &'a OsStr,
        dir: Directory,
        leftover: &'a Cell<bool>,
    ) -> Result<Self> {
        let created = dir.metadata().map_err(|e| {
            leftover.set(true);
            os_error(e)
        })?;
        let guard = Self {
            parent,
            name,
            dir,
            created,
            leftover,
            written: Vec::new(),
            published: false,
            #[cfg(windows)]
            lock: None,
        };
        #[cfg(windows)]
        let guard = {
            let mut g = guard;
            g.lock = Some(lock(&parent.join(name))?);
            g
        };
        if created.mode.is_some_and(|mode| mode & 0o077 != 0) {
            return Err(Error::write(format!(
                "Cannot make {} private: group or other permissions are set.",
                name.to_string_lossy()
            )));
        }
        Ok(guard)
    }
    fn make(parent: &'a Directory, name: &'a OsStr, leftover: &'a Cell<bool>) -> Result<Self> {
        let dir = parent
            .make_mode(name, 0o700)
            .map_err(|e| make_error(name, e))?;
        Self::new(parent, name, dir, leftover)
    }
    fn child<'b>(&'b self, name: &'b OsStr) -> Result<Guard<'b>> {
        Guard::make(&self.dir, name, self.leftover)
    }
    fn unchanged(&self) -> bool {
        self.parent.entry(self.name, false).is_ok_and(|entry| {
            entry.kind == self.created.kind
                && entry.identity == self.created.identity
                && entry.mode == self.created.mode
        })
    }
}
impl Drop for Guard<'_> {
    fn drop(&mut self) {
        if self.published {
            return;
        }
        if !self.unchanged() {
            self.leftover.set(true);
            return;
        }
        for (name, expected) in &self.written {
            if self
                .dir
                .entry(name, false)
                .is_ok_and(|now| now == *expected)
                && remove(&self.dir, name, false).is_err()
            {
                self.leftover.set(true);
            }
        }
        #[cfg(windows)]
        self.lock.take();
        if !self.unchanged() || remove(self.parent, self.name, true).is_err() {
            self.leftover.set(true);
        }
    }
}
fn make_error(name: &OsStr, error: MakeError) -> Error {
    let why = match error {
        MakeError::Io(e) => cause(&e),
        MakeError::Unopened(reason) => reason,
        MakeError::Exists => "already exists".into(),
        MakeError::NotFresh => "directory changed during creation; cannot safely remove it".into(),
    };
    Error::write(format!("Cannot create {}: {why}.", name.to_string_lossy()))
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
            Err(e) => return Err(make_error(&name, e)),
        }
    }
    Err(Error::write("Cannot create private staging directory."))
}
fn remove(dir: &Directory, name: &OsStr, directory: bool) -> io::Result<()> {
    #[cfg(unix)]
    {
        use rustix::fs::{AtFlags, unlinkat};
        unlinkat(
            dir.fd(),
            name,
            if directory {
                AtFlags::REMOVEDIR
            } else {
                AtFlags::empty()
            },
        )?;
        Ok(())
    }
    #[cfg(not(unix))]
    if directory {
        std::fs::remove_dir(dir.join(name))
    } else {
        std::fs::remove_file(dir.join(name))
    }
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
        .map_err(|e| parent_error(path, &e))?;
    let meta = file.metadata().map_err(os_error)?;
    if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 {
        return Err(Error::target(path));
    }
    Ok(file)
}
#[cfg(windows)]
fn lock_parents(dir: &Path) -> Result<Vec<std::fs::File>> {
    let path = std::env::current_dir().map_err(os_error)?.join(dir);
    let mut parents = path.ancestors().collect::<Vec<_>>();
    parents.reverse();
    parents.into_iter().map(lock).collect()
}
