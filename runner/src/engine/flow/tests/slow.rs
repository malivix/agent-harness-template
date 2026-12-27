//! The second version: it runs a random function in all ways at once. It knows no blocks, no
//! edges and no bit sets, only states: which place wrote each name last, and which place ran last.

use std::collections::{BTreeMap, BTreeSet};

use super::super::super::facts::SourceLanguage;
use super::program::{Arm, Loop, LoopForm, NAMES, Name, Place, Statement, Try, Value};

/// How a statement ends.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum End {
    Normal,
    Break(Option<String>),
    Continue(Option<String>),
    Return,
    Raise,
    Goto(String),
}

/// The last write of each name, and the place that ran last.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct State {
    names: BTreeMap<String, Place>,
    last: Option<Place>,
}

type States = BTreeSet<State>;
type Ends = BTreeMap<End, States>;

/// What a parameter has as its place: this plus its number.
pub(in crate::engine) const PARAMETER: Place = 1_000_000;

/// What was seen in all ways.
#[derive(Debug)]
pub(in crate::engine) struct Seen {
    language: SourceLanguage,
    /// Each read with a write that it saw.
    pub(in crate::engine) pairs: BTreeSet<(Place, Place)>,
    /// Each read that ran, with those that no write reached.
    pub(in crate::engine) reads: BTreeSet<Place>,
    /// Which place runs right after which one. `None` is the start or the end.
    pub(in crate::engine) follows: BTreeSet<(Option<Place>, Option<Place>)>,
    pub(in crate::engine) has_try: bool,
    /// Inside of a `try` all states go here too, for an error can come at any time.
    raised: Vec<States>,
}

pub(in crate::engine) fn run(language: SourceLanguage, body: &[Statement]) -> Seen {
    let mut seen = Seen {
        language,
        pairs: BTreeSet::new(),
        reads: BTreeSet::new(),
        follows: BTreeSet::new(),
        has_try: false,
        raised: Vec::new(),
    };
    let mut start = State::default();
    for (index, name) in NAMES.iter().enumerate() {
        start.names.insert((*name).to_owned(), PARAMETER + index);
    }
    let ends = seen.block(body, [start].into());
    for state in ends.into_values().flatten() {
        seen.follows.insert((state.last, None));
    }
    seen
}

fn add(ends: &mut Ends, end: End, states: States) {
    if !states.is_empty() {
        ends.entry(end).or_default().extend(states);
    }
}

fn merge(ends: &mut Ends, other: Ends) {
    for (end, states) in other {
        add(ends, end, states);
    }
}

fn take(ends: &mut Ends, end: &End) -> States {
    ends.remove(end).unwrap_or_default()
}

impl Seen {
    fn at(&mut self, states: &mut States, place: Place, change: impl Fn(&mut State)) {
        let old = std::mem::take(states);
        for mut state in old {
            self.follows.insert((state.last, Some(place)));
            state.last = Some(place);
            change(&mut state);
            states.insert(state);
        }
        self.keep(states);
    }

    fn keep(&mut self, states: &States) {
        if let Some(raised) = self.raised.last_mut() {
            raised.extend(states.iter().cloned());
        }
    }

    fn read(&mut self, states: &mut States, (name, place): &Name) {
        for state in states.iter() {
            self.reads.insert(*place);
            if let Some(&write) = state.names.get(name) {
                self.pairs.insert((*place, write));
            }
        }
        self.at(states, *place, |_| {});
    }

    fn write(&mut self, states: &mut States, (name, place): &Name) {
        self.at(states, *place, |state| {
            state.names.insert(name.clone(), *place);
        });
    }

