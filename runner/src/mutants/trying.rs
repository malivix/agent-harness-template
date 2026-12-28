//! Runs the tests of one language against its mutants: once with all of them off, then with one at a
//! time.
//!
//! Never two at once: they would share the folders of the tests, and then a test fails by chance and
//! hides a mutant that nobody notices.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use super::sandbox::Localhost;
use super::suite::{Attempt, End, Marks, Reach, Stop, Suite, Test};
use super::words::few;
use super::{Clock, MutantState, Refusal};

/// A test that is quicker belongs to the first ones.
const QUICK: f64 = 0.1;

/// A test that is slower waits for all others, also when it stands beside the change.
const SLOW: f64 = 1.0;

/// The least time for a group of tests.
const LEAST: Duration = Duration::from_secs(3);

/// The part of the time after which no more tests are asked whether they reach a mutant.
const REACH_PERCENT: u32 = 62;

/// A mutant whose tests take longer than this waits for the others.
const CHEAP: f64 = 2.0;

/// The most failing tests that run once more alone before the first mutant.
const AGAIN: usize = 10;

/// The most tests that run once more to see whether they failed by chance.
const CONFIRMED: usize = 3;

/// What the tests say to the mutants of one language.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Tried {
    pub(super) answers: BTreeMap<u32, Answer>,
    /// All tests, by position.
    pub(super) tests: Vec<Test>,
    /// How many of them ran on the code as it is.
    pub(super) asked: usize,
    /// How many the project itself leaves out.
    pub(super) ignored: usize,
    /// Those that the project itself leaves out, or parts of them.
    pub(super) skipped: Vec<String>,
    /// Those that nobody asks, in a few words each.
    pub(super) unasked: Vec<String>,
    /// Those that fail there.
    pub(super) failing: Vec<String>,
    /// How long each test took.
    pub(super) seconds: BTreeMap<String, f64>,
    /// How many survivors the compiler compared. `None` when it was not asked.
    pub(super) compared: Option<usize>,
    /// Some tests could not be built in time.
    pub(super) is_part: bool,
    /// The parts of the tests that do not load.
    pub(super) unloaded: Vec<String>,
}

/// What came of one mutant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Answer {
    pub(super) state: MutantState,
    /// Positions of the tests that ran it.
    pub(super) reached_by: Vec<usize>,
    pub(super) noticed_by: Vec<usize>,
    pub(super) why: Option<&'static str>,
    /// It also ran under the name of no test.
    pub(super) is_outside: bool,
    /// How many tests saw another value, when both are known.
    pub(super) infected: Option<usize>,
}

/// What to try, and how.
#[derive(Clone, Debug)]
pub(super) struct Plan<'a> {
    /// The mutants that were built, the most telling ones first.
    pub(super) mutants: &'a [u32],
    /// The last names of the tests that are new.
    pub(super) new_tests: &'a BTreeSet<String>,
    pub(super) stop: Stop,
    pub(super) clock: Clock,
    /// How long the tests took last time.
    pub(super) seconds: &'a BTreeMap<String, f64>,
    /// What is special about some mutants.
    pub(super) marks: &'a Marks,
    /// Tests of other tools, which only those can ask.
    pub(super) unasked: &'a [String],
    /// How many tests run side by side.
    pub(super) threads: usize,
}

/// Why a mutant has no answer.
pub(super) const NO_TIME: &str = "the time was over";
pub(super) const OTHER_TESTS: &str = "some tests were not asked";
pub(super) const NOT_LOADED: &str = "some tests do not load";
pub(super) const TOO_LONG: &str = "its tests did not end in time";
pub(super) const UNASKED: &str = "some tests cannot be asked here";
pub(super) const FAILING: &str = "some tests fail without a change";
pub(super) const SKIPPED: &str = "some tests are skipped";
const NOT_BUILT: &str = "this build can leave the line out";
const AT_BUILD: &str = "it also runs while other code is built";

/// All reasons that leave a question open. The others say that there is nothing to ask.
const UNKNOWN: [&str; 9] = [
    NO_TIME,
    OTHER_TESTS,
    NOT_LOADED,
    TOO_LONG,
    UNASKED,
    FAILING,
    SKIPPED,
    NOT_BUILT,
    AT_BUILD,
];

