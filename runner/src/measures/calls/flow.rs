//! Information sent through calls, returned results and shared variables.
use super::complexity::{Index, Score};
use super::{
    FileText, FunctionFlags, HashMap, HashSet, Link, MeasureId, NAME, NameId, Notes, Project,
    Reason, RowRef, Work,
};
use crate::engine::facts::{
    Argument, Item, ItemKind, KeptFunction, NameFlags, ParameterKind, SourceLanguage, TokenKind,
};
use crate::measures::marks::code::Code;

pub(super) const ROW: MeasureId = MeasureId("henry-kafura");
// A Rust static denotes a single storage location even when it is immutable.
fn shared(project: &Project, language: SourceLanguage, item: &Item) -> bool {
    !item.is_local
        && (item.kind == ItemKind::Variable
            || (language == SourceLanguage::Rust
                && item.kind == ItemKind::Constant
                && project
                    .name(item.signature)
                    .split_whitespace()
                    .any(|word| word == "static")))
}

const RESULT: u16 = 54;
const WRITE: u16 = 55;
const GLOBAL: u16 = 56;

fn consumed(code: &Code<'_>, first: u32, last: u32) -> bool {
    let before = code.text(first.wrapping_sub(1));
    let after = code.close(last + 1) + 1;
    if matches!(
        before,
        "=" | ":="
            | "return"
            | "yield"
            | "("
            | "["
            | ","
            | "+"
            | "-"
            | "*"
            | "/"
            | "if"
            | "while"
            | "=>"
            | "match"
            | ":"
    ) {
        return before != ":" || code.file.language != SourceLanguage::Python;
    }
    if code.text(after) == "}" {
        return code.file.language == SourceLanguage::Rust;
    }
    !matches!(
        code.kind(after),
        TokenKind::LineEnd | TokenKind::End | TokenKind::Dedent
    ) && !matches!(code.text(after), ";" | "{" | ":")
}

pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let code = Code::new(file);
    for (row, call) in (0..).zip(&file.tree.calls) {
        let names = call.callee.of(&file.tree.segments);
        if let (Some(&first), Some(&last)) = (names.first(), names.last())
            && consumed(&code, first, last)
        {
            notes.add(RESULT, row, None, 1)?;
        }
    }
    // Record assignments separately. A use of a shared item is a read unless
    // all occurrences just set it. Inner functions own their own assignments.
    let mut functions = file.tree.functions.iter().enumerate().peekable();
    let mut owners = Vec::<(u32, u32)>::new();
    let mut global_list = false;
    let mut reads = HashSet::new();
    let mut writes = Vec::new();
    for token in 0..code.len() {
        while owners.last().is_some_and(|o| o.0 < token) {
            owners.pop();
        }
        while let Some((i, f)) = functions.next_if(|(_, f)| f.span.first <= token) {
            owners.push((
                f.span.last,
                u32::try_from(i).map_err(|_size| Reason::TooLarge)?,
            ));
        }
        let Some(&(_, row)) = owners.last() else {
            continue;
        };
        if file.language == SourceLanguage::Python {
            if code.text(token) == "global" {
                global_list = true;
                continue;
            }
            if matches!(code.kind(token), TokenKind::LineEnd | TokenKind::End)
                || code.text(token) == ";"
            {
                global_list = false;
            }
        }
        if !code.is_name(token) || code.text(token.wrapping_sub(1)) == "." {
            continue;
        }
        let name = code.text(token);
        if global_list {
            notes.add(GLOBAL, row, Some(name), 1)?;
            continue;
        }
        let next = code.text(token + 1);
        if matches!(
            next,
            "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "|=" | "&=" | "^=" | "++" | "--"
        ) {
            writes.push((row, name));
            if next == "=" {
                continue;
            }
        }
        reads.insert((row, name));
    }
    for (row, name) in writes {
        notes.add(
            WRITE,
            row,
            Some(name),
            i64::from(reads.contains(&(row, name))),
        )?;
    }
    Ok(())
}

#[derive(Default)]
struct Fans {
    incoming: u32,
    outgoing: u32,
    unknown: bool,
}

#[derive(Default)]
pub(super) struct Flows {
    fans: HashMap<RowRef, Fans>,
}

#[derive(Default)]
struct Channels {
    functions: HashMap<RowRef, (RowRef, bool)>,
    slots: HashMap<(RowRef, NameId), u32>,
    sent: HashSet<(RowRef, RowRef, u32)>,
    returned: HashSet<(RowRef, RowRef)>,
}

