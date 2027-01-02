//! Module data with a visible write in a function in the same file.
use super::{Answers, STATE, View};
use crate::engine::answer::{BaseMatch, Finding, Place, Reason};
use crate::engine::facts::{
    FileId, FileRecord, Item, ItemKind, KeptFunction, NameId, SourceLanguage, Tokens,
};
use crate::engine::{Project, Work};
use crate::measures::changed::{Pool, changed, moves};
use crate::measures::shape::functions::bases;
use std::collections::{HashMap, HashSet};
use std::path::Path;

fn mutator(language: SourceLanguage, method: &[u8]) -> bool {
    match language {
        SourceLanguage::Python => matches!(
            method,
            b"append"
                | b"extend"
                | b"insert"
                | b"pop"
                | b"popitem"
                | b"remove"
                | b"clear"
                | b"sort"
                | b"reverse"
                | b"update"
                | b"setdefault"
                | b"add"
                | b"discard"
                | b"difference_update"
                | b"intersection_update"
                | b"symmetric_difference_update"
        ),
        SourceLanguage::Rust => matches!(
            method,
            b"store"
                | b"swap"
                | b"fetch_add"
                | b"fetch_sub"
                | b"fetch_and"
                | b"fetch_or"
                | b"fetch_xor"
                | b"fetch_nand"
                | b"fetch_max"
                | b"fetch_min"
                | b"fetch_update"
                | b"compare_exchange"
                | b"compare_exchange_weak"
                | b"set"
                | b"replace"
                | b"take"
                | b"insert"
                | b"push"
                | b"clear"
        ),
        SourceLanguage::Go => matches!(
            method,
            b"Add"
                | b"Store"
                | b"Swap"
                | b"CompareAndSwap"
                | b"Delete"
                | b"PushBack"
                | b"PushFront"
                | b"Reset"
        ),
        SourceLanguage::Script | SourceLanguage::JavaScript | SourceLanguage::TypeScript => {
            matches!(
                method,
                b"add"
                    | b"set"
                    | b"delete"
                    | b"clear"
                    | b"push"
                    | b"pop"
                    | b"shift"
                    | b"unshift"
                    | b"splice"
                    | b"sort"
                    | b"reverse"
                    | b"fill"
                    | b"copyWithin"
            )
        }
    }
}

fn changes(f: &KeptFunction, at: u32, builtins: &HashSet<u32>) -> bool {
    let word = |i| f.tokens.text(i, &f.text);
    if at > 0 && matches!(word(at - 1), b"." | b"?." | b"::") {
        return false;
    }
    if f.language == SourceLanguage::Go
        && at >= 2
        && word(at - 1) == b"("
        && builtins.contains(&(at - 2))
        && (at == 2 || word(at - 3) != b".")
    {
        return matches!(
            (word(at - 2), word(at + 1)),
            (b"delete", b",") | (b"clear", b")")
        );
    }
    let next = match word(at + 1) {
        b"." | b"?." if word(at + 3) == b"(" => return mutator(f.language, word(at + 2)),
        b"." => at + 3,
        b"[" => {
            let close = f.tokens.mate[at as usize + 1];
            if close == Tokens::NONE {
                return false;
            }
            close + 1
        }
        _ => return false,
    };
    matches!(
        word(next),
        b"=" | b"+="
            | b"-="
            | b"*="
            | b"/="
            | b"%="
            | b"++"
            | b"--"
            | b"|="
            | b"&="
            | b"^="
            | b"<<="
            | b">>="
            | b"**="
            | b"//="
            | b"&&="
            | b"||="
            | b"??="
    )
}

pub(in crate::measures) fn bindings(record: &FileRecord) -> impl Iterator<Item = &Item> {
    let mut seen = HashSet::new();
    record.items.iter().filter(move |item| {
        item.owner.is_none()
            && !item.is_local
            && matches!(item.kind, ItemKind::Variable | ItemKind::Constant)
            && seen.insert(item.name)
    })
}

type Key = (SourceLanguage, NameId);

struct Before<'a> {
    present: HashSet<(&'a Path, Key)>,
    removed: Pool<(Key, NameId)>,
}

impl<'a> Before<'a> {
    fn collect(
        view: &'a View<'_>,
        base: &'a Project,
        kept: &HashSet<(&Path, Key)>,
    ) -> Result<Self, Reason> {
        let mut old = Self {
            present: HashSet::new(),
            removed: Pool::new(),
        };
        for (file, record) in changed(view, base) {
            view.work().draw(record.items.len() as u64)?;
            for item in bindings(record) {
                let key = (record.language, item.name);
                let path = file.path.as_ref();
                if kept.contains(&(path, key)) {
                    old.present.insert((path, key));
                } else {
                    old.removed.add((key, item.signature));
                }
            }
        }
        Ok(old)
    }

