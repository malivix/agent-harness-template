//! Track each name's current value within its own Python scope.
use super::{FileText, Key, Project, Reason, Scan, Script};
use crate::engine::Work;
use crate::engine::answer::Gap;
use crate::engine::facts::{CallMark, FunctionFlags, Link, RowRef, TokenKind};
use crate::measures::marks::code::Code;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

type Owner = Option<u32>;
type Variable<'a> = (Owner, &'a str);
type Event<'a> = (u32, &'a CallMark);
const SPLIT: &str = "train_test_split";

// A derived dataset remembers just the fits that existed at derivation.
// Reading a shared prefix a second time stops at its first reported fit.
struct Fit {
    reported: bool,
    earlier: Option<usize>,
    key: Key,
    line: u32,
}

// Skip keyword arguments and calls when looking for a statement assignment.
fn assignment(code: &Code<'_>, span: std::ops::Range<u32>) -> Option<u32> {
    let mut i = span.start;
    let mut last = None;
    while i < span.end {
        if code.text(i) == "=" {
            last = Some(i);
        }
        i = code.close(i) + 1;
    }
    last
}

// Only a call that produces the entire assigned result can carry its input
// forward. A call somewhere inside a tuple is not enough.
fn direct(code: &Code<'_>, mut start: u32, method: u32, end: u32) -> bool {
    while start < method && code.is_name(start) {
        start += 1;
        if code.text(start) == "(" {
            start = code.close(start) + 1;
        }
        if code.text(start) != "." {
            return false;
        }
        start += 1;
    }
    start == method && code.text(method + 1) == "(" && code.close(method + 1) + 1 == end
}

#[derive(Default)]
struct Values<'a> {
    current: HashMap<Variable<'a>, usize>,
    owners: HashMap<Owner, Arc<str>>,
    heads: Vec<Option<usize>>,
    fits: Vec<Fit>,
    shadowed: HashSet<Owner>,
    writes: HashSet<u32>,
    uncertain: HashSet<Owner>,
    doubtful: HashSet<u32>,
}
impl<'a> Values<'a> {
    fn fresh(&mut self) -> usize {
        self.heads.push(None);
        self.heads.len() - 1
    }
    fn value(&mut self, key: Variable<'a>) -> usize {
        if let Some(&v) = self.current.get(&key) {
            return v;
        }
        let v = self.fresh();
        self.current.insert(key, v);
        v
    }

    fn definitions(
        &mut self,
        code: &Code<'a>,
        owners: &HashSet<Owner>,
        project: &Project,
        work: &Work,
    ) -> Result<(), Reason> {
        let file = code.file;
        // The parser marks actual write targets, including every name in a chain.
        for node in &file.tree.nodes {
            use crate::engine::facts::NodeKind;
            if matches!(node.kind, NodeKind::Define | NodeKind::Assign) {
                self.writes.insert(node.token);
            }
        }
        for (row, function) in (0u32..).zip(&file.tree.functions) {
            let owner = Some(row);
            if !owners.contains(&owner) {
                continue;
            }
            let name = code.text(function.name);
            if let Some(parent) = function.owner {
                work.draw(code.text(file.tree.items[parent as usize].name).len() as u64)?;
            }
            let label = function.owner.map_or_else(
                || Arc::from(name),
                |parent| {
                    let outer = code.text(file.tree.items[parent as usize].name);
                    Arc::from(format!("{outer}.{name}"))
                },
            );
            self.owners.insert(owner, label);
            if function.flags.has(FunctionFlags::UNREAD_PART) {
                return Err(Reason::PartUnread);
            }
            if function
                .parameters
                .of(&file.tree.parameters)
                .iter()
                .any(|p| p.name.is_some_and(|t| code.text(t) == SPLIT))
            {
                self.shadowed.insert(owner);
            }
            if file.file.language.is_none() {
                continue;
            }
            let used = project.def_use(RowRef { file: file.id, row }, work)?;
            work.draw((used.definitions.len() + used.reads.len()) as u64)?;
            for d in &used.definitions {
                let t = function.span.first + d.token;
                self.writes.insert(t);
                if code.text(t) == SPLIT {
                    self.shadowed.insert(owner);
                }
            }
        }
        Ok(())
    }

    fn bind(
        &mut self,
        code: &Code<'a>,
        scope: Owner,
        span: std::ops::Range<u32>,
        derived: Option<(u32, usize)>,
    ) {
        let Some(eq) = assignment(code, span.clone()) else {
            return;
        };
        let lhs = span.start..eq;
        let single = lhs.clone().all(|i| code.is_name(i) || code.text(i) == "=")
            || code.text(span.start + 1) == ":";
        let alias = if single && eq + 2 == span.end && code.is_name(eq + 1) {
            Some(self.value((scope, code.text(eq + 1))))
        } else {
            None
        };
        let result = derived
            .filter(|&(at, _)| single && direct(code, eq + 1, at, span.end))
            .map(|(_, sample)| sample);
        for token in lhs {
            if !self.writes.contains(&token) {
                continue;
            }
            let name = code.text(token);
            if name == SPLIT {
                self.shadowed.insert(scope);
            }
            let index = alias.or(result).unwrap_or_else(|| self.fresh());
            self.current.insert((scope, name), index);
        }
    }

