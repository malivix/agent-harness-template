//! A test step whose changed packages hold no test, while others of the same step do (**Proposed**,
//! `no-test-in-a-part`). A changed crate without a test is no fault of the change.
//!
//! The runner of the tests says that it ran none. The source files say whether that is right. Only a
//! test that this step can run excuses it: one in its language, in another of its packages and not
//! turned off. A step that got all its packages, or that has no packages, keeps the result of its
//! runner. So a project cannot lose its last test of a language unseen.

use std::path::{Path, PathBuf};

use super::{RunInput, per_unit::Invocation, unchecked};
use crate::checks::{CheckOutput, ProgramOutput, test_integrity};
use crate::config::gates::PackageFilter;
use crate::config::project::Packages;
use crate::parsers;
use crate::verify::packages::expands_units;
use crate::verify::render::Ending;
use crate::walk;

/// `ending`, or a skip with the reason when the step ran no test because its packages have none.
pub(super) fn settled(
    input: &RunInput<'_>,
    invocation: &Invocation<'_>,
    output: &ProgramOutput,
    ending: Ending,
) -> Ending {
    let step = &invocation.planned.step;
    let parser = step.parse.parser_of(&step.id);
    let ended = matches!(ending, Ending::Exited { parsed: Ok(_), .. });
    let Some(extensions) = parsers::ran_no_test(parser, output).filter(|_| ended) else {
        return ending;
    };
    // A step for libraries alone cannot run the tests of the other packages.
    if !expands_units(step) || step.packages != PackageFilter::All {
        return ending;
    }
    let part = Part {
        chosen: invocation.packages(),
        all: &input.expansion.package_dirs,
        is_cargo: input.context.project.packages(input.root) == Packages::Cargo,
    };
    if part.is_whole() {
        return ending;
    }
    match only_elsewhere(input.root, &part, extensions) {
        Some(true) => Ending::Exited {
            status: Some(0),
            signal: None,
            parsed: Ok(CheckOutput {
                skipped: Some(part.reason()),
                ..CheckOutput::default()
            }),
        },
        // What cannot be read proves nothing.
        Some(false) | None => ending,
    }
}

/// The packages that a step was given to test, among all that it can get.
struct Part<'a> {
    chosen: &'a [String],
    /// Each package with its folder.
    all: &'a [(String, String)],
    is_cargo: bool,
}

/// Where a file with a test belongs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner {
    Chosen,
    Other,
}

impl Part<'_> {
    fn is_whole(&self) -> bool {
        self.all.iter().all(|(name, _)| self.chosen.contains(name))
    }

    /// Whose the file `path` is: that of the package in the deepest folder around it. `None` for a
    /// file of no package, also when it is in a crate of its own that the workspace leaves out.
    fn owner(&self, root: &Path, path: &Path) -> Option<Owner> {
        let folder = |dir: &str| PathBuf::from(if dir == "." { "" } else { dir });
        let around = self.all.iter().map(|(name, dir)| (name, folder(dir)));
        let (name, dir) = around
            .filter(|(_, dir)| path.starts_with(dir))
            .max_by_key(|(_, dir)| dir.components().count())?;
        if self.is_cargo {
            let mut above = path.ancestors().skip(1);
            let nearest = above.find(|own| root.join(own).join("Cargo.toml").is_file())?;
            if nearest != dir {
                return None;
            }
        }
        Some(if self.chosen.contains(name) {
            Owner::Chosen
        } else {
            Owner::Other
        })
    }

    fn reason(&self) -> String {
        /// So many names a line has room for.
        const NAMES: usize = 3;
        let names = self.chosen;
        let mut shown: Vec<String> = names
            .iter()
            .take(NAMES)
            .map(|name| format!("`{name}`"))
            .collect();
        if names.len() > NAMES {
            shown.push(format!("{} more", names.len() - NAMES));
        }
        let verb = if names.len() == 1 { "has" } else { "have" };
        let last = shown.pop().unwrap_or_default();
        let before = if shown.is_empty() {
            String::new()
        } else {
            format!("{} and ", shown.join(", "))
        };
        format!("{before}{last} {verb} no test; others of this check do")
    }
}

/// True when no package of `part` holds a test and another one holds a test that can run. Only files
/// with one of the `extensions` count. `None` when a file cannot be read.
fn only_elsewhere(root: &Path, part: &Part<'_>, extensions: &[&str]) -> Option<bool> {
    let globs: Vec<String> = extensions.iter().map(|end| format!("**/*.{end}")).collect();
    let globs: Vec<&str> = globs.iter().map(String::as_str).collect();
    let files = walk::files(root, &globs).ok()?;
    let mut elsewhere = false;
    for path in files.iter().filter(|path| !unchecked::is_support(path)) {
        let owner = part.owner(root, path);
        if owner.is_none() || (elsewhere && owner == Some(Owner::Other)) {
            continue;
        }
        let bytes = std::fs::read(root.join(path)).ok()?;
        let text = String::from_utf8_lossy(&bytes);
        if owner == Some(Owner::Other) {
            elsewhere = test_integrity::holds_running_test(path, &text);
        } else if test_integrity::holds_test(path, &text) {
            return Some(false);
        }
    }
    Some(elsewhere)
}
