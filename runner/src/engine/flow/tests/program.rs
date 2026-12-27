//! Random functions: a plain tree of statements, its text in each language, and nothing of the
//! engine.

use std::fmt::Write as _;

use super::super::super::facts::SourceLanguage;
use crate::fixture::Random;

/// A place in the text where a name is written or read.
pub(in crate::engine) type Place = usize;

/// A name and its place.
pub(in crate::engine) type Name = (String, Place);

#[derive(Clone, Debug)]
pub(in crate::engine) enum Value {
    Number,
    Name(Name),
    Call(Vec<Value>),
    Not(Box<Value>),
    And(Box<Value>, Box<Value>),
    Or(Box<Value>, Box<Value>),
    /// The first one decides.
    Choice(Box<[Value; 3]>),
    /// A closure that reads the name, or writes it.
    Reader(Name),
    Writer(Name),
    /// `f(a)?`.
    Tried(Box<Value>),
}

#[derive(Clone, Debug)]
pub(in crate::engine) struct Arm {
    pub(in crate::engine) tested: Value,
    /// The name that the pattern makes.
    pub(in crate::engine) made: Option<Name>,
    pub(in crate::engine) body: Vec<Statement>,
    pub(in crate::engine) falls: bool,
}

#[derive(Clone, Debug)]
pub(in crate::engine) struct Loop {
    pub(in crate::engine) label: Option<String>,
    pub(in crate::engine) form: LoopForm,
    pub(in crate::engine) body: Vec<Statement>,
    pub(in crate::engine) last: Option<Vec<Statement>>,
}

#[derive(Clone, Debug)]
pub(in crate::engine) enum LoopForm {
    While(Value),
    Until(Value),
    Endless,
    Each(Name, Value),
    Count(Box<Statement>, Value, Box<Statement>),
}

#[derive(Clone, Debug)]
pub(in crate::engine) struct Try {
    pub(in crate::engine) body: Vec<Statement>,
    /// Whether it takes all errors, and the name of the error.
    pub(in crate::engine) handlers: Vec<(bool, Option<Name>, Vec<Statement>)>,
    pub(in crate::engine) other: Option<Vec<Statement>>,
    pub(in crate::engine) finally: Option<Vec<Statement>>,
}

#[derive(Clone, Debug)]
pub(in crate::engine) enum Statement {
    Write(Name, Value),
    /// `a += b`: the first place reads and writes.
    Add(Name, Value),
    /// `a ||= b`.
    OrWrite(Name, Value),
    Run(Value),
    Defer(Value),
    Yield(Value),
    If(Vec<(Value, Vec<Statement>)>, Option<Vec<Statement>>),
    /// `if let Some(p) = a && b {}`.
    IfLet(Name, Value, Option<Value>, Vec<Statement>),
    /// `let Some(p) = a else {}`. The block leaves.
    LetElse(Name, Value, Vec<Statement>),
    Loop(Loop),
    Block(String, Vec<Statement>),
    Switch(Value, Vec<Arm>, Option<(usize, Vec<Statement>)>),
    Try(Try),
    /// `with g(a) as b:` of Python.
    With(Name, Value, Vec<Statement>),
    Break(Option<String>),
    Continue(Option<String>),
    Return(Option<Value>),
    Throw(Value),
    Label(String),
    Goto(String),
}

/// Makes functions of one language.
pub(in crate::engine) struct Maker<'a> {
    random: &'a mut Random,
    language: SourceLanguage,
    names: Vec<String>,
    places: usize,
    count: usize,
    /// How many statements it may still make.
    left: u32,
    /// The labels of the loops and blocks around: true for a loop.
    around: Vec<(Option<String>, bool)>,
    gotos: Vec<String>,
}

pub(in crate::engine) const NAMES: [&str; 3] = ["a", "b", "c"];

impl<'a> Maker<'a> {
    pub(in crate::engine) fn new(random: &'a mut Random, language: SourceLanguage) -> Self {
        Self {
            random,
            language,
            names: NAMES.map(str::to_owned).to_vec(),
            places: 0,
            count: 0,
            left: 0,
            around: Vec::new(),
            gotos: Vec::new(),
        }
    }

