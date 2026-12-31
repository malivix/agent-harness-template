//! The `Suite` trait: the tests of a project in one language, with the mutants behind their switch.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::Refusal;
use super::list::Numbered;
use super::sandbox::Localhost;

/// One test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Test {
    /// Its program, as the suite counts them.
    pub(super) program: usize,
    pub(super) name: String,
}

/// How a build ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Built {
    Ready,
    /// The compiler refused the text at these bytes.
    Refused(Vec<(PathBuf, usize)>),
}

/// What one test said on the code as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Told {
    /// Its position in the list of tests.
    pub(super) test: usize,
    pub(super) passed: bool,
    pub(super) seconds: f64,
}

/// What a run of tests with all mutants off found out.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Reach {
    /// The tests that ended.
    pub(super) told: Vec<Told>,
    /// Which mutant which test reached.
    pub(super) pairs: Vec<(u32, usize)>,
    /// The mutants that ran under the name of no test, such as in a program that a test starts, each
    /// with the [program](Test::program) whose tests ran then.
    pub(super) outside: Vec<(u32, usize)>,
    /// The mutants whose two values are known each time they run.
    pub(super) both: Vec<u32>,
    /// Which of them gave another value in which test.
    pub(super) infected: Vec<(u32, usize)>,
    /// The tests that the project itself leaves out.
    pub(super) ignored: Vec<usize>,
    /// The tests that ran and left a part of themselves out.
    pub(super) partly: Vec<usize>,
    /// The tests that said nothing before the program was stopped or broke, in the order in which
    /// they start.
    pub(super) lost: Vec<usize>,
}

/// How a run of tests with one mutant ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    /// It ran to its end, or a failed test ended it.
    Whole,
    /// The program broke, and nobody knows in which test.
    Broke,
    /// Its time was over.
    Late,
}

/// What the tests said to one mutant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Attempt {
    pub(super) passed: Vec<usize>,
    pub(super) failed: Vec<usize>,
    pub(super) end: End,
}

/// Tests that take longer to build.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct More {
    pub(super) tests: Vec<Test>,
    /// Not all could be built in time.
    pub(super) is_late: bool,
}

/// The mutants about which tests alone cannot say all.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Marks {
    /// They stand where a build can leave the code out. One that nobody runs was perhaps not built.
    pub(super) conditional: BTreeSet<u32>,
    /// They also run while other code is built, and there they are off.
    pub(super) at_build: BTreeSet<u32>,
}

/// When a run of tests may end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    /// At the first test that fails.
    AtFirst,
    /// When all have said something.
    AtEnd,
}

/// The tests of one language.
pub(super) trait Suite {
    /// Adds the switch to the `files` that are written in place of those of the checkout. A path is
    /// relative to the checkout.
    fn add_switch(&mut self, files: &mut BTreeMap<PathBuf, String>) -> Result<(), Refusal>;

    /// Builds the tests from the copy.
    fn build(&mut self, until: Instant) -> Result<Built, Refusal>;

    /// The tests in what was built.
    fn tests(&mut self, until: Instant) -> Result<Vec<Test>, Refusal>;

    /// More tests, which take longer to build.
    fn more(&mut self, _until: Instant) -> More {
        More::default()
    }

    /// The parts of the tests that do not load, so that nobody can ask them.
    fn unloaded(&self) -> Vec<String> {
        Vec::new()
    }

    /// Other tests that are there and that nobody asks, each in a few words with the reason. As long as
    /// there is one, no mutant is called unnoticed.
    fn unasked(&self) -> Vec<String> {
        Vec::new()
    }

    /// The names by which a script or another language starts or loads what is tested.
    fn names(&self) -> BTreeSet<String> {
        BTreeSet::new()
    }

    /// What is special about some of the `places`.
    fn marks(&self, _places: &[&Numbered]) -> Marks {
        Marks::default()
    }

    /// Lets the tests reach this computer over the network from now on, or no longer. False when
    /// that makes no difference.
    fn set_localhost(&self, _to: Localhost) -> bool {
        false
    }

    /// True for a test that stands beside the changed code.
    fn is_near(&self, test: &Test) -> bool;

    /// Runs the tests at the positions `asked` with all mutants off.
    fn reach(&self, tests: &[Test], asked: &[usize], until: Instant) -> Reach;

    /// The code that the compiler makes from the file `path` of the copy, without what no program can
    /// see. `None` when nobody can tell.
    fn code(&self, _path: &Path, _until: Instant) -> Option<String> {
        None
    }

    /// What the runs so far showed to be wrong with the copy.
    fn fault(&self) -> Option<Refusal> {
        None
    }

    /// Runs some tests with `mutant` on: all tests, and the positions of those that are asked.
    fn attempt(&self, mutant: u32, of: (&[Test], &[usize]), stop: Stop, until: Instant) -> Attempt;

    /// The same, but `mutant` is on before the first test starts, also while the tests load.
    fn attempt_from_start(
        &self,
        mutant: u32,
        of: (&[Test], &[usize]),
        stop: Stop,
        until: Instant,
    ) -> Attempt {
        self.attempt(mutant, of, stop, until)
    }
}