    /// The states in which the value is true, and those in which it is false. A plain value can
    /// be both.
    fn value(&mut self, value: &Value, mut states: States, ends: &mut Ends) -> (States, States) {
        match value {
            Value::Number => {}
            Value::Name(name) => self.read(&mut states, name),
            // It is made here and runs later, so what it reads is not known.
            Value::Reader((_, place)) => self.at(&mut states, *place, |_| {}),
            Value::Writer(name) => {
                let mut before = states.clone();
                self.write(&mut states, name);
                self.at(&mut before, name.1, |_| {});
                states.extend(before);
            }
            Value::Call(values) => {
                for own in values {
                    states = self.both(own, states, ends);
                }
            }
            Value::Not(value) => {
                let (yes, no) = self.value(value, states, ends);
                return (no, yes);
            }
            Value::And(left, right) => {
                let (yes, mut no) = self.value(left, states, ends);
                let (yes, other) = self.value(right, yes, ends);
                no.extend(other);
                return (yes, no);
            }
            Value::Or(left, right) => {
                let (mut yes, no) = self.value(left, states, ends);
                let (other, no) = self.value(right, no, ends);
                yes.extend(other);
                return (yes, no);
            }
            Value::Choice(own) => {
                let [tested, first, second] = &**own;
                let (yes, no) = self.value(tested, states, ends);
                states = self.both(first, yes, ends);
                states.extend(self.both(second, no, ends));
            }
            Value::Tried(value) => {
                states = self.both(value, states, ends);
                add(ends, End::Return, states.clone());
            }
        }
        (states.clone(), states)
    }

    fn both(&mut self, value: &Value, states: States, ends: &mut Ends) -> States {
        let (mut yes, no) = self.value(value, states, ends);
        yes.extend(no);
        yes
    }

    fn block(&mut self, body: &[Statement], first: States) -> Ends {
        let mut ends = Ends::new();
        // Where to go on: at a statement, with these states.
        let mut waiting = vec![(0, first)];
        let mut known: BTreeMap<usize, States> = BTreeMap::new();
        while let Some((place, new)) = waiting.pop() {
            let known = known.entry(place).or_default();
            let mut states: States = new.difference(known).cloned().collect();
            known.extend(states.iter().cloned());
            for own in &body[place..] {
                if states.is_empty() {
                    break;
                }
                let mut own_ends = self.statement(own, states);
                states = take(&mut own_ends, &End::Normal);
                merge(&mut ends, own_ends);
            }
            add(&mut ends, End::Normal, states);
            for (target, own) in body.iter().enumerate() {
                if let Statement::Label(label) = own {
                    waiting.push((target, take(&mut ends, &End::Goto(label.clone()))));
                }
            }
            waiting.retain(|(_, left)| !left.is_empty());
        }
        ends
    }

    fn statement(&mut self, own: &Statement, mut states: States) -> Ends {
        let mut ends = Ends::new();
        self.keep(&states);
        let normal = match own {
            Statement::Write(name, value) => {
                states = self.both(value, states, &mut ends);
                self.write(&mut states, name);
                states
            }
            Statement::Add(name, value) => {
                self.read(&mut states, name);
                states = self.both(value, states, &mut ends);
                self.write(&mut states, name);
                states
            }
            Statement::OrWrite(name, value) => {
                self.read(&mut states, name);
                let before = states.clone();
                states = self.both(value, states, &mut ends);
                self.write(&mut states, name);
                states.extend(before);
                states
            }
            Statement::Run(value) | Statement::Defer(value) | Statement::Yield(value) => {
                self.both(value, states, &mut ends)
            }
            Statement::If(arms, other) => self.branch(arms, other.as_deref(), states, &mut ends),
            Statement::IfLet(name, value, guard, body) => {
                let mut after = self.both(value, states, &mut ends);
                let mut fits = after.clone();
                self.write(&mut fits, name);
                if let Some(guard) = guard {
                    fits = self.both(guard, fits, &mut ends);
                    after.extend(fits.iter().cloned());
                }
                after.extend(self.inside(body, fits, &mut ends));
                after
            }
            Statement::LetElse(name, value, body) => {
                states = self.both(value, states, &mut ends);
                let other = self.inside(body, states.clone(), &mut ends);
                assert!(other.is_empty(), "its block leaves");
                self.write(&mut states, name);
                states
            }
            Statement::Loop(own) => self.repeat(own, states, &mut ends),
            Statement::Block(label, body) => {
                let mut after = self.inside(body, states, &mut ends);
                after.extend(take(&mut ends, &End::Break(Some(label.clone()))));
                after
            }
            Statement::Switch(value, arms, default) => {
                states = self.both(value, states, &mut ends);
                self.switch(arms, default.as_ref(), states, &mut ends)
            }
            Statement::Try(own) => self.guarded(own, states, &mut ends),
            Statement::With(name, value, body) => {
                states = self.both(value, states, &mut ends);
                self.write(&mut states, name);
                self.managed(body, states, &mut ends)
            }
            Statement::Break(label) => leave(&mut ends, End::Break(label.clone()), states),
            Statement::Continue(label) => leave(&mut ends, End::Continue(label.clone()), states),
            Statement::Goto(label) => leave(&mut ends, End::Goto(label.clone()), states),
            Statement::Return(value) => {
                if let Some(value) = value {
                    states = self.both(value, states, &mut ends);
                }
                leave(&mut ends, End::Return, states)
            }
            Statement::Throw(value) => {
                states = self.both(value, states, &mut ends);
                leave(&mut ends, End::Raise, states)
            }
            Statement::Label(_) => states,
        };
        self.keep(&normal);
        add(&mut ends, End::Normal, normal);
        ends
    }