/// True for a reason that more time takes away.
pub(super) fn needs_time(why: &str) -> bool {
    [NO_TIME, OTHER_TESTS].contains(&why)
}

/// True for a reason that leaves a question open.
pub(super) fn is_unknown(why: &str) -> bool {
    UNKNOWN.contains(&why)
}

/// Asks the tests of `suite`, which is built.
///
/// # Errors
///
/// When there is no test.
pub(super) fn run(suite: &mut dyn Suite, plan: &Plan<'_>) -> Result<Tried, Refusal> {
    let until = plan.clock.at(REACH_PERCENT);
    let mut tests = suite.tests(until)?;
    let mut known = Known::default();
    ask(suite, (&tests, 0), plan, &mut known, until);
    // They wait until the others have said what they know. Without them no mutant can be called
    // unnoticed, so they get up to half of the time.
    let built_by = if plan.clock.is_open() {
        plan.clock.end()
    } else {
        Instant::now() + plan.clock.left() / 2
    };
    let more = suite.more(built_by);
    let is_part = more.is_late;
    let first = tests.len();
    tests.extend(more.tests);
    let late = plan.clock.at(REACH_PERCENT + 10);
    ask(suite, (&tests, first), plan, &mut known, late);
    once_more(suite, &tests, &mut known, late);
    if let Some(fault) = suite.fault() {
        return Err(fault);
    }
    let unloaded = suite.unloaded();
    if tests.is_empty() && !unloaded.is_empty() {
        return Err(Refusal::new(
            format!(
                "the tests do not load: {}",
                few(unloaded.iter().map(String::as_str), 3)
            ),
            "make them load first",
        ));
    }
    if tests.is_empty() {
        return Err(Refusal::new(
            "there is no test",
            "write one for the changed code",
        ));
    }
    let mut tried = Tried {
        asked: known.passes.len(),
        ignored: known.ignored.len(),
        skipped: names(&tests, known.ignored.union(&known.partly)),
        unasked: [plan.unasked, &suite.unasked()].concat(),
        failing: names(&tests, &known.failing()),
        seconds: known
            .seconds
            .iter()
            .map(|(test, seconds)| (tests[*test].name.clone(), *seconds))
            .collect(),
        is_part,
        unloaded,
        ..Tried::default()
    };
    known.tests = tests.len();
    known.doubt = doubt(&tried, &known);
    known.marks = plan.marks.clone();
    let mut open = Vec::new();
    for (place, mutant) in plan.mutants.iter().enumerate() {
        if let Some(answer) = known.first_answer(&tests, *mutant) {
            tried.answers.insert(*mutant, answer);
            continue;
        }
        let mut own = known.reaching(*mutant);
        own.extend(known.beside(&tests, *mutant));
        open.push((place, *mutant, known.cost(&own, plan.threads)));
    }
    // The dear ones last: when the time is over, few are lost.
    open.sort_by(|one, two| {
        let key = |own: &(usize, u32, f64)| if own.2 > CHEAP { own.2 } else { 0.0 };
        key(one).total_cmp(&key(two)).then(one.0.cmp(&two.0))
    });
    for (_, mutant, _) in open {
        let answer = known.answer(suite, (&tests, plan), mutant);
        tried.answers.insert(mutant, answer);
    }
    tried.tests = tests;
    Ok(tried)
}

/// Asks those once more that said nothing useful. A test can fail by chance beside others, and it can
/// need a server on this computer, which is out of reach until a test shows that it needs one.
fn once_more(suite: &dyn Suite, tests: &[Test], known: &mut Known, until: Instant) {
    for test in known.failing().into_iter().take(AGAIN) {
        if Instant::now() >= until {
            return;
        }
        known.hear(suite.reach(tests, &[test], until));
    }
    let failing = known.failing();
    let silent: Vec<usize> = failing.union(&known.ignored).copied().collect();
    if silent.is_empty() || Instant::now() >= until || !suite.set_localhost(Localhost::Open) {
        return;
    }
    known.hear(suite.reach(tests, &silent, until));
    if !silent
        .iter()
        .any(|test| known.passes.get(test) == Some(&true))
    {
        suite.set_localhost(Localhost::Closed);
    }
}

