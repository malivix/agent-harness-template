//! Whether the program of a step wrote its report, or left the one of an earlier run there.
//!
//! No clock is asked. A file system can keep whole seconds, or count behind the system clock, so
//! the time of a file cannot tell whether it is younger than the start of a program. Instead the
//! old report gets a time that no program of today writes. Any write takes that time away.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The time since 1970 of a report that a program is about to replace: a day in 2001, in whole and
/// even seconds, which every file system can keep.
const MARK: Duration = Duration::from_hours(24 * 365 * 31);

/// A report as it was before a program could write it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OldReport {
    /// The file behind all links.
    real: PathBuf,
    size: u64,
    written: SystemTime,
}

impl OldReport {
    /// What stands at `path` now. `None` when there is no file.
    #[must_use]
    pub fn seen(path: &Path) -> Option<Self> {
        let real = path.canonicalize().ok()?;
        let meta = real.metadata().ok()?;
        Some(Self {
            real,
            size: meta.len(),
            written: meta.modified().ok()?,
        })
    }

    /// Gives the report `path` in the project `root` the fixed time `MARK` and returns what stands
    /// there. Call it right before the program that writes the report. The text stays, so nothing
    /// is lost when the program stops early.
    ///
    /// A file that belongs to more than this project, or whose time cannot be set, keeps its time.
    /// Then a write with the same size within one tick of the file system counts as no write.
    #[must_use]
    pub fn before_start(root: &Path, path: &str) -> Option<Self> {
        let full = root.join(path);
        let is_own = is_single_file(&full) && is_inside(root, &full);
        if let (true, Ok(file)) = (is_own, File::open(&full)) {
            // `seen` reads the time that the file really has.
            let _is_marked = file.set_modified(UNIX_EPOCH + MARK).is_ok();
        }
        Self::seen(&full)
    }

    /// True when nobody wrote to `path` since.
    #[must_use]
    pub fn is_still_at(&self, path: &Path) -> bool {
        Self::seen(path).as_ref() == Some(self)
    }
}

/// True when no link on the way to `path` leads out of `root`.
fn is_inside(root: &Path, path: &Path) -> bool {
    match (root.canonicalize(), path.canonicalize()) {
        (Ok(root), Ok(real)) => real.starts_with(root),
        _ => false,
    }
}

/// True for a file that no link leads to and that has one name.
fn is_single_file(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|meta| {
        #[cfg(unix)]
        if std::os::unix::fs::MetadataExt::nlink(&meta) != 1 {
            return false;
        }
        meta.is_file()
    })
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::fixture::Fixture;

    const NAME: &str = "report.xml";

    fn time_of(path: &Path) -> SystemTime {
        path.metadata().unwrap().modified().unwrap()
    }

    fn set_time(path: &Path, time: SystemTime) {
        File::open(path).unwrap().set_modified(time).unwrap();
    }

    #[test]
    fn a_report_that_nobody_wrote_is_old() {
        let fixture = Fixture::new("old_report_untouched");
        let path = fixture.root().join(NAME);
        assert_eq!(OldReport::before_start(fixture.root(), NAME), None);
        fixture.write(NAME, "one");
        let old = OldReport::before_start(fixture.root(), NAME).unwrap();
        assert!(old.is_still_at(&path));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one");
        // A second start changes nothing for the first one.
        assert_eq!(
            OldReport::before_start(fixture.root(), NAME),
            Some(old.clone())
        );
        std::fs::remove_file(&path).unwrap();
        assert!(!old.is_still_at(&path));
    }

    /// A clock with whole seconds gives two runs in a row one time.
    #[test]
    fn a_new_report_with_the_size_and_the_time_of_the_old_one_is_new() {
        let fixture = Fixture::new("old_report_coarse");
        let path = fixture.root().join(NAME);
        fixture.write(NAME, "one");
        let tick = time_of(&path);
        let old = OldReport::before_start(fixture.root(), NAME).unwrap();
        fixture.write(NAME, "two");
        set_time(&path, tick);
        assert!(!old.is_still_at(&path));
    }

    /// A tool can put a report from its cache there, with the time from then.
    #[test]
    fn a_report_with_an_older_time_is_new() {
        let fixture = Fixture::new("old_report_restored");
        let path = fixture.root().join(NAME);
        fixture.write(NAME, "one");
        let old = OldReport::before_start(fixture.root(), NAME).unwrap();
        fixture.write(NAME, "one");
        set_time(&path, UNIX_EPOCH + Duration::from_secs(1));
        assert!(!old.is_still_at(&path));
    }

    #[test]
    fn a_file_of_somebody_else_keeps_its_time() {
        let outside = Fixture::new("old_report_outside");
        let fixture = Fixture::new("old_report_links");
        let real = outside.root().join(NAME);
        outside.write(NAME, "one");
        let time = time_of(&real);
        let path = fixture.root().join(NAME);
        symlink(&real, &path).unwrap();
        let linked = OldReport::before_start(fixture.root(), NAME).unwrap();
        assert!(linked.is_still_at(&path));
        assert_eq!(time_of(&real), time);
        // The link leads to another file with the same size and time.
        outside.write("other.xml", "two");
        set_time(&outside.root().join("other.xml"), time);
        std::fs::remove_file(&path).unwrap();
        symlink(outside.root().join("other.xml"), &path).unwrap();
        assert!(!linked.is_still_at(&path));
        // The folder leads out of the project.
        symlink(outside.root(), fixture.root().join("out")).unwrap();
        assert!(OldReport::before_start(fixture.root(), "out/report.xml").is_some());
        assert_eq!(time_of(&real), time);
        // A second name in the store of a tool.
        std::fs::remove_file(&path).unwrap();
        std::fs::hard_link(&real, &path).unwrap();
        assert!(OldReport::before_start(fixture.root(), NAME).is_some());
        assert_eq!(time_of(&real), time);
    }
}