    pub(in crate::engine) fn function(&mut self) -> Vec<Statement> {
        self.left = 2 + self.random.below(9);
        let mut body = self.block(0);
        let go = self.language == SourceLanguage::Go;
        if go && self.random.below(3) == 0 {
            // Go lets a jump leave blocks and not enter one, so all labels stand outside.
            let label = self.fresh("L");
            let place = self.below(body.len() + 1);
            body.splice(place..place, [Statement::Label(label.clone())]);
            self.gotos.push(label.clone());
            let jump = vec![Statement::Goto(label)];
            let tested = self.value(1);
            let jump = Statement::If(vec![(tested, jump)], None);
            put(&mut body, jump, self.random);
        }
        body
    }

    fn below(&mut self, limit: usize) -> usize {
        self.random.below(u32::try_from(limit).unwrap()) as usize
    }

    fn one_of(&mut self, names: &[String]) -> String {
        self.random.pick(names).unwrap().clone()
    }

    fn chance(&mut self, of: u32) -> bool {
        self.random.below(of) == 0
    }

    fn fresh(&mut self, start: &str) -> String {
        self.count += 1;
        format!("{start}{}", self.count)
    }

    fn place(&mut self) -> Place {
        self.places += 1;
        self.places - 1
    }

    /// A name that can be written: patterns of Rust make constants.
    fn target(&mut self) -> Name {
        let name = NAMES[self.below(NAMES.len())].to_owned();
        (name, self.place())
    }

    fn read(&mut self) -> Name {
        let row = self.below(self.names.len());
        let name = self.names[row].clone();
        (name, self.place())
    }

    fn value(&mut self, depth: u32) -> Value {
        use SourceLanguage::{Go, Python, Rust};
        let pair = |own: &mut Self| {
            (
                Box::new(own.value(depth + 1)),
                Box::new(own.value(depth + 1)),
            )
        };
        let pick = if depth > 2 {
            self.random.below(5)
        } else {
            self.random.below(16)
        };
        match pick {
            0 => Value::Number,
            5 | 6 => {
                let count = 1 + self.below(2);
                Value::Call((0..count).map(|_| self.value(depth + 1)).collect())
            }
            7 | 8 => {
                let (left, right) = pair(self);
                Value::And(left, right)
            }
            9 | 10 => {
                let (left, right) = pair(self);
                Value::Or(left, right)
            }
            11 => Value::Not(Box::new(self.value(depth + 1))),
            12 | 13 if self.language != Go => {
                Value::Choice(Box::new([(); 3].map(|()| self.value(depth + 1))))
            }
            14 if self.chance(2) => {
                if self.language == Python || self.chance(2) {
                    Value::Reader(self.read())
                } else {
                    Value::Writer(self.target())
                }
            }
            15 if self.language == Rust => Value::Tried(Box::new(self.value(depth + 1))),
            _ => Value::Name(self.read()),
        }
    }

    fn block(&mut self, depth: u32) -> Vec<Statement> {
        let count = 1 + self.below(4);
        let names = self.names.len();
        let mut list = Vec::new();
        for _ in 0..count {
            if self.left == 0 {
                break;
            }
            self.left -= 1;
            list.push(self.statement(depth));
        }
        self.names.truncate(names);
        list
    }

    fn made(&mut self) -> Name {
        let name = self.fresh("p");
        self.names.push(name.clone());
        (name, self.place())
    }

    fn statement(&mut self, depth: u32) -> Statement {
        let pick = self.random.below(if depth > 3 { 10 } else { 26 });
        match pick {
            0..=3 => self.write(),
            4 => Statement::Run(self.value(0)),
            5..=9 => self.leave(),
            10..=13 => self.branch(depth),
            14..=17 => self.repeat(depth),
            18 | 19 => self.switch(depth),
            20..=23 => self.special(depth),
            _ => self.own_form(depth),
        }
    }

    fn write(&mut self) -> Statement {
        let pick = self.random.below(5);
        let (name, value) = (self.target(), self.value(0));
        let is_script = self.language == SourceLanguage::TypeScript;
        match pick {
            0 => Statement::Add(name, value),
            1 if is_script => Statement::OrWrite(name, value),
            _ => Statement::Write(name, value),
        }
    }

