//! Finds the tables and columns of a query.
//!
//! It walks over the tokens once and knows at each one whether a value can start there. A name at
//! such a place is a column, and one behind a value is a word such as `OVER` or a name for the
//! result.

use super::lexer::{Form, Token};
use super::names::{Names, Steps};
use crate::engine::Limits;
use crate::engine::answer::Reason;

/// Words after which a value starts, so that `?` and `%` stand for one.
const BEFORE_VALUE: &[&str] = &[
    "all",
    "and",
    "any",
    "between",
    "by",
    "case",
    "else",
    "ilike",
    "in",
    "is",
    "like",
    "limit",
    "not",
    "offset",
    "on",
    "or",
    "returning",
    "select",
    "set",
    "then",
    "values",
    "when",
    "where",
];

pub(super) fn is_reserved(word: &str) -> bool {
    BEFORE_VALUE
        .iter()
        .any(|known| known.eq_ignore_ascii_case(word))
}

/// What names mean in a part of a query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Clause {
    /// Columns and functions.
    Values,
    /// Tables. Brackets after one hold names for its columns.
    Tables,
    /// The condition of a join. After it more tables can follow.
    On,
    /// A table that is written. Brackets after it hold its columns.
    Into,
}

/// What a name means at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// A value or a table can start here.
    Value,
    /// One ended here, so a name is only a word or a new name for it.
    Word,
}

/// Where a name of `WITH` holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
    /// Behind its query.
    After,
    /// In its query too.
    Inside,
}

/// What stands in the same brackets.
#[derive(Debug)]
struct Frame {
    clause: Clause,
    next: Next,
    /// The brackets of a function, in which `FROM` is only a word.
    is_call: bool,
    /// The names of `WITH` that were known before it.
    known: usize,
    after: After,
}

/// What follows the closing bracket.
#[derive(Debug)]
enum After {
    /// The brackets were a value or a table.
    Value,
    /// They were a condition, and a value follows.
    Start,
    /// They were the query for a name of `WITH`.
    Name(String, Reach),
}

#[derive(Debug)]
struct Walk<'t, 'a, 'n> {
    steps: Steps<'t, 'a>,
    names: &'n mut Names,
    frames: Vec<Frame>,
    /// The names that `WITH` made and that hold here.
    made: Vec<String>,
    /// The next bracket belongs to a function.
    is_call: bool,
}

