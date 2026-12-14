//! Own one test project and its sibling files under Cargo's temporary folder.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug)]
pub(crate) struct Scratch {
    parent: PathBuf,
    project: PathBuf,
}

pub(super) fn reserve(base: &Path, next: &AtomicUsize) -> io::Result<PathBuf> {
    const TRIES: usize = 100;
    for _ in 0..TRIES {
        let id = next.fetch_add(1, Ordering::Relaxed);
        let dir = base.join(format!("case-{}-{id}", std::process::id()));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!(
            "{TRIES} test folders already exist under {}",
            base.display()
        ),
    ))
}

impl Scratch {
    pub(crate) fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = Path::new(name);
        assert!(!name.is_empty() && path.components().all(|c| matches!(c, Component::Normal(_))));
        let parent = reserve(Path::new(env!("CARGO_TARGET_TMPDIR")), &NEXT)
            .expect("reserve a private test folder");
        let project = parent.join(path);
        let scratch = Self { parent, project };
        fs::create_dir_all(&scratch.project).unwrap();
        scratch
    }
}

impl std::ops::Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.project
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        self
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.parent) {
            assert!(
                std::thread::panicking(),
                "remove {}: {error}",
                self.parent.display()
            );
        }
    }
}