    fn leave(&mut self) -> Statement {
        let pick = self.random.below(8);
        let is_last_label = |own: &mut Self| own.chance(2);
        let loops: Vec<Option<String>> = self
            .around
            .iter()
            .filter(|(_, is_loop)| *is_loop)
            .map(|(label, _)| label.clone())
            .collect();
        match pick {
            0 | 1 if !loops.is_empty() => {
                let named: Vec<String> = self
                    .around
                    .iter()
                    .filter_map(|(label, _)| label.clone())
                    .collect();
                let label = (!named.is_empty() && is_last_label(self)).then(|| self.one_of(&named));
                Statement::Break(label)
            }
            2 | 3 if !loops.is_empty() => {
                let named: Vec<String> = loops.into_iter().flatten().collect();
                let label = (!named.is_empty() && is_last_label(self)).then(|| self.one_of(&named));
                Statement::Continue(label)
            }
            4 => {
                let has_value = self.language == SourceLanguage::Rust || self.chance(2);
                Statement::Return(has_value.then(|| self.value(1)))
            }
            5 if self.has_errors() => Statement::Throw(self.value(1)),
            _ => self.write(),
        }
    }

    fn has_errors(&self) -> bool {
        matches!(
            self.language,
            SourceLanguage::Python | SourceLanguage::TypeScript
        )
    }

    fn branch(&mut self, depth: u32) -> Statement {
        let count = 1 + self.below(3);
        let arms = (0..count)
            .map(|_| (self.value(0), self.block(depth + 1)))
            .collect();
        let other = self.chance(2).then(|| self.block(depth + 1));
        Statement::If(arms, other)
    }

    fn repeat(&mut self, depth: u32) -> Statement {
        let names = self.names.len();
        let python = self.language == SourceLanguage::Python;
        let label = (!python && self.chance(3)).then(|| self.fresh("l"));
        let form = match (self.random.below(6), self.language) {
            (0, SourceLanguage::Rust | SourceLanguage::Go | SourceLanguage::TypeScript) => {
                LoopForm::Endless
            }
            (1 | 2, _) => {
                let value = self.value(1);
                let rust = self.language == SourceLanguage::Rust;
                let name = if rust { self.made() } else { self.target() };
                LoopForm::Each(name, value)
            }
            (3, SourceLanguage::Go | SourceLanguage::TypeScript) => {
                let first = Statement::Write(self.target(), self.value(1));
                let tested = self.value(0);
                let update = Statement::Add(self.target(), Value::Number);
                LoopForm::Count(Box::new(first), tested, Box::new(update))
            }
            (4, SourceLanguage::TypeScript) => LoopForm::Until(self.value(0)),
            _ => LoopForm::While(self.value(0)),
        };
        self.around.push((label.clone(), true));
        let body = self.block(depth + 1);
        self.around.pop();
        self.names.truncate(names);
        let last = (python && self.chance(3)).then(|| self.block(depth + 1));
        Statement::Loop(Loop {
            label,
            form,
            body,
            last,
        })
    }

    fn switch(&mut self, depth: u32) -> Statement {
        use SourceLanguage::{Go, Python, Rust, TypeScript};
        let value = self.value(1);
        let count = 1 + self.below(3);
        let mut arms = Vec::new();
        for _ in 0..count {
            let names = self.names.len();
            let made = (self.language == Rust && self.chance(2)).then(|| self.made());
            let tested = self.value(if self.language == TypeScript { 3 } else { 1 });
            let body = self.block(depth + 1);
            self.names.truncate(names);
            arms.push(Arm {
                tested,
                made,
                body,
                falls: matches!(self.language, Go | TypeScript) && self.chance(3),
            });
        }
        let is_needed = self.language == Rust;
        let default = (is_needed || self.chance(2)).then(|| {
            let is_last = matches!(self.language, Rust | Python);
            let place = if is_last {
                count
            } else {
                self.below(count + 1)
            };
            (place, self.block(depth + 1))
        });
        let has_next = default.as_ref().is_some_and(|&(place, _)| place == count);
        if !has_next && let Some(last) = arms.last_mut() {
            last.falls = false;
        }
        Statement::Switch(value, arms, default)
    }