/// Reads a whole statement that begins with `SELECT`, `WITH`, `INSERT`, `UPDATE` or `DELETE`.
pub(super) fn read(tokens: &[Token<'_>], names: &mut Names) -> Result<(), Reason> {
    expression(tokens, names)
}

/// Reads values, such as the inside of `CHECK (...)`.
pub(super) fn expression(tokens: &[Token<'_>], names: &mut Names) -> Result<(), Reason> {
    let mut walk = Walk {
        steps: Steps::new(tokens),
        names,
        frames: Vec::new(),
        made: Vec::new(),
        is_call: false,
    };
    walk.open(Clause::Values, After::Value);
    while let Some(token) = walk.steps.peek() {
        walk.token(token)?;
    }
    let is_whole = walk.frames.len() == 1;
    is_whole.then_some(()).ok_or(Reason::UnknownForm)
}

impl Walk<'_, '_, '_> {
    fn token(&mut self, token: &Token<'_>) -> Result<(), Reason> {
        match token.form {
            Form::Value => {
                self.steps.bump();
                self.expect(Next::Word)
            }
            Form::Sign | Form::Command => {
                self.steps.bump();
                self.sign(token)
            }
            Form::Quoted => self.name(),
            Form::Word => {
                let word = token.text.to_ascii_lowercase();
                // A name before a dot is never a word of the language.
                if !self.steps.is_sign(1, ".") && self.keyword(&word)? {
                    return Ok(());
                }
                self.name()
            }
        }
    }

    fn frame(&mut self) -> Result<&mut Frame, Reason> {
        self.frames.last_mut().ok_or(Reason::UnknownForm)
    }

    fn expect(&mut self, next: Next) -> Result<(), Reason> {
        self.frame()?.next = next;
        Ok(())
    }

    fn turn(&mut self, clause: Clause) -> Result<(), Reason> {
        let frame = self.frame()?;
        frame.clause = clause;
        frame.next = Next::Value;
        Ok(())
    }

    fn open(&mut self, clause: Clause, after: After) {
        self.frames.push(Frame {
            clause,
            next: Next::Value,
            is_call: std::mem::take(&mut self.is_call),
            known: self.made.len(),
            after,
        });
    }

    fn sign(&mut self, token: &Token<'_>) -> Result<(), Reason> {
        let is_call = self.is_call;
        let frame = self.frame()?;
        let (clause, expects) = (frame.clause, frame.next == Next::Value);
        match token.text {
            "(" if clause == Clause::Tables && !is_call => {
                if expects {
                    self.open(Clause::Tables, After::Value);
                } else {
                    // Names for the columns of a table.
                    self.skip_group()?;
                }
            }
            "(" => self.open(Clause::Values, After::Value),
            ")" => self.close()?,
            "," => {
                let next = if clause == Clause::On {
                    Clause::Tables
                } else {
                    clause
                };
                self.turn(next)?;
            }
            // A part of a value: `(a).b`.
            "." => {
                self.steps.bump();
                self.expect(Next::Word)?;
            }
            "]" => self.expect(Next::Word)?,
            "*" if expects => self.expect(Next::Word)?,
            ":" if self.steps.eat_sign(":") => {
                self.type_name()?;
                self.expect(Next::Word)?;
            }
            // `[t]` is a name in another dialect.
            "[" if clause == Clause::Tables => return Err(Reason::UnknownForm),
            _ if clause == Clause::Tables => {}
            _ => self.expect(Next::Value)?,
        }
        Ok(())
    }

    fn close(&mut self) -> Result<(), Reason> {
        let frame = self.frames.pop().ok_or(Reason::UnknownForm)?;
        self.made.truncate(frame.known);
        self.expect(match frame.after {
            After::Value => Next::Word,
            After::Start | After::Name(..) => Next::Value,
        })?;
        if let After::Name(name, reach) = frame.after {
            self.made.push(name);
            let has_order = self.steps.is_at(0, "search") || self.steps.is_at(0, "cycle");
            let is_more = self.steps.eat_sign(",");
            if has_order || (is_more && !self.definition(reach)?) {
                return Err(Reason::UnknownForm);
            }
        }
        Ok(())
    }

    /// Reads `name (columns) AS (` behind `WITH`. False when something else stands there.
    fn definition(&mut self, reach: Reach) -> Result<bool, Reason> {
        let mut steps = self.steps.clone();
        let Ok(name) = steps.name() else {
            return Ok(false);
        };
        // Only names are passed over, so that nested brackets are not read again and again.
        if steps.eat_sign("(") {
            while steps.name().is_ok() && steps.eat_sign(",") {}
            if !steps.eat_sign(")") {
                return Ok(false);
            }
        }
        if !steps.eat(&["as"]) {
            return Ok(false);
        }
        steps.eat(&["not"]);
        steps.eat(&["materialized"]);
        if !steps.eat_sign("(") {
            return Ok(false);
        }
        // Each table is looked up among them.
        if self.made.len() >= Limits::DEPTH as usize {
            return Err(Reason::TooDeep);
        }
        self.steps = steps;
        self.open(Clause::Values, After::Name(name.clone(), reach));
        if reach == Reach::Inside {
            self.made.push(name);
        }
        Ok(true)
    }

    /// Moves to the end of brackets that are open already.
    fn skip_group(&mut self) -> Result<(), Reason> {
        let mut depth = 1_u32;
        while depth > 0 {
            let token = self.steps.peek().ok_or(Reason::UnknownForm)?;
            self.steps.bump();
            match token.text {
                "(" => depth += 1,
                ")" => depth -= 1,
                _ => {}
            }
        }
        Ok(())
    }

    fn name(&mut self) -> Result<(), Reason> {
        let frame = self.frame()?;
        if frame.next == Next::Word {
            self.steps.bump();
            return Ok(());
        }
        if frame.clause == Clause::Values || frame.clause == Clause::On {
            return self.column();
        }
        let table = self.steps.path()?;
        self.expect(Next::Word)?;
        if self.steps.is_sign(0, "(") && self.frame()?.clause == Clause::Tables {
            self.is_call = true;
        } else if !self.made.contains(&table) {
            self.names.tables.add(table);
        }
        Ok(())
    }

    fn column(&mut self) -> Result<(), Reason> {
        // `date '2026-01-01'`.
        let is_type = self
            .steps
            .peek_at(1)
            .is_some_and(|next| next.form == Form::Value && next.text.starts_with('\''));
        // `name => value`, and `w AS (...)` behind `WINDOW`.
        let is_label = (self.steps.is_sign(1, "=") && self.steps.is_sign(2, ">"))
            || (self.steps.is_sign(1, ":") && self.steps.is_sign(2, "="))
            || (self.steps.is_at(1, "as") && self.steps.is_sign(2, "("));
        if is_type || is_label {
            self.steps.bump();
            return Ok(());
        }
        let is_extract = self.steps.is_at(0, "extract");
        let mut last = self.steps.name()?;
        while self.steps.eat_sign(".") {
            if self.steps.eat_sign("*") {
                return self.expect(Next::Word);
            }
            last = self.steps.name()?;
        }
        self.expect(Next::Word)?;
        if self.steps.is_sign(0, "(") {
            self.is_call = true;
            if is_extract {
                self.steps.bump();
                self.open(Clause::Values, After::Value);
                // The part of the time: `extract(year FROM x)`.
                self.steps.bump();
            }
        } else {
            self.names.columns.add(last);
        }
        Ok(())
    }

    /// Moves over a type, or a name behind `AS`.
    fn type_name(&mut self) -> Result<(), Reason> {
        let is_time = self.steps.is_at(0, "time") || self.steps.is_at(0, "timestamp");
        self.steps.path()?;
        if is_time {
            let mut steps = self.steps.clone();
            if steps.is_sign(0, "(") && steps.is_sign(2, ")") {
                (0..3).for_each(|_| steps.bump());
            }
            if steps.eat(&["with", "time", "zone"]) || steps.eat(&["without", "time", "zone"]) {
                self.steps = steps;
            }
        }
        Ok(())
    }

    /// Reads a word of the language. False when it is a name here.
    fn keyword(&mut self, word: &str) -> Result<bool, Reason> {
        let frame = self.frame()?;
        let (expects, is_call) = (frame.next == Next::Value, frame.is_call);
        match word {
            "select" | "where" | "having" | "returning" | "set" | "values" | "limit" | "offset"
            | "union" | "intersect" | "except" | "group" | "order" | "window" => {
                self.steps.bump();
                self.turn(Clause::Values)?;
                self.frame()?.is_call = false;
            }
            "all" | "and" | "any" | "array" | "between" | "both" | "by" | "case" | "else"
            | "exists" | "ilike" | "in" | "leading" | "like" | "not" | "or" | "some" | "then"
            | "trailing" | "variadic" | "when" => {
                self.steps.bump();
                self.expect(Next::Value)?;
            }
            "current_catalog" | "current_date" | "current_role" | "current_time"
            | "current_timestamp" | "current_user" | "default" | "end" | "false" | "localtime"
            | "localtimestamp" | "null" | "session_user" | "true" | "user" | "fetch" => {
                self.steps.bump();
                self.expect(Next::Word)?;
            }
            // INSERT takes a target directly. Only SELECT INTO has modifiers.
            "insert" if self.steps.eat(&["insert", "into"]) => {
                self.turn(Clause::Into)?;
            }
            "asc" | "desc" | "delete" | "insert" | "lateral" | "only" | "without" => {
                self.steps.bump();
            }
            "from" | "for" | "placing" if is_call => {
                self.steps.bump();
                self.expect(Next::Value)?;
            }
            "from" | "table" => {
                self.steps.bump();
                self.turn(Clause::Tables)?;
            }
            "into" => {
                self.steps.bump();
                // A qualifier such as temp.items starts with a name.
                if !self.steps.is_sign(1, ".") {
                    self.steps
                        .eat_any(&["temp", "temporary", "unlogged", "table"]);
                }
                self.turn(Clause::Into)?;
            }
            "update" if expects => {
                self.steps.bump();
                self.turn(Clause::Into)?;
            }
            "for" => {
                // `FOR UPDATE OF t`: a table that is named already.
                while !self.steps.is_sign(0, ")") && self.steps.peek().is_some() {
                    self.steps.bump();
                }
            }
            "merge" if self.steps.is_at(1, "into") => return Err(Reason::UnknownForm),
            "operator" if self.steps.is_sign(1, "(") => return Err(Reason::UnknownForm),
            "cross" | "full" | "inner" | "join" | "left" | "natural" | "right" => {
                // `left('text', 2)`.
                if self.steps.is_sign(1, "(") && word != "join" {
                    return Ok(false);
                }
                self.steps.bump();
                self.turn(Clause::Tables)?;
                if word != "join" {
                    self.expect(Next::Word)?;
                }
            }
            _ => return self.phrase(word),
        }
        Ok(true)
    }

    /// Reads a word that means something only together with the next ones.
    fn phrase(&mut self, word: &str) -> Result<bool, Reason> {
        let clause = self.frame()?.clause;
        match word {
            "with" => {
                self.steps.bump();
                let reach = if self.steps.eat(&["recursive"]) {
                    Reach::Inside
                } else {
                    Reach::After
                };
                self.definition(reach)?;
            }
            "as" => {
                self.steps.bump();
                if !self.steps.is_sign(0, "(") {
                    self.type_name()?;
                    self.expect(Next::Word)?;
                }
            }
            "on" => {
                self.steps.bump();
                self.on(clause)?;
            }
            "do" => {
                self.steps.bump();
                self.steps.eat_any(&["nothing", "update"]);
                self.expect(Next::Word)?;
            }
            "using" => {
                self.steps.bump();
                if self.steps.is_sign(0, "(") && clause != Clause::Values {
                    self.steps.bump();
                    self.frame()?.clause = Clause::Tables;
                    self.open(Clause::Values, After::Value);
                } else if clause == Clause::Values {
                    self.expect(Next::Value)?;
                } else {
                    self.turn(Clause::Tables)?;
                }
            }
            "is" => {
                self.steps.bump();
                self.steps.eat(&["not"]);
                let has_other = self.steps.eat(&["distinct", "from"]);
                if has_other {
                    self.expect(Next::Value)?;
                } else {
                    self.steps.bump();
                    self.expect(Next::Word)?;
                }
            }
            "collate" => {
                self.steps.bump();
                self.steps.path()?;
                self.expect(Next::Word)?;
            }
            _ => return self.window(word),
        }
        Ok(true)
    }

    /// Reads other groups of words, most of them for groups and windows of rows.
    fn window(&mut self, word: &str) -> Result<bool, Reason> {
        let expects = self.frame()?.next == Next::Value;
        match word {
            "similar" if self.steps.eat(&["similar", "to"]) => self.expect(Next::Value)?,
            "at" if self.steps.eat(&["at", "time", "zone"]) => self.expect(Next::Value)?,
            "distinct" if self.steps.eat(&["distinct", "on"]) => {
                if !self.steps.eat_sign("(") {
                    return Err(Reason::UnknownForm);
                }
                self.open(Clause::Values, After::Start);
            }
            "distinct" => {
                self.steps.bump();
                self.expect(Next::Value)?;
            }
            "tablesample" if self.steps.eat(&["tablesample"]) => {
                self.steps.path()?;
                self.is_call = true;
            }
            "grouping" if self.steps.eat(&["grouping", "sets"]) => self.expect(Next::Value)?,
            "partition" if self.steps.eat(&["partition", "by"]) => self.expect(Next::Value)?,
            "current" if self.steps.eat(&["current", "of"]) => {
                self.steps.name()?;
                self.expect(Next::Word)?;
            }
            "current" if self.steps.eat(&["current", "row"]) => self.expect(Next::Word)?,
            "unbounded" if expects => {
                let is_bound = self.steps.eat(&["unbounded", "preceding"])
                    || self.steps.eat(&["unbounded", "following"]);
                if !is_bound {
                    return Ok(false);
                }
                self.expect(Next::Word)?;
            }
            "rows" | "range" | "groups" if expects => {
                let is_bound = ["between", "current", "unbounded"]
                    .iter()
                    .any(|next| self.steps.is_at(1, next));
                if !is_bound {
                    return Ok(false);
                }
                self.steps.bump();
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Reads what stands behind `ON`.
    fn on(&mut self, clause: Clause) -> Result<(), Reason> {
        if self.steps.eat(&["conflict"]) {
            if self.steps.eat(&["on", "constraint"]) {
                self.steps.name()?;
            }
            return self.turn(Clause::Values);
        }
        if self.steps.eat(&["duplicate", "key", "update"]) {
            return self.turn(Clause::Values);
        }
        match clause {
            Clause::Values => self.expect(Next::Value),
            Clause::Tables | Clause::On | Clause::Into => self.turn(Clause::On),
        }
    }
}