    fn branch(
        &mut self,
        arms: &[(Value, Vec<Statement>)],
        other: Option<&[Statement]>,
        mut states: States,
        ends: &mut Ends,
    ) -> States {
        let mut after = States::new();
        for (value, body) in arms {
            let (yes, no) = self.value(value, states, ends);
            after.extend(self.inside(body, yes, ends));
            states = no;
        }
        after.extend(match other {
            Some(other) => self.inside(other, states, ends),
            None => states,
        });
        after
    }

    fn inside(&mut self, body: &[Statement], states: States, ends: &mut Ends) -> States {
        let mut own = self.block(body, states);
        let normal = take(&mut own, &End::Normal);
        merge(ends, own);
        normal
    }

    fn repeat(&mut self, own: &Loop, mut states: States, ends: &mut Ends) -> States {
        let mut after = States::new();
        let mut done = States::new();
        if let LoopForm::Count(first, ..) = &own.form {
            states = take(&mut self.statement(first, states), &End::Normal);
        }
        if let LoopForm::Each(_, value) = &own.form {
            states = self.both(value, states, ends);
        }
        let mut known = States::new();
        while !states.is_subset(&known) {
            let new: States = states.difference(&known).cloned().collect();
            known.extend(new.iter().cloned());
            let (mut body, no) = match &own.form {
                LoopForm::While(value) | LoopForm::Count(_, value, _) => {
                    self.value(value, new, ends)
                }
                LoopForm::Each(name, _) => {
                    let mut body = new.clone();
                    self.write(&mut body, name);
                    (body, new)
                }
                LoopForm::Endless | LoopForm::Until(_) => (new, States::new()),
            };
            done.extend(no);
            let mut own_ends = self.block(&own.body, body);
            body = take(&mut own_ends, &End::Normal);
            for label in [None, own.label.clone()] {
                body.extend(take(&mut own_ends, &End::Continue(label.clone())));
                after.extend(take(&mut own_ends, &End::Break(label)));
            }
            merge(ends, own_ends);
            states = match &own.form {
                LoopForm::Count(_, _, update) => {
                    take(&mut self.statement(update, body), &End::Normal)
                }
                LoopForm::Until(value) => {
                    let (again, end) = self.value(value, body, ends);
                    done.extend(end);
                    again
                }
                LoopForm::While(_) | LoopForm::Endless | LoopForm::Each(..) => body,
            };
        }
        after.extend(match &own.last {
            Some(last) => self.inside(last, done, ends),
            None => done,
        });
        after
    }