impl Channels {
    fn new(project: &Project, work: &Work) -> Result<Self, Reason> {
        let mut channels = Self::default();
        let results = super::glass::Glass::new(project, work)?;
        for record in project.records() {
            let file = record.file;
            work.draw(1 + (record.functions.len() + record.parameters.len()) as u64)?;
            for (row, f) in (0..).zip(&record.functions) {
                let at = RowRef { file, row };
                channels.functions.insert(
                    RowRef { file, row: f.item },
                    (at, results.returns(project, at, f)),
                );
                let params = f
                    .parameters
                    .of(&record.parameters)
                    .iter()
                    .filter(|p| p.kind != ParameterKind::Receiver);
                for (i, name) in (0_u32..)
                    .zip(params)
                    .filter_map(|(i, p)| Some((i, p.name?)))
                {
                    channels.slots.insert((at, name), i);
                }
            }
        }

        Ok(channels)
    }

    fn forward(&mut self, flows: &mut Flows, caller: RowRef, callee: RowRef, args: &[Argument]) {
        for (i, arg) in (0_u32..).zip(args) {
            let position = arg
                .name
                .map_or(Some(i), |name| self.slots.get(&(callee, name)).copied());
            if let Some(position) = position {
                if self.sent.insert((caller, callee, position)) {
                    flows.send(caller, callee);
                }
            } else {
                flows.fans.entry(callee).or_default().unknown = true;
                flows.fans.entry(caller).or_default().unknown = true;
            }
        }
    }
}

#[derive(Default)]
struct Writes {
    written: HashMap<(RowRef, NameId), bool>,
    explicit: HashSet<(RowRef, NameId)>,
}

impl Writes {
    fn new(project: &Project, work: &Work) -> Result<Self, Reason> {
        let mut kept = Self::default();
        for record in project.records() {
            work.draw(record.notes.len() as u64)?;
            for note in record.notes_of(NAME) {
                let Some(name) = note.name else { continue };
                let key = (
                    RowRef {
                        file: record.file,
                        row: note.line,
                    },
                    name,
                );
                match note.kind {
                    WRITE => {
                        kept.written.insert(key, note.value != 0);
                    }
                    GLOBAL => {
                        kept.explicit.insert(key);
                    }
                    _ => {}
                }
            }
        }
        Ok(kept)
    }

    fn count(&self, flows: &mut Flows, name: NameId, readers: &[RowRef], possible: &[RowRef]) {
        let mut seen = HashSet::new();
        let extra = possible
            .iter()
            .filter(|&&at| self.explicit.contains(&(at, name)));
        for &at in readers.iter().chain(extra) {
            if at.is_top() || !seen.insert(at) {
                continue;
            }
            let write = self.written.get(&(at, name));
            let fans = flows.fans.entry(at).or_default();
            fans.incoming += u32::from(write.is_none_or(|v| *v));
            fans.outgoing += u32::from(write.is_some());
        }
    }

    /// A declaration in a nested scope can shadow the global for part of the body.
    /// Only tokens not bound to a local variable can then be uses of the global.
    fn disambiguate(&mut self, project: &Project, work: &Work) -> Result<(), Reason> {
        let mut candidates = HashSet::new();
        for record in project.records() {
            let globals = record
                .items
                .iter()
                .filter(|i| shared(project, record.language, i))
                .map(|i| i.name)
                .collect::<HashSet<_>>();
            work.draw((record.items.len() + record.name_uses.len()) as u64)?;
            for usage in &record.name_uses {
                let Some(id) = usage.function() else { continue };
                let key = (
                    RowRef {
                        file: record.file,
                        row: id.row(),
                    },
                    usage.name(),
                );
                if globals.contains(&usage.name())
                    && usage
                        .flags()
                        .has(NameFlags::MADE_HERE.with(NameFlags::PLAIN))
                    && !self.explicit.contains(&key)
                {
                    candidates.insert(key);
                }
            }
        }
        if candidates.is_empty() {
            return Ok(());
        }
        let functions = candidates.iter().map(|k| k.0).collect::<HashSet<_>>();
        for own in project.kept(work)? {
            if !functions.contains(&own.row) {
                continue;
            }
            let uses = project.def_use(own.row, work)?;
            self.local(own, uses, &candidates, work)?;
        }
        Ok(())
    }