    fn take(&mut self, path: &Path, key: Key, signature: NameId) -> BaseMatch {
        if self.present.contains(&(path, key)) {
            return BaseMatch::There;
        }
        self.removed.take(&(key, signature))
    }
}

/// Shadowed Go builtins use the same file and package rules for both checks.
pub(in crate::measures) struct Writers {
    delete: HashSet<FileId>,
    clear: HashSet<FileId>,
}

impl Writers {
    pub(in crate::measures) fn new(project: &Project, work: &Work) -> Result<Self, Reason> {
        let delete = super::shadows("delete", project, work)?;
        let clear = super::shadows("clear", project, work)?;
        Ok(Self { delete, clear })
    }

    pub(in crate::measures) fn sites<const CLOSURES: bool>(
        &self,
        project: &Project,
        f: &KeptFunction,
        work: &Work,
    ) -> Result<Vec<(u32, bool, bool)>, Reason> {
        let flow = project.flow(f.row, work)?;
        let outer = flow.outer_names::<CLOSURES>(f, work)?;
        let mut builtins = HashSet::new();
        if f.language == SourceLanguage::Go {
            for &(at, _, _) in &outer {
                let shadowed = match f.tokens.text(at, &f.text) {
                    b"delete" => &self.delete,
                    b"clear" => &self.clear,
                    _ => continue,
                };
                if !shadowed.contains(&f.row.file) {
                    builtins.insert(at);
                }
            }
        }
        Ok(outer
            .into_iter()
            .filter(|&(at, assigned, _)| assigned || changes(f, at, &builtins))
            .collect())
    }
}

/// Rust constants yield a fresh value at each use.
pub(in crate::measures) fn shared(
    project: &Project,
    language: SourceLanguage,
    item: &Item,
) -> bool {
    language != SourceLanguage::Rust
        || project
            .name(item.signature)
            .split_whitespace()
            .any(|token| token == "static")
}

fn written(
    project: &Project,
    files: &HashSet<FileId>,
    work: &Work,
) -> Result<HashMap<FileId, HashSet<NameId>>, Reason> {
    let mut writes = HashMap::<_, HashSet<_>>::new();
    let writers = Writers::new(project, work)?;
    for f in project.kept(work)? {
        if !files.contains(&f.row.file) {
            continue;
        }
        let function = project.function(f.row).ok_or(Reason::PartUnread)?;
        let item = project
            .record(f.row.file)
            .and_then(|r| r.items.get(function.item as usize))
            .ok_or(Reason::PartUnread)?;
        // An inner function may refer to a name from the enclosing body.
        if item.is_local {
            continue;
        }
        for (at, _, _) in writers.sites::<false>(project, f, work)? {
            writes
                .entry(f.row.file)
                .or_default()
                .insert(NameId::new(f.tokens.value[at as usize]));
        }
    }
    Ok(writes)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let earlier = bases(view)?;
    let head = view.head();
    let moved: HashMap<_, _> = moves(view.sources())
        .map(|(old, new)| (new.as_ref(), old))
        .collect();
    let mut kept = HashSet::new();
    let mut files = HashSet::new();
    let mut here = Vec::new();
    for (file, record) in changed(view, head) {
        view.work().draw(record.items.len() as u64)?;
        if !record.gaps.is_empty() {
            out.unknown(STATE, record.gaps[0].clone());
            continue;
        }
        let path = moved.get(file.path.as_ref()).copied().unwrap_or(&file.path);
        let all: Vec<_> = bindings(record).collect();
        if all.is_empty() {
            continue;
        }
        for item in &all {
            kept.insert((path, (record.language, item.name)));
        }
        files.insert(record.file);
        here.push((file, record, path, all));
    }
    let mut old = earlier
        .iter()
        .map(|base| Before::collect(view, base, &kept))
        .collect::<Result<Vec<_>, _>>()?;
    let writes = written(head, &files, view.work())?;
    out.looked(STATE, 0);
    for (file, record, path, all) in here {
        let total = all.len();
        out.looked(STATE, total as u64);
        let Some(names) = writes.get(&record.file) else {
            continue;
        };
        let affected: Vec<_> = all
            .into_iter()
            .filter(|item| names.contains(&item.name) && shared(head, record.language, item))
            .collect();
        let n = affected.len();
        for item in affected {
            let key = (record.language, item.name);
            let name = head.name(item.name);
            let place = Place::lines(&file.path, item.lines).named(name);
            let mut found = Finding::new(
                place,
                format!(
                    "A function appears to change {name}. Functions write to {n} of {total} module bindings in this file."
                ),
            );
            found.at_base = old
                .iter_mut()
                .map(|prior| prior.take(path, key, item.signature))
                .collect();
            out.finding(STATE, found);
        }
    }
    Ok(())
}