    /// What only some of the languages have, for the rest something plain.
    fn special(&mut self, depth: u32) -> Statement {
        match self.language {
            SourceLanguage::Go => Statement::Defer(self.value(0)),
            SourceLanguage::Rust => {
                if self.chance(2) {
                    let value = self.value(1);
                    let names = self.names.len();
                    let name = self.made();
                    let guard = self.chance(2).then(|| self.value(1));
                    let body = self.block(depth + 1);
                    self.names.truncate(names);
                    Statement::IfLet(name, value, guard, body)
                } else {
                    let value = self.value(1);
                    let mut body = self.block(depth + 1);
                    body.push(Statement::Return(Some(self.value(2))));
                    Statement::LetElse(self.made(), value, body)
                }
            }
            SourceLanguage::Python
            | SourceLanguage::TypeScript
            | SourceLanguage::Script
            | SourceLanguage::JavaScript => {
                let is_plain = self.chance(4);
                if is_plain {
                    Statement::Yield(self.value(1))
                } else {
                    self.guarded(depth)
                }
            }
        }
    }

    fn guarded(&mut self, depth: u32) -> Statement {
        let python = self.language == SourceLanguage::Python;
        let body = self.block(depth + 1);
        let count = if python { self.below(3) } else { self.below(2) };
        let mut handlers = Vec::new();
        for index in 0..count {
            let takes_all = !python || (index + 1 == count && self.chance(2));
            let names = self.names.len();
            let named = self.chance(2) && (!takes_all || !python);
            let name = named.then(|| if python { self.target() } else { self.made() });
            let own = self.block(depth + 1);
            self.names.truncate(names);
            handlers.push((takes_all, name, own));
        }
        let other = (python && count > 0 && self.chance(2)).then(|| self.block(depth + 1));
        let finally = (count == 0 || self.chance(2)).then(|| self.block(depth + 1));
        Statement::Try(Try {
            body,
            handlers,
            other,
            finally,
        })
    }

    fn own_form(&mut self, depth: u32) -> Statement {
        match self.language {
            SourceLanguage::Python => {
                let (name, value) = (self.target(), self.value(1));
                Statement::With(name, value, self.block(depth + 1))
            }
            SourceLanguage::Go => self.write(),
            SourceLanguage::Rust
            | SourceLanguage::TypeScript
            | SourceLanguage::Script
            | SourceLanguage::JavaScript => {
                let label = self.fresh("l");
                self.around.push((Some(label.clone()), false));
                let body = self.block(depth + 1);
                self.around.pop();
                Statement::Block(label, body)
            }
        }
    }
}

/// Puts `own` into a random block of `list`.
fn put(list: &mut Vec<Statement>, own: Statement, random: &mut Random) {
    let place = random.below(u32::try_from(list.len()).unwrap() + 1) as usize;
    if random.below(2) == 0 {
        for other in list.iter_mut() {
            if let Statement::If(arms, _) = other {
                return put(&mut arms[0].1, own, random);
            }
            if let Statement::Loop(other) = other {
                return put(&mut other.body, own, random);
            }
        }
    }
    list.splice(place..place, [own]);
}

/// Writes a function in its language.
pub(in crate::engine) struct Printer {
    language: SourceLanguage,
    pub(in crate::engine) text: String,
    /// Where each place stands in the text.
    pub(in crate::engine) places: Vec<(Place, usize)>,
    depth: usize,
}