/// Why a test that nobody asked can notice a mutant. Reasons that more time does not take away come
/// first.
fn doubt(tried: &Tried, own: &Known) -> Option<&'static str> {
    let is_cut = own.passes.len() + own.ignored.len() < own.tests || tried.is_part;
    let doubts = [
        (!tried.unloaded.is_empty(), NOT_LOADED),
        (!tried.unasked.is_empty(), UNASKED),
        (!tried.failing.is_empty(), FAILING),
        (!tried.skipped.is_empty(), SKIPPED),
        (is_cut, OTHER_TESTS),
    ];
    let first = doubts.iter().find(|(is_there, _)| *is_there);
    first.map(|(_, why)| *why)
}

fn names<'a>(tests: &[Test], own: impl IntoIterator<Item = &'a usize>) -> Vec<String> {
    let own = own.into_iter();
    own.map(|test| tests[*test].name.clone()).collect()
}

/// Runs the tests from position `first` on with all mutants off: those beside the change, then the
/// quick ones, then those that nobody knows, then the slow ones.
fn ask(
    suite: &dyn Suite,
    (tests, first): (&[Test], usize),
    plan: &Plan<'_>,
    known: &mut Known,
    until: Instant,
) {
    let mut groups: [Vec<usize>; 3] = Default::default();
    let mut slow = Vec::new();
    for (at, test) in tests.iter().enumerate().skip(first) {
        match plan.seconds.get(&test.name) {
            Some(seconds) if *seconds > SLOW => slow.push((!suite.is_near(test), *seconds, at)),
            _ if suite.is_near(test) => groups[0].push(at),
            Some(seconds) if *seconds <= QUICK => groups[1].push(at),
            None => groups[2].push(at),
            Some(seconds) => slow.push((true, *seconds, at)),
        }
    }
    for mut asked in groups {
        while !asked.is_empty() && Instant::now() < until {
            // A few slow ones must not keep the others from being asked.
            let part = until.saturating_duration_since(Instant::now()) / 3;
            let begun = Instant::now();
            let end = until.min(begun + part.max(LEAST));
            let mut lost = known.hear(suite.reach(tests, &asked, end));
            let stuck = lost.drain(..plan.threads.max(1).min(lost.len()));
            let seconds = begun.elapsed().as_secs_f64().max(SLOW * 2.0);
            slow.extend(stuck.map(|at| (!suite.is_near(&tests[at]), seconds, at)));
            asked = lost;
        }
    }
    slow.sort_by(|one, two| one.0.cmp(&two.0).then(one.1.total_cmp(&two.1)));
    for part in slow.chunks(plan.threads.max(1) * 2) {
        if Instant::now() >= until {
            break;
        }
        let asked: Vec<usize> = part.iter().map(|(_, _, at)| *at).collect();
        known.hear(suite.reach(tests, &asked, until));
    }
    for (_, seconds, at) in slow {
        // The next run knows that it waits for long.
        known.seconds.entry(at).or_insert(seconds);
    }
}

/// What the tests said on the code as it is.
#[derive(Debug, Default)]
struct Known {
    /// How many tests there are.
    tests: usize,
    passes: BTreeMap<usize, bool>,
    seconds: BTreeMap<usize, f64>,
    reached: BTreeMap<u32, BTreeSet<usize>>,
    /// The programs in which a mutant ran under the name of no test.
    outside: BTreeMap<u32, BTreeSet<usize>>,
    /// Mutants whose two values are known.
    both: BTreeSet<u32>,
    /// The tests that saw another value.
    infected: BTreeMap<u32, BTreeSet<usize>>,
    ignored: BTreeSet<usize>,
    /// The tests that left a part of themselves out.
    partly: BTreeSet<usize>,
    marks: Marks,
    /// Why a test that nobody asked can notice a mutant. `None` when each test was asked.
    doubt: Option<&'static str>,
}