    fn local(
        &mut self,
        own: &KeptFunction,
        uses: &crate::engine::DefUse,
        candidates: &HashSet<(RowRef, NameId)>,
        work: &Work,
    ) -> Result<(), Reason> {
        let tokens = &own.tokens;
        work.draw((tokens.len() + uses.definitions.len() + uses.reads.len()) as u64)?;
        let local = uses
            .definitions
            .iter()
            .map(|d| d.token)
            .chain(uses.reads.iter().map(|r| r.token))
            .collect::<HashSet<_>>();
        let mut reads = HashSet::new();
        let mut writes = HashSet::new();
        for (i, &kind) in (0u32..).zip(&tokens.kind) {
            if kind != TokenKind::Name
                || local.contains(&i)
                || tokens.text(i.wrapping_sub(1), &own.text) == b"."
            {
                continue;
            }
            let key = (own.row, NameId::new(tokens.value[i as usize]));
            if !candidates.contains(&key) {
                continue;
            }
            let next = tokens.text(i + 1, &own.text);
            if matches!(
                next,
                b"=" | b"+="
                    | b"-="
                    | b"*="
                    | b"/="
                    | b"%="
                    | b"|="
                    | b"&="
                    | b"^="
                    | b"++"
                    | b"--"
            ) {
                writes.insert(key);
                if next == b"=" {
                    continue;
                }
            }
            reads.insert(key);
        }
        self.explicit.extend(reads.iter().copied());
        for key in reads.difference(&writes) {
            self.written.remove(key);
        }
        self.explicit.extend(writes.iter().copied());
        self.written
            .extend(writes.iter().map(|key| (*key, reads.contains(key))));
        Ok(())
    }
}

impl Flows {
    fn send(&mut self, from: RowRef, to: RowRef) {
        self.fans.entry(from).or_default().outgoing += 1;
        self.fans.entry(to).or_default().incoming += 1;
    }

    fn calls(&mut self, project: &Project, work: &Work) -> Result<(), Reason> {
        let links = project.links(work)?;
        let mut channels = Channels::new(project, work)?;
        let mut possible = HashSet::new();
        for record in project.records() {
            let file = record.file;
            work.draw((record.calls.len() + record.arguments.len() + record.notes.len()) as u64)?;
            let results = record
                .notes_of(NAME)
                .iter()
                .filter(|n| n.kind == RESULT)
                .map(|n| n.line)
                .collect::<HashSet<_>>();
            for (row, call) in (0..).zip(&record.calls) {
                let caller = call.function.map_or_else(
                    || RowRef::top(file),
                    |id| RowRef {
                        file,
                        row: id.row(),
                    },
                );
                let target = match links.target(RowRef { file, row }) {
                    Link::Certain(t) => t,
                    Link::Outside(_) => continue,
                    Link::Local | Link::Missing | Link::Doubtful { .. } => {
                        self.fans.entry(caller).or_default().unknown = true;
                        possible.extend(call.callee.of(&record.callee_names).last().copied());
                        continue;
                    }
                };
                let Some(&(callee, returns)) = channels.functions.get(&target) else {
                    continue;
                };
                if caller == callee {
                    continue;
                }
                channels.forward(self, caller, callee, call.arguments.of(&record.arguments));
                if returns && results.contains(&row) && channels.returned.insert((caller, callee)) {
                    self.send(callee, caller);
                }
            }
        }
        for record in project.records() {
            for (row, f) in (0..).zip(&record.functions) {
                if possible.contains(&f.name) || f.flags.has(FunctionFlags::UNREAD_PART) {
                    self.fans
                        .entry(RowRef {
                            file: record.file,
                            row,
                        })
                        .or_default()
                        .unknown = true;
                }
            }
        }
        Ok(())
    }

    fn globals(&mut self, project: &Project, work: &Work) -> Result<(), Reason> {
        let uses = project.uses(work)?;
        let mut writes = Writes::new(project, work)?;
        writes.disambiguate(project, work)?;
        for record in project.records() {
            work.draw((record.items.len() + record.name_uses.len()) as u64)?;
            for (row, item) in (0..).zip(&record.items) {
                if !shared(project, record.language, item) {
                    continue;
                }
                let target = RowRef {
                    file: record.file,
                    row,
                };
                let Some((readers, doubtful)) = uses.direct_users(target) else {
                    continue;
                };
                work.draw((readers.len() + doubtful.len()) as u64)?;
                writes.count(self, item.name, readers, doubtful);
            }
        }
        Ok(())
    }
}

impl Index for Flows {
    const ROW: MeasureId = ROW;
    fn new(project: &Project, work: &Work) -> Result<Self, Reason> {
        let mut index = Self::default();
        index.calls(project, work)?;
        index.globals(project, work)?;
        Ok(index)
    }
    fn score(&self, project: &Project, at: RowRef, _work: &Work) -> Result<Option<Score>, Reason> {
        let record = project.record(at.file).ok_or(Reason::PartUnread)?;
        let own = record
            .functions
            .get(at.row as usize)
            .ok_or(Reason::PartUnread)?;
        let empty = Fans::default();
        let fans = self.fans.get(&at).unwrap_or(&empty);
        Ok((!fans.unknown).then_some(Score::Flow {
            lines: own.counts.code_lines,
            incoming: fans.incoming,
            outgoing: fans.outgoing,
        }))
    }
}