impl Printer {
    pub(in crate::engine) fn print(language: SourceLanguage, body: &[Statement]) -> Self {
        let mut own = Self {
            language,
            text: String::new(),
            places: Vec::new(),
            depth: 0,
        };
        own.text += match language {
            SourceLanguage::Rust => "fn f(mut a: T, mut b: T, mut c: T) -> R {\n",
            SourceLanguage::Python => "def f(a, b, c):\n",
            SourceLanguage::Go => "package x\nfunc f(a, b, c T) R {\n",
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                "function* f(a: T, b: T, c: T) {\n"
            }
        };
        own.block(body);
        if language != SourceLanguage::Python {
            own.text += "}\n";
        }
        own
    }

    fn is(&self, language: SourceLanguage) -> bool {
        self.language == language
    }

    fn name(&mut self, name: &Name) {
        self.places.push((name.1, self.text.len()));
        self.text += &name.0;
    }

    fn value(&mut self, value: &Value) {
        let python = self.is(SourceLanguage::Python);
        match value {
            Value::Number => self.text += "1",
            Value::Name(name) => self.name(name),
            Value::Call(values) => {
                self.text += "g(";
                for own in values {
                    self.value(own);
                    self.text += ", ";
                }
                self.text += "1)";
            }
            Value::Not(value) => {
                self.text += if python { "not (" } else { "!(" };
                self.value(value);
                self.text += ")";
            }
            Value::And(left, right) => {
                let sign = if python { " and " } else { " && " };
                self.pair(left, sign, right, |own| matches!(own, Value::Or(..)));
            }
            Value::Or(left, right) => {
                let sign = if python { " or " } else { " || " };
                self.pair(left, sign, right, |_| false);
            }
            Value::Choice(own) => self.choice(own),
            Value::Reader(name) => self.closure(name, ""),
            Value::Writer(name) => self.closure(name, " = 1"),
            Value::Tried(value) => {
                self.text += "g(";
                self.value(value);
                self.text += ")?";
            }
        }
    }

    fn pair(&mut self, left: &Value, sign: &str, right: &Value, needs: fn(&Value) -> bool) {
        for (index, value) in [left, right].into_iter().enumerate() {
            if index == 1 {
                self.text += sign;
            }
            let is_loose = matches!(
                value,
                Value::Choice(_) | Value::Reader(_) | Value::Writer(_)
            );
            let is_nested = needs(value) || is_loose;
            // Brackets that nobody needs change nothing.
            let has_more = matches!(value, Value::And(..)) && self.text.len().is_multiple_of(3);
            if is_nested || has_more {
                self.text += "(";
                self.value(value);
                self.text += ")";
            } else {
                self.value(value);
            }
        }
    }

    fn choice(&mut self, [tested, yes, no]: &[Value; 3]) {
        let (order, signs) = match self.language {
            SourceLanguage::Python => ([yes, tested, no], ["((", ") if (", ") else (", "))"]),
            SourceLanguage::Rust => ([tested, yes, no], ["(if ", " { ", " } else { ", " })"]),
            SourceLanguage::Go
            | SourceLanguage::TypeScript
            | SourceLanguage::Script
            | SourceLanguage::JavaScript => ([tested, yes, no], ["((", ") ? (", ") : (", "))"]),
        };
        self.text += signs[0];
        for (value, sign) in order.into_iter().zip(&signs[1..]) {
            self.value(value);
            self.text += sign;
        }
    }

    fn closure(&mut self, name: &Name, write: &str) {
        let (start, end) = match self.language {
            SourceLanguage::Rust => ("g(|z| { ", " })"),
            SourceLanguage::Python => ("g(lambda z: ", ")"),
            SourceLanguage::Go => ("g(func(z T) { ", " })"),
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                ("g((z: T) => { ", " })")
            }
        };
        self.text += start;
        self.name(name);
        self.text += write;
        self.text += end;
    }

    fn line(&mut self) {
        for _ in 0..=self.depth {
            self.text += "\t";
        }
    }

    fn block(&mut self, body: &[Statement]) {
        for own in body {
            self.line();
            self.statement(own);
            self.text += "\n";
        }
        if self.is(SourceLanguage::Python) {
            self.line();
            self.text += "pass\n";
        }
    }

    /// With its braces.
    fn inside(&mut self, body: &[Statement]) {
        let python = self.is(SourceLanguage::Python);
        self.text += if python { ":\n" } else { " {\n" };
        self.depth += 1;
        self.block(body);
        self.depth -= 1;
        self.line();
        if !python {
            self.text += "}";
        }
    }

    fn end(&mut self) {
        let has_end = matches!(self.language, SourceLanguage::Rust)
            || (self.is(SourceLanguage::TypeScript) && self.text.len().is_multiple_of(2));
        if has_end {
            self.text += ";";
        }
    }

    /// The condition of an `if`, a `while` or a `switch`.
    fn tested(&mut self, value: &Value) {
        let has_brackets = self.is(SourceLanguage::TypeScript);
        self.text += if has_brackets { " (" } else { " " };
        self.value(value);
        self.text += if has_brackets { ")" } else { "" };
    }

    fn plain(&mut self, own: &Statement) {
        match own {
            Statement::Write(name, value) => self.sign(name, " = ", value),
            Statement::Add(name, value) => self.sign(name, " += ", value),
            Statement::OrWrite(name, value) => self.sign(name, " ||= ", value),
            Statement::Run(value) => self.call("g(", value),
            Statement::Defer(value) => self.call("defer g(", value),
            Statement::Yield(value) => self.call("yield g(", value),
            Statement::Throw(value) => {
                let python = self.is(SourceLanguage::Python);
                self.call(if python { "raise g(" } else { "throw g(" }, value);
            }
            Statement::Return(value) => {
                self.text += "return";
                if let Some(value) = value {
                    self.text += " ";
                    self.value(value);
                }
            }
            Statement::Break(label) => self.jump("break", label.as_deref()),
            Statement::Continue(label) => self.jump("continue", label.as_deref()),
            Statement::Goto(label) => self.jump("goto", Some(label)),
            Statement::If(..)
            | Statement::IfLet(..)
            | Statement::LetElse(..)
            | Statement::Loop(_)
            | Statement::Block(..)
            | Statement::Switch(..)
            | Statement::Try(_)
            | Statement::With(..)
            | Statement::Label(_) => panic!("{own:?} has a block"),
        }
    }

    fn sign(&mut self, name: &Name, sign: &str, value: &Value) {
        self.name(name);
        self.text += sign;
        self.value(value);
    }

    fn call(&mut self, start: &str, value: &Value) {
        self.text += start;
        self.value(value);
        self.text += ")";
    }

    fn jump(&mut self, word: &str, label: Option<&str>) {
        self.text += word;
        if let Some(label) = label {
            let quote = if self.is(SourceLanguage::Rust) {
                "'"
            } else {
                ""
            };
            write!(self.text, " {quote}{label}").unwrap();
        }
    }

    fn label(&mut self, label: Option<&str>) {
        if let Some(label) = label {
            let quote = if self.is(SourceLanguage::Rust) {
                "'"
            } else {
                ""
            };
            write!(self.text, "{quote}{label}: ").unwrap();
        }
    }

    fn statement(&mut self, own: &Statement) {
        match own {
            Statement::If(arms, other) => {
                for (index, (value, body)) in arms.iter().enumerate() {
                    let python = self.is(SourceLanguage::Python);
                    self.text += match index {
                        0 => "if",
                        _ if python => "elif",
                        _ => " else if",
                    };
                    self.tested(value);
                    self.inside(body);
                }
                self.other(other.as_deref());
            }
            Statement::IfLet(name, value, guard, body) => {
                self.text += "if let Some(";
                self.name(name);
                self.text += ") = g(";
                self.value(value);
                self.text += ")";
                if let Some(guard) = guard {
                    self.text += " && g(";
                    self.value(guard);
                    self.text += ")";
                }
                self.inside(body);
            }
            Statement::LetElse(name, value, body) => {
                self.text += "let Some(";
                self.name(name);
                self.text += ") = g(";
                self.value(value);
                self.text += ") else";
                self.inside(body);
                self.text += ";";
            }
            Statement::Loop(own) => self.repeat(own),
            Statement::Block(label, body) => {
                self.label(Some(label));
                self.inside(body);
            }
            Statement::Switch(value, arms, default) => self.switch(value, arms, default.as_ref()),
            Statement::Try(own) => self.guarded(own),
            Statement::With(name, value, body) => {
                self.text += "with g(";
                self.value(value);
                self.text += ") as ";
                self.name(name);
                self.inside(body);
            }
            Statement::Label(label) => {
                self.label(Some(label));
            }
            Statement::Write(..)
            | Statement::Add(..)
            | Statement::OrWrite(..)
            | Statement::Run(_)
            | Statement::Defer(_)
            | Statement::Yield(_)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Throw(_)
            | Statement::Goto(_) => {
                self.plain(own);
                self.end();
            }
        }
    }

    fn other(&mut self, other: Option<&[Statement]>) {
        if let Some(other) = other {
            self.text += if self.is(SourceLanguage::Python) {
                "else"
            } else {
                " else"
            };
            self.inside(other);
        }
    }

    fn repeat(&mut self, own: &Loop) {
        self.label(own.label.as_deref());
        let go = self.is(SourceLanguage::Go);
        match &own.form {
            LoopForm::While(value) => {
                self.text += if go { "for" } else { "while" };
                self.tested(value);
            }
            LoopForm::Until(value) => {
                self.text += "do";
                self.inside(&own.body);
                self.text += " while";
                self.tested(value);
                self.end();
                return;
            }
            LoopForm::Endless => {
                self.text += match self.language {
                    SourceLanguage::Rust => "loop",
                    SourceLanguage::Go => "for",
                    SourceLanguage::Python
                    | SourceLanguage::TypeScript
                    | SourceLanguage::Script
                    | SourceLanguage::JavaScript => "for (;;)",
                };
            }
            LoopForm::Each(name, value) => {
                let signs = match self.language {
                    SourceLanguage::Go => ["for ", " = range g(", ")"],
                    SourceLanguage::TypeScript => ["for (", " of g(", "))"],
                    SourceLanguage::Rust
                    | SourceLanguage::Python
                    | SourceLanguage::Script
                    | SourceLanguage::JavaScript => ["for ", " in g(", ")"],
                };
                self.text += signs[0];
                self.name(name);
                self.text += signs[1];
                self.value(value);
                self.text += signs[2];
            }
            LoopForm::Count(first, value, update) => {
                self.text += if go { "for " } else { "for (" };
                self.plain(first);
                self.text += "; ";
                self.value(value);
                self.text += "; ";
                self.plain(update);
                self.text += if go { "" } else { ")" };
            }
        }
        self.inside(&own.body);
        self.other(own.last.as_deref());
    }

    fn switch(&mut self, value: &Value, arms: &[Arm], default: Option<&(usize, Vec<Statement>)>) {
        let braces = self.has_braces();
        self.text += if braces { "match" } else { "switch" };
        self.tested(value);
        self.text += if self.is(SourceLanguage::Python) {
            ":\n"
        } else {
            " {\n"
        };
        self.depth += 1;
        for index in 0..=arms.len() {
            if let Some((_, body)) = default.filter(|(place, _)| *place == index) {
                self.line();
                self.text += match self.language {
                    SourceLanguage::Rust => "_ =>",
                    SourceLanguage::Python => "case _",
                    SourceLanguage::Go
                    | SourceLanguage::TypeScript
                    | SourceLanguage::Script
                    | SourceLanguage::JavaScript => "default:",
                };
                self.arm_body(body);
                if !braces {
                    self.arm_end(None);
                }
            }
            let Some(arm) = arms.get(index) else {
                break;
            };
            self.line();
            match (self.language, &arm.made) {
                (SourceLanguage::Rust, Some(name)) => {
                    self.text += "Some(";
                    self.name(name);
                    self.text += ") if ";
                }
                (SourceLanguage::Rust, None) => self.text += "None if ",
                (SourceLanguage::Python, _) => self.text += "case 1 if ",
                _ => self.text += "case ",
            }
            self.value(&arm.tested);
            self.text += match self.language {
                SourceLanguage::Rust => " =>",
                SourceLanguage::Python => "",
                SourceLanguage::Go
                | SourceLanguage::TypeScript
                | SourceLanguage::Script
                | SourceLanguage::JavaScript => ":",
            };
            self.arm_body(&arm.body);
            if !braces {
                self.arm_end(Some(arm));
            }
        }
        self.depth -= 1;
        self.line();
        if !self.is(SourceLanguage::Python) {
            self.text += "}";
        }
    }

    /// An arm has a block of its own.
    fn has_braces(&self) -> bool {
        self.is(SourceLanguage::Rust) || self.is(SourceLanguage::Python)
    }

    fn arm_body(&mut self, body: &[Statement]) {
        if self.has_braces() {
            self.inside(body);
        } else {
            self.text += "\n";
            self.depth += 1;
            self.block(body);
            self.depth -= 1;
        }
        self.text += "\n";
    }

    fn arm_end(&mut self, arm: Option<&Arm>) {
        let falls = arm.is_some_and(|arm| arm.falls);
        let go = self.is(SourceLanguage::Go);
        self.line();
        self.text += match (go, falls) {
            (true, true) => "\tfallthrough\n",
            (false, false) => "\tbreak\n",
            _ => "\n",
        };
    }

    fn guarded(&mut self, own: &Try) {
        let python = self.is(SourceLanguage::Python);
        self.text += "try";
        self.inside(&own.body);
        for (takes_all, name, body) in &own.handlers {
            self.text += if python { "except" } else { " catch" };
            match name {
                Some(name) if python => {
                    self.text += " E as ";
                    self.name(name);
                }
                Some(name) => {
                    self.text += " (";
                    self.name(name);
                    self.text += ")";
                }
                None if !takes_all => self.text += " E",
                None => {}
            }
            self.inside(body);
        }
        self.other(own.other.as_deref());
        if let Some(finally) = &own.finally {
            self.text += if python { "finally" } else { " finally" };
            self.inside(finally);
        }
    }
}