    fn split(&mut self, code: &Code<'a>, call: &CallMark, output: &mut Output<'_>) {
        let args = call.arguments.of(&code.file.tree.arguments);
        for arg in args.iter().filter(|arg| arg.name.is_none()) {
            let arg = arg.value;
            if arg.first != arg.last || !code.is_name(arg.first) {
                output.doubt(code);
                continue;
            }
            let sample = self.value((call.function, code.text(arg.first)));
            let mut cursor = self.heads[sample];
            while let Some(id) = cursor {
                let hit = &mut self.fits[id];
                if std::mem::replace(&mut hit.reported, true) {
                    break;
                }
                cursor = hit.earlier;
            }
        }
    }

    fn apply(
        &mut self,
        code: &Code<'a>,
        event: Event<'a>,
        output: &mut Output<'_>,
    ) -> Option<usize> {
        let (last, call) = event;
        let method = code.text(last);
        let scope = call.function;
        let names = call.callee.of(&code.file.tree.segments);
        let args = call.arguments.of(&code.file.tree.arguments);
        if self.doubtful.contains(&last)
            || self.uncertain.contains(&scope)
            || (method == SPLIT && self.shadowed.contains(&scope))
        {
            output.doubt(code);
            return None;
        }
        if method == SPLIT {
            self.split(code, call, output);
            return None;
        }
        let arg = args
            .iter()
            .find(|arg| {
                arg.name
                    .is_none_or(|t| matches!(code.text(t), "X" | "x" | "data" | "features"))
            })?
            .value;
        if arg.first != arg.last || !code.is_name(arg.first) {
            output.doubt(code);
            return None;
        }
        let name = code.text(arg.first);
        let sample = self.value((scope, name));
        if method != "transform" {
            let receiver = names.iter().rev().nth(1).map_or("", |&n| code.text(n));
            let key = Key {
                path: Arc::clone(&code.file.file.path),
                owner: self.owners.get(&scope).cloned().unwrap_or_default(),
                method: method.to_owned(),
                receiver: receiver.to_owned(),
                sample: name.to_owned(),
            };
            let earlier = self.heads[sample].replace(self.fits.len());
            self.fits.push(Fit {
                reported: false,
                earlier,
                key,
                line: code.line(last),
            });
        }
        if method == "fit" {
            return None;
        }
        let derived = self.fresh();
        self.heads[derived] = self.heads[sample];
        Some(derived)
    }
}

struct Output<'a> {
    result: &'a mut Scan,
}
impl Output<'_> {
    fn doubt(&mut self, code: &Code<'_>) {
        self.result
            .gaps
            .push(Gap::file(&code.file.file.path, Reason::UnclearLink));
    }
}

fn events<'a>(
    code: &Code<'a>,
    project: &Project,
    work: &Work,
    values: &mut Values<'a>,
) -> Result<HashMap<u32, &'a CallMark>, Reason> {
    let file = code.file;
    let mut calls = HashMap::new();
    let local = file
        .tree
        .functions
        .iter()
        .map(|f| code.text(f.name))
        .collect::<HashSet<_>>();
    for (row, call) in (0u32..).zip(&file.tree.calls) {
        let Some(&last) = call.callee.of(&file.tree.segments).last() else {
            continue;
        };
        let method = code.text(last);
        if !matches!(
            method,
            SPLIT | "fit" | "fit_transform" | "transform" | "select" | "cross_val_score"
        ) {
            continue;
        }
        let known_local = if file.file.language.is_some() {
            let link = project.links(work)?.target(RowRef { file: file.id, row });
            matches!(link, Link::Certain(_) | Link::Local | Link::Doubtful { .. })
        } else {
            local.contains(method)
        };
        if known_local {
            values.doubtful.insert(last);
        }
        calls.insert(last, call);
    }
    Ok(calls)
}

pub(super) fn inspect(
    scan: &mut Scan,
    file: &FileText<'_>,
    script: &Script,
    project: &Project,
    work: &Work,
) -> Result<(), Reason> {
    let code = Code::new(file);
    let mut values = Values::default();
    let calls = events(&code, project, work, &mut values)?;
    if calls.is_empty() {
        return Ok(());
    }
    let owners = calls
        .values()
        .map(|call| call.function)
        .collect::<HashSet<_>>();
    values.definitions(&code, &owners, project, work)?;
    scan.examined += calls.len() as u64;
    let mut output = Output { result: scan };
    let mut start = 0;
    let mut derived = None;
    let mut scope = None;
    for (token, owner) in code.tokens_with_owner() {
        if matches!(code.kind(token), TokenKind::Indent | TokenKind::Dedent) {
            start = token + 1;
            continue;
        }
        if code.kind(token) == TokenKind::LineEnd || code.text(token) == ";" {
            values.bind(&code, scope, start..token, derived.take());
            start = token + 1;
            continue;
        }
        scope = owner;
        if matches!(
            code.text(token),
            "if" | "for" | "while" | "try" | "match" | "with" | "lambda"
        ) {
            values.uncertain.insert(owner);
        }
        if let Some(&call) = calls.get(&token)
            && code.text(token) != "cross_val_score"
        {
            derived = values
                .apply(&code, (token, call), &mut output)
                .map(|id| (token, id));
        }
    }
    for fit in values.fits.into_iter().filter(|hit| hit.reported) {
        work.draw(fit.key.owner.len() as u64 + 1)?;
        scan.add(fit.key, script, fit.line);
    }
    Ok(())
}