impl Known {
    /// Keeps what the tests said, and gives those that said nothing.
    fn hear(&mut self, reach: Reach) -> Vec<usize> {
        for test in reach.ignored {
            self.passes.remove(&test);
            self.ignored.insert(test);
        }
        self.partly.extend(reach.partly);
        for told in reach.told {
            self.ignored.remove(&told.test);
            self.passes.insert(told.test, told.passed);
            self.seconds.insert(told.test, told.seconds);
        }
        for (mutant, test) in reach.pairs {
            self.reached.entry(mutant).or_default().insert(test);
        }
        for (mutant, program) in reach.outside {
            self.outside.entry(mutant).or_default().insert(program);
        }
        self.both.extend(reach.both);
        for (mutant, test) in reach.infected {
            self.infected.entry(mutant).or_default().insert(test);
        }
        reach.lost
    }

    /// The tests that fail with all mutants off.
    fn failing(&self) -> BTreeSet<usize> {
        let failing = self.passes.iter().filter(|(_, passes)| !**passes);
        failing.map(|(test, _)| *test).collect()
    }

    /// Why `mutant` is not called unnoticed although all tests that were asked pass.
    fn doubt_about(&self, mutant: u32) -> Option<&'static str> {
        let is_at_build = self.marks.at_build.contains(&mutant);
        self.doubt.or(is_at_build.then_some(AT_BUILD))
    }

    /// The tests that ran `mutant` and pass without it.
    fn reaching(&self, mutant: u32) -> Vec<usize> {
        let all = self.reached.get(&mutant).into_iter().flatten();
        all.filter(|test| self.passes.get(test) == Some(&true))
            .copied()
            .collect()
    }

    /// The tests that may have run `mutant` without their name: all others that pass and stand in a
    /// program in which it ran so.
    fn beside(&self, tests: &[Test], mutant: u32) -> Vec<usize> {
        let Some(programs) = self.outside.get(&mutant) else {
            return Vec::new();
        };
        let known = self.reached.get(&mutant);
        let is_known = |test: &usize| known.is_some_and(|own| own.contains(test));
        let all = self.passes.iter().filter(|(_, passes)| **passes);
        let all = all.map(|(test, _)| *test);
        all.filter(|test| programs.contains(&tests[*test].program) && !is_known(test))
            .collect()
    }

    /// The answer that needs no run, or `None`.
    fn first_answer(&self, tests: &[Test], mutant: u32) -> Option<Answer> {
        if !self.reaching(mutant).is_empty() || !self.beside(tests, mutant).is_empty() {
            return None;
        }
        let is_conditional = self.marks.conditional.contains(&mutant);
        let doubt = self.doubt_about(mutant);
        let why = doubt.or(is_conditional.then_some(NOT_BUILT));
        let state = if why.is_some() {
            MutantState::NotTried
        } else {
            MutantState::Unreached
        };
        Some(Answer {
            state,
            reached_by: Vec::new(),
            noticed_by: Vec::new(),
            why,
            is_outside: false,
            infected: None,
        })
    }

    /// The seconds that the tests `own` take side by side.
    fn cost(&self, own: &[usize], threads: usize) -> f64 {
        let times = own.iter().filter_map(|test| self.seconds.get(test));
        let (sum, most) = times.fold((0.0, 0.0_f64), |(all, top), time| {
            (all + time, top.max(*time))
        });
        let threads = f64::from(u32::try_from(threads.max(1)).unwrap_or(1));
        most.max(sum / threads)
    }

    fn answer(
        &self,
        suite: &dyn Suite,
        (tests, plan): (&[Test], &Plan<'_>),
        mutant: u32,
    ) -> Answer {
        let reached_by = self.reaching(mutant);
        let is_new = |test: &usize| is_new(&tests[*test].name, plan.new_tests);
        // The old ones first: only then is it known that no old test noticed it.
        let (new, old): (Vec<usize>, Vec<usize>) = reached_by.iter().partition(|own| is_new(own));
        let beside = self.beside(tests, mutant);
        let is_outside = !beside.is_empty();
        let mut noticed_by = Vec::new();
        let mut state = MutantState::Survived;
        for (group, from_start) in [(old, false), (new, false), (beside, true)] {
            let cost = self.cost(&group, plan.threads);
            let limit = Duration::try_from_secs_f64(cost * 3.0 + 2.0).unwrap_or_default();
            let limit = limit.max(Duration::from_secs(5));
            let trial = Trial {
                suite,
                tests,
                mutant,
                from_start,
                stop: plan.stop,
                until: (Instant::now() + limit).min(plan.clock.end()),
            };
            let found = if group.is_empty() {
                continue;
            } else if plan.clock.is_over() {
                Err(MutantState::NotTried)
            } else {
                trial.run(group)
            };
            match found {
                Ok(failed) if failed.is_empty() => {}
                Ok(failed) => {
                    noticed_by.extend(failed);
                    state = MutantState::Noticed;
                }
                // The end of the whole run says nothing about the mutant.
                Err(_) if plan.clock.is_over() && state != MutantState::Noticed => {
                    state = MutantState::NotTried;
                }
                Err(broken) if state != MutantState::Noticed => state = broken,
                Err(_) => {}
            }
            if state != MutantState::Survived && plan.stop == Stop::AtFirst {
                break;
            }
        }
        let mut why = match state {
            MutantState::NotTried => Some(NO_TIME),
            MutantState::Slow => Some(TOO_LONG),
            MutantState::Noticed
            | MutantState::Survived
            | MutantState::Unreached
            | MutantState::Equal => None,
        };
        if let (MutantState::Survived, Some(doubt)) = (state, self.doubt_about(mutant)) {
            // Those that were asked pass. That is no answer for the others.
            (state, why) = (MutantState::NotTried, Some(doubt));
        }
        Answer {
            why,
            is_outside,
            infected: self.both.contains(&mutant).then(|| {
                let own = self.infected.get(&mutant);
                own.map_or(0, BTreeSet::len)
            }),
            state,
            reached_by,
            noticed_by,
        }
    }
}

