//! The order of the work, with a suite that only counts.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use super::super::sandbox::Localhost;
use super::super::suite::{Built, More, Reach, Told};
use super::*;
use MutantState::{NotTried, Noticed, Slow, Survived, Unreached};

/// How a test takes a mutant.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Fails,
    /// Only when others run beside it.
    FailsByChance,
    Breaks,
    Hangs,
}

/// Tests by name, what they reach, and how they take it.
#[derive(Default)]
struct Fake {
    tests: Vec<&'static str>,
    more: Option<Vec<&'static str>>,
    reaches: Vec<(&'static str, u32)>,
    /// Mutants that a program runs which some test of the program with this number starts.
    outside: Vec<(u32, usize)>,
    /// Parts of the tests that do not load.
    unloaded: Vec<&'static str>,
    ways: Vec<(&'static str, u32, Way)>,
    red: Vec<&'static str>,
    /// The project leaves them out.
    skipped: Vec<&'static str>,
    /// They pass only when they are asked alone.
    shaky: Vec<&'static str>,
    /// They pass only when this computer can be reached.
    calling: Vec<&'static str>,
    is_open: Cell<bool>,
    unasked: Vec<&'static str>,
    /// They end only when they are asked alone.
    stuck: Vec<&'static str>,
    /// How many tests each run without a mutant asked.
    reached: RefCell<Vec<usize>>,
    /// Each run of tests with a mutant: its number and how many were asked.
    attempts: RefCell<Vec<(u32, Vec<String>)>>,
    running: Cell<u32>,
}

fn tests_of(names: &[&str], program: usize) -> Vec<Test> {
    let test = |name: &&str| Test {
        program,
        name: (*name).to_owned(),
    };
    names.iter().map(test).collect()
}

impl Suite for Fake {
    fn add_switch(&mut self, _: &mut BTreeMap<PathBuf, String>) -> Result<(), Refusal> {
        Ok(())
    }

    fn build(&mut self, _: Instant) -> Result<Built, Refusal> {
        Ok(Built::Ready)
    }

    fn tests(&mut self, _: Instant) -> Result<Vec<Test>, Refusal> {
        Ok(tests_of(&self.tests, 0))
    }

    /// An empty list stands for one that was not built in time.
    fn more(&mut self, _: Instant) -> More {
        let more = self.more.as_ref().map(|more| tests_of(more, 1));
        More {
            is_late: more.as_ref().is_some_and(Vec::is_empty),
            tests: more.unwrap_or_default(),
        }
    }

    fn unasked(&self) -> Vec<String> {
        self.unasked.iter().map(|own| (*own).to_owned()).collect()
    }

    fn set_localhost(&self, to: Localhost) -> bool {
        self.is_open.set(to == Localhost::Open);
        true
    }

    fn is_near(&self, _: &Test) -> bool {
        false
    }

    fn unloaded(&self) -> Vec<String> {
        self.unloaded.iter().map(|own| (*own).to_owned()).collect()
    }

    fn reach(&self, tests: &[Test], asked: &[usize], _: Instant) -> Reach {
        self.reached.borrow_mut().push(asked.len());
        let is_stuck = |at: &&usize| asked.len() > 1 && self.stuck.contains(&&*tests[**at].name);
        let end = asked.iter().position(|at| is_stuck(&at));
        let (asked, lost) = asked.split_at(end.unwrap_or(asked.len()));
        let is_in = |names: &[&str], test: usize| names.contains(&&*tests[test].name);
        let (skipped, asked): (Vec<usize>, Vec<usize>) = asked
            .iter()
            .copied()
            .partition(|test| is_in(&self.skipped, *test));
        let told = asked.iter().map(|&test| Told {
            test,
            passed: !is_in(&self.red, test)
                && (!is_in(&self.shaky, test) || asked.len() == 1)
                && (!is_in(&self.calling, test) || self.is_open.get()),
            seconds: 0.01,
        });
        let place = |name: &str| asked.iter().copied().find(|&at| tests[at].name == name);
        let named = self.reaches.iter();
        let named = named.filter_map(|(name, id)| place(name).map(|at| (*id, at)));
        let has_run =
            |(_, program): &&(u32, usize)| asked.iter().any(|at| tests[*at].program == *program);
        Reach {
            told: told.collect(),
            pairs: named.collect(),
            outside: self.outside.iter().filter(has_run).copied().collect(),
            lost: lost.to_vec(),
            ignored: skipped,
            ..Reach::default()
        }
    }

    fn attempt(
        &self,
        mutant: u32,
        (tests, asked): (&[Test], &[usize]),
        _: Stop,
        _: Instant,
    ) -> Attempt {
        assert_eq!(self.running.replace(1), 0, "never two at once");
        let names = asked.iter().map(|&at| tests[at].name.clone()).collect();
        self.attempts.borrow_mut().push((mutant, names));
        let way = |at: usize| {
            let mut ways = self.ways.iter();
            let own = ways.find(|(name, id, _)| *id == mutant && tests[at].name == *name);
            own.map(|(_, _, way)| *way)
        };
        let mut own = Attempt {
            passed: Vec::new(),
            failed: Vec::new(),
            end: End::Whole,
        };
        for &at in asked {
            match way(at) {
                Some(Way::Fails) => own.failed.push(at),
                Some(Way::FailsByChance) if asked.len() > 1 => {
                    own.failed.push(at);
                    break;
                }
                Some(Way::Breaks) => own.end = End::Broke,
                Some(Way::Hangs) => own.end = End::Late,
                Some(Way::FailsByChance) | None => own.passed.push(at),
            }
        }
        self.running.set(0);
        own
    }
}

fn plan<'a>(mutants: &'a [u32], new: &'a BTreeSet<String>, stop: Stop) -> Plan<'a> {
    static NONE: BTreeMap<String, f64> = BTreeMap::new();
    static NO_MARKS: Marks = Marks {
        conditional: BTreeSet::new(),
        at_build: BTreeSet::new(),
    };
    Plan {
        mutants,
        new_tests: new,
        stop,
        clock: Clock::new(Instant::now(), Some(Duration::from_secs(600))),
        seconds: &NONE,
        marks: &NO_MARKS,
        unasked: &[],
        threads: 4,
    }
}

fn states(tried: &Tried) -> Vec<MutantState> {
    tried.answers.values().map(|own| own.state).collect()
}

#[test]
fn each_mutant_gets_the_answer_of_the_tests_that_run_it() {
    let mut fake = Fake {
        tests: vec!["a", "b"],
        reaches: vec![("a", 1), ("a", 2), ("b", 2), ("b", 3), ("b", 4)],
        ways: vec![
            ("b", 2, Way::Fails),
            ("b", 3, Way::Breaks),
            ("b", 4, Way::Hangs),
        ],
        ..Fake::default()
    };
    let none = BTreeSet::new();
    let ids = [1, 2, 3, 4, 5];
    let tried = run(&mut fake, &plan(&ids, &none, Stop::AtFirst)).unwrap();
    assert_eq!(
        states(&tried),
        [Survived, Noticed, Noticed, Slow, Unreached]
    );
    assert_eq!(tried.answers[&4].why, Some(TOO_LONG));
    assert_eq!(tried.answers[&2].noticed_by, [1]);
    // Only the tests that run it, and one more run for the one that failed.
    let own = fake.attempts.borrow();
    let own = own.iter().filter(|(id, _)| *id == 2);
    let own: Vec<_> = own.map(|(_, names)| names.join(" ")).collect();
    assert_eq!(own, ["a b", "b"]);
}

#[test]
fn a_test_that_fails_by_chance_hides_no_survivor() {
    let mut fake = Fake {
        tests: vec!["a", "b", "c"],
        reaches: vec![("a", 1), ("b", 1), ("c", 1)],
        ways: vec![("a", 1, Way::FailsByChance)],
        ..Fake::default()
    };
    let none = BTreeSet::new();
    let tried = run(&mut fake, &plan(&[1], &none, Stop::AtFirst)).unwrap();
    assert_eq!(states(&tried), [MutantState::Survived]);
    let own = fake.attempts.borrow();
    let own: Vec<_> = own.iter().map(|(_, names)| names.join(" ")).collect();
    assert_eq!(own, ["a b c", "a", "b c"], "the others go on");
}

#[test]
fn old_tests_are_asked_before_new_ones() {
    let fake = || Fake {
        tests: vec!["m::old", "m::young"],
        reaches: vec![
            ("m::old", 1),
            ("m::young", 1),
            ("m::old", 2),
            ("m::young", 2),
        ],
        ways: vec![
            ("m::old", 1, Way::Fails),
            ("m::young", 1, Way::Fails),
            ("m::young", 2, Way::Fails),
        ],
        ..Fake::default()
    };
    let new = BTreeSet::from(["young".to_owned()]);
    let tried = run(&mut fake(), &plan(&[1, 2], &new, Stop::AtFirst)).unwrap();
    assert_eq!(tried.answers[&1].noticed_by, [0]);
    assert_eq!(tried.answers[&2].noticed_by, [1]);
    // A sample needs the answer of each test.
    let whole = run(&mut fake(), &plan(&[1, 2], &new, Stop::AtEnd)).unwrap();
    assert_eq!(whole.answers[&1].noticed_by, [0, 1]);
}

#[test]
fn tests_that_were_not_built_leave_a_doubt() {
    let mut fake = Fake {
        tests: vec!["a"],
        more: Some(Vec::new()),
        ..Fake::default()
    };
    let none = BTreeSet::new();
    let tried = run(&mut fake, &plan(&[1], &none, Stop::AtFirst)).unwrap();
    assert_eq!(states(&tried), [MutantState::NotTried]);
    assert!(tried.is_part);
    fake.more = Some(vec!["far"]);
    let whole = run(&mut fake, &plan(&[1], &none, Stop::AtFirst)).unwrap();
    assert_eq!(states(&whole), [MutantState::Unreached]);
}

#[test]
fn a_change_is_unnoticed_only_when_each_test_was_asked() {
    let fake = || Fake {
        tests: vec!["a", "b"],
        reaches: vec![("a", 1), ("b", 2)],
        ways: vec![("b", 2, Way::Fails)],
        ..Fake::default()
    };
    let none = BTreeSet::new();
    let asked = |mut own: Fake| {
        let tried = run(&mut own, &plan(&[1, 2], &none, Stop::AtFirst)).unwrap();
        let why = tried.answers[&1].why;
        (states(&tried), why)
    };
    assert_eq!(asked(fake()), (vec![Survived, Noticed], None));
    let part = Fake {
        more: Some(Vec::new()),
        ..fake()
    };
    assert_eq!(asked(part), (vec![NotTried, Noticed], Some(OTHER_TESTS)));
    let broken = Fake {
        unloaded: vec!["tests/test_c.py"],
        ..fake()
    };
    assert_eq!(asked(broken), (vec![NotTried, Noticed], Some(NOT_LOADED)));
    let red = Fake {
        tests: vec!["a", "b", "red"],
        red: vec!["red"],
        ..fake()
    };
    assert_eq!(asked(red), (vec![NotTried, Noticed], Some(FAILING)));
    let skipped = Fake {
        tests: vec!["a", "b", "only on Windows"],
        skipped: vec!["only on Windows"],
        ..fake()
    };
    assert_eq!(asked(skipped), (vec![NotTried, Noticed], Some(SKIPPED)));
    let other = Fake {
        unasked: vec!["the tests in `fuzz`"],
        ..fake()
    };
    assert_eq!(asked(other), (vec![NotTried, Noticed], Some(UNASKED)));
}

#[test]
fn a_change_that_a_build_can_leave_out_or_run_itself_is_not_judged_by_tests_alone() {
    let mut fake = Fake {
        tests: vec!["a"],
        reaches: vec![("a", 1), ("a", 3)],
        ..Fake::default()
    };
    let none = BTreeSet::new();
    let marks = Marks {
        conditional: BTreeSet::from([1, 2]),
        at_build: BTreeSet::from([3]),
    };
    let marked = Plan {
        marks: &marks,
        ..plan(&[1, 2, 3], &none, Stop::AtFirst)
    };
    let tried = run(&mut fake, &marked).unwrap();
    assert_eq!(states(&tried), [Survived, NotTried, NotTried]);
    assert_eq!(tried.answers[&2].why, Some(NOT_BUILT));
    assert_eq!(tried.answers[&3].why, Some(AT_BUILD));
}

#[test]
fn a_test_that_failed_by_chance_or_for_want_of_a_server_is_asked_once_more() {
    let fake = |calling| Fake {
        tests: vec!["a", "shaky", "calling"],
        reaches: vec![("a", 1)],
        shaky: vec!["shaky"],
        calling,
        ..Fake::default()
    };
    let none = BTreeSet::new();
    let mut quiet = fake(Vec::new());
    let tried = run(&mut quiet, &plan(&[1], &none, Stop::AtFirst)).unwrap();
    assert_eq!(states(&tried), [Survived]);
    assert!(!quiet.is_open.get(), "no test needs it");
    let mut own = fake(vec!["calling"]);
    let answered = run(&mut own, &plan(&[1], &none, Stop::AtFirst)).unwrap();
    assert_eq!(states(&answered), [Survived]);
    assert!(own.is_open.get());
    let mut red = Fake {
        red: vec!["calling"],
        ..fake(Vec::new())
    };
    let failed = run(&mut red, &plan(&[1], &none, Stop::AtFirst)).unwrap();
    assert_eq!(failed.failing, ["calling"]);
    assert!(!red.is_open.get(), "it helps nobody");
}

#[test]
fn a_project_whose_tests_do_not_load_is_not_one_without_tests() {
    let none = BTreeSet::new();
    let ask = |unloaded| {
        let mut own = Fake {
            unloaded,
            ..Fake::default()
        };
        run(&mut own, &plan(&[1], &none, Stop::AtFirst))
            .unwrap_err()
            .why
    };
    assert_eq!(ask(vec!["test_a.py"]), "the tests do not load: test_a.py");
    assert_eq!(ask(Vec::new()), "there is no test");
}

/// The tests `far` and `off` start a program, and nobody sees which of them runs the change there.
#[test]
fn a_change_that_a_started_program_runs_is_shown_to_all_tests_beside_it() {
    let fake = |ways| Fake {
        tests: vec!["near"],
        more: Some(vec!["far", "off"]),
        reaches: vec![("near", 1)],
        outside: vec![(1, 1)],
        ways,
        ..Fake::default()
    };
    let none = BTreeSet::new();
    let mut noticed = fake(vec![("far", 1, Way::Fails)]);
    let tried = run(&mut noticed, &plan(&[1], &none, Stop::AtFirst)).unwrap();
    assert_eq!(states(&tried), [Noticed]);
    assert_eq!(tried.answers[&1].noticed_by, [1]);
    let mut missed = fake(Vec::new());
    let whole = run(&mut missed, &plan(&[1], &none, Stop::AtFirst)).unwrap();
    assert_eq!(states(&whole), [Survived]);
    assert_eq!(whole.answers[&1].reached_by, [0], "it is known of one");
    let own = missed.attempts.borrow();
    let own: Vec<_> = own.iter().map(|(_, names)| names.join(" ")).collect();
    assert_eq!(own, ["near", "far off"]);
}

#[test]
fn when_the_time_is_over_nothing_is_claimed() {
    let mut fake = Fake {
        tests: vec!["a"],
        reaches: vec![("a", 1)],
        ..Fake::default()
    };
    let none = BTreeSet::new();
    let over = Plan {
        clock: Clock::new(Instant::now(), Some(Duration::ZERO)),
        ..plan(&[1], &none, Stop::AtFirst)
    };
    let tried = run(&mut fake, &over).unwrap();
    assert_eq!(states(&tried), [MutantState::NotTried]);
    assert_eq!(fake.attempts.borrow().len(), 0);
}

#[test]
fn a_test_that_does_not_end_keeps_no_other_from_being_asked() {
    let mut fake = Fake {
        tests: vec!["a", "endless", "b", "c"],
        reaches: vec![("a", 1), ("endless", 2), ("b", 3), ("c", 3)],
        stuck: vec!["endless"],
        ..Fake::default()
    };
    let none = BTreeSet::new();
    let ids = [1, 2, 3];
    let one = Plan {
        threads: 1,
        ..plan(&ids, &none, Stop::AtFirst)
    };
    let tried = run(&mut fake, &one).unwrap();
    assert_eq!(states(&tried), [Survived, Survived, Survived]);
    assert_eq!(
        *fake.reached.borrow(),
        [4, 2, 1],
        "the rest, then the slow one alone"
    );
}