    fn switch(
        &mut self,
        arms: &[Arm],
        default: Option<&(usize, Vec<Statement>)>,
        mut states: States,
        ends: &mut Ends,
    ) -> States {
        let has_guards = matches!(self.language, SourceLanguage::Rust | SourceLanguage::Python);
        let mut entered = Vec::new();
        for arm in arms {
            if !has_guards {
                // `case b:` compares: that `b` is true says nothing.
                states = self.both(&arm.tested, states, ends);
                entered.push(states.clone());
                continue;
            }
            // The guard is only asked when the pattern fits.
            let mut fits = states.clone();
            if let Some(name) = &arm.made {
                self.write(&mut fits, name);
            }
            let (yes, no) = self.value(&arm.tested, fits, ends);
            entered.push(yes);
            states.extend(no);
        }
        let mut after = States::new();
        let mut falling = States::new();
        let mut left = states;
        // The default can stand behind the last arm too.
        let mut rows = arms.iter().zip(entered);
        for index in 0..=arms.len() {
            if let Some((_, body)) = default.filter(|(place, _)| *place == index) {
                falling.extend(std::mem::take(&mut left));
                after.extend(self.arm(body, std::mem::take(&mut falling), ends));
            }
            if let Some((arm, own)) = rows.next() {
                falling.extend(own);
                let end = self.arm(&arm.body, std::mem::take(&mut falling), ends);
                if arm.falls {
                    falling = end;
                } else {
                    after.extend(end);
                }
            }
        }
        after.extend(left);
        after.extend(take(ends, &End::Break(Some(SWITCH.to_owned()))));
        after
    }

    fn arm(&mut self, body: &[Statement], states: States, ends: &mut Ends) -> States {
        let mut own = self.block(body, states);
        let mut normal = take(&mut own, &End::Normal);
        if matches!(
            self.language,
            SourceLanguage::Go | SourceLanguage::TypeScript
        ) {
            // It never falls: `break` ends the whole statement. The caller takes it from here.
            let left = take(&mut own, &End::Break(None));
            add(&mut own, End::Break(Some(SWITCH.to_owned())), left);
        }
        merge(ends, own);
        self.keep(&normal);
        std::mem::take(&mut normal)
    }

    /// What a `with` opened can end each error of its block, or let it go on.
    fn managed(&mut self, body: &[Statement], states: States, ends: &mut Ends) -> States {
        self.has_try = true;
        self.raised.push(States::new());
        self.keep(&states);
        let mut inside = Ends::new();
        let mut after = self.inside(body, states, &mut inside);
        self.keep(&after);
        let mut caught = self.raised.pop().unwrap();
        caught.extend(take(&mut inside, &End::Raise));
        after.extend(caught.iter().cloned());
        match self.raised.last_mut() {
            Some(raised) => raised.extend(caught),
            None => add(&mut inside, End::Raise, caught),
        }
        merge(ends, inside);
        after
    }

    /// `finally` runs once for all that come to it, and then each goes on where it wanted to. This
    /// is what the graph promises: it does not keep the ways through `finally` apart.
    fn guarded(&mut self, own: &Try, mut states: States, ends: &mut Ends) -> States {
        self.has_try = true;
        let mut inside = Ends::new();
        if own.finally.is_some() {
            self.raised.push(States::new());
        }
        let has_handler = !own.handlers.is_empty();
        if has_handler {
            self.raised.push(States::new());
        }
        self.keep(&states);
        states = self.inside(&own.body, states, &mut inside);
        let mut caught = States::new();
        if has_handler {
            caught = self.raised.pop().unwrap();
            caught.extend(take(&mut inside, &End::Raise));
        }
        self.keep(&states);
        if let Some(other) = &own.other {
            states = self.inside(other, states, &mut inside);
        }
        self.keep(&caught);
        for (takes_all, name, body) in &own.handlers {
            let mut fits = caught.clone();
            if *takes_all {
                caught.clear();
            }
            if let Some(name) = name {
                self.write(&mut fits, name);
            }
            states.extend(self.inside(body, fits, &mut inside));
        }
        add(&mut inside, End::Raise, caught);
        add(&mut inside, End::Normal, states);
        if let Some(finally) = &own.finally {
            add(&mut inside, End::Raise, self.raised.pop().unwrap());
            let all: States = inside.values().flatten().cloned().collect();
            let after = self.inside(finally, all, ends);
            for end in std::mem::take(&mut inside).into_keys() {
                add(&mut inside, end, after.clone());
            }
        }
        let normal = take(&mut inside, &End::Normal);
        if let Some(raised) = self.raised.last_mut() {
            raised.extend(take(&mut inside, &End::Raise));
        }
        merge(ends, inside);
        normal
    }
}

/// The label that stands for the end of a `switch`.
const SWITCH: &str = " switch";

fn leave(ends: &mut Ends, end: End, states: States) -> States {
    add(ends, end, states);
    States::new()
}