/// True for the test `name` when its function is one of `new`. A test with parameters has them behind
/// its name.
pub(super) fn is_new(name: &str, new: &BTreeSet<String>) -> bool {
    let name = name.split('[').next().unwrap_or(name);
    let last = name.rsplit([':', '.']).next().unwrap_or(name);
    new.contains(last)
}

/// One mutant and one group of its tests.
struct Trial<'a> {
    suite: &'a dyn Suite,
    tests: &'a [Test],
    mutant: u32,
    /// It has to be on while the tests load.
    from_start: bool,
    stop: Stop,
    until: Instant,
}

impl Trial<'_> {
    fn attempt(&self, asked: &[usize]) -> Attempt {
        let of = (self.tests, asked);
        if self.from_start {
            return self
                .suite
                .attempt_from_start(self.mutant, of, self.stop, self.until);
        }
        self.suite.attempt(self.mutant, of, self.stop, self.until)
    }

    /// The tests that noticed the mutant. A test that fails once and passes alone failed by chance,
    /// and the others go on.
    fn run(&self, asked: Vec<usize>) -> Result<Vec<usize>, MutantState> {
        let mut rest = asked;
        loop {
            let own = self.attempt(&rest);
            match own.end {
                End::Late if own.failed.is_empty() => return Err(MutantState::Slow),
                End::Broke if own.failed.is_empty() => {
                    // A busy computer can break a program too.
                    let again = self.attempt(&rest);
                    if again.end == End::Whole && again.failed.is_empty() {
                        return Ok(Vec::new());
                    }
                    return Err(MutantState::Noticed);
                }
                End::Whole | End::Late | End::Broke => {}
            }
            if own.failed.is_empty() {
                return Ok(Vec::new());
            }
            let fails_again = |test: &usize| {
                let again = self.attempt(&[*test]);
                again.end != End::Whole || !again.failed.is_empty()
            };
            if self.stop == Stop::AtEnd {
                let kept = own.failed.into_iter().filter(fails_again);
                return Ok(kept.collect());
            }
            if own.failed.iter().take(CONFIRMED).any(fails_again) {
                return Ok(own.failed);
            }
            rest.retain(|test| !own.failed.contains(test) && !own.passed.contains(test));
            if rest.is_empty() {
                return Ok(Vec::new());
            }
        }
    }
}

#[cfg(test)]
mod tests;
