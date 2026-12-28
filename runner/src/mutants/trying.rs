//! Runs the tests of one language against its mutants: once with all of them off, then with one at a
//! time.
//!
//! Never two at once: they would share the folders of the tests, and then a test fails by chance and
//! hides a mutant that nobody notices.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use super::suite::{Attempt, End, Reach, Stop, Suite, Test};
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
    /// How many tests run side by side.
    pub(super) threads: usize,
}

/// Why a mutant has no answer.
pub(super) const NO_TIME: &str = "the time was over";
pub(super) const OTHER_TESTS: &str = "some tests were not asked";
pub(super) const NOT_LOADED: &str = "some tests do not load";
pub(super) const TOO_LONG: &str = "its tests did not end in time";
const ONLY_FAILING: &str = "only tests that fail without it run it";

/// True for a reason that more time takes away.
pub(super) fn needs_time(why: &str) -> bool {
    [NO_TIME, OTHER_TESTS].contains(&why)
}

/// True for a reason that leaves a question open. The others say that there is nothing to ask.
pub(super) fn is_unknown(why: &str) -> bool {
    needs_time(why) || [NOT_LOADED, TOO_LONG, ONLY_FAILING].contains(&why)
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
    let mut is_part = false;
    // They wait until the others have said what they know.
    let built_by = if plan.clock.is_open() {
        plan.clock.end()
    } else {
        Instant::now() + (plan.clock.left() / 4).min(Duration::from_secs(15))
    };
    if let Some(more) = suite.more(built_by) {
        is_part = more.is_empty();
        let first = tests.len();
        tests.extend(more);
        let late = plan.clock.at(REACH_PERCENT + 10);
        ask(suite, (&tests, first), plan, &mut known, late);
    }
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
        failing: known
            .passes
            .iter()
            .filter(|(_, passes)| !**passes)
            .map(|(test, _)| tests[*test].name.clone())
            .collect(),
        seconds: known
            .seconds
            .iter()
            .map(|(test, seconds)| (tests[*test].name.clone(), *seconds))
            .collect(),
        is_part,
        unloaded,
        ..Tried::default()
    };
    let all_asked = known.passes.len() + known.ignored.len() == tests.len() && !is_part;
    known.doubt = if all_asked {
        (!tried.unloaded.is_empty()).then_some(NOT_LOADED)
    } else {
        Some(OTHER_TESTS)
    };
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
    /// Why a test that nobody asked can notice a mutant. `None` when each test was asked.
    doubt: Option<&'static str>,
}

impl Known {
    /// Keeps what the tests said, and gives those that said nothing.
    fn hear(&mut self, reach: Reach) -> Vec<usize> {
        for told in reach.told {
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
        self.ignored.extend(reach.ignored);
        reach.lost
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
        let has_run = self.reached.contains_key(&mutant) || self.outside.contains_key(&mutant);
        let (state, why) = match self.doubt {
            Some(doubt) => (MutantState::NotTried, Some(doubt)),
            None if has_run => (MutantState::NotTried, Some(ONLY_FAILING)),
            None => (MutantState::Unreached, None),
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
        if let (MutantState::Survived, Some(doubt)) = (state, self.doubt) {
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
                End::Broke if own.failed.is_empty() => return Err(MutantState::Noticed),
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
