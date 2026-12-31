//! Log calls per thousand source lines, with the original rate for comparison.
use super::{
    Answers, Arc, FileRecord, FileText, HashMap, HashSet, Link, MeasureId, NAME, NameId, Notes,
    Path, Place, Project, Reason, RowRef, View, Work, changed,
};
use crate::config::declared::Declared;
use crate::engine::answer::{Amount, BaseValue, PairKind, Rests, Sides, Value};
use crate::engine::facts::{
    CallForm, FileId, NameFlags, NameUse, SideSet, SourceFile, SourceLanguage,
};
use crate::measures::{marks::code::Code, shape::functions, size::old_files};

pub(super) const ROW: MeasureId = MeasureId("log-density");
const BIND: u16 = 57;

/// Keep the binding of simple factory calls such as logger = logging.getLogger(...).
pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let code = Code::new(file);
    for (row, call) in (0..).zip(&file.tree.calls) {
        let path = call.callee.of(&file.tree.segments);
        let Some(&first) = path.first() else { continue };
        if first >= 2 && matches!(code.text(first - 1), "=" | ":=") && code.is_name(first - 2) {
            notes.add(BIND, row, Some(code.text(first - 2)), 0)?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Name {
    Library,
    Console,
    Logger,
    Method,
    Factory,
}

fn method(word: &str) -> bool {
    matches!(
        word,
        "info"
            | "warn"
            | "error"
            | "debug"
            | "trace"
            | "log"
            | "warning"
            | "critical"
            | "exception"
            | "fatal"
            | "panic"
            | "Info"
            | "Debug"
            | "Warn"
            | "Error"
            | "Fatal"
            | "Panic"
            | "Print"
            | "Println"
            | "Printf"
            | "Fatalf"
            | "Fatalln"
            | "Panicf"
            | "Panicln"
            | "InfoContext"
            | "WarnContext"
            | "DebugContext"
            | "ErrorContext"
            | "Log"
            | "Infof"
            | "Warnf"
            | "Errorf"
            | "Debugf"
    )
}

fn factory(word: &str) -> bool {
    matches!(
        word,
        "getLogger"
            | "Logger"
            | "createLogger"
            | "getChild"
            | "New"
            | "Default"
            | "With"
            | "pino"
            | "child"
    )
}

fn severity(name: &str) -> bool {
    matches!(name, "info" | "warn" | "error" | "trace" | "debug")
}

fn library(language: SourceLanguage, path: &str) -> bool {
    match language {
        SourceLanguage::Rust => matches!(path, "log" | "tracing"),
        SourceLanguage::Python => matches!(path, "logging" | "loguru" | "structlog"),
        SourceLanguage::Go => matches!(
            path,
            "log" | "log/slog" | "go.uber.org/zap" | "github.com/sirupsen/logrus"
        ),
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            matches!(
                path,
                "pino" | "winston" | "bunyan" | "log4js" | "node:console" | "console"
            )
        }
    }
}

type Names = HashMap<NameId, Name>;

fn imports(project: &Project, record: &FileRecord, work: &Work) -> Result<Names, Reason> {
    let mut names = HashMap::new();
    let local = project.imports(work)?.of(record.file);
    let internal = local.iter().map(|edge| edge.import).collect::<HashSet<_>>();
    work.draw((local.len() + record.imports.len() + record.import_names.len()) as u64)?;
    for (row, import) in (0..).zip(&record.imports) {
        if internal.contains(&row) || import.level != 0 {
            continue;
        }
        let path = project.name(import.path);
        let (root, last) = path.split_once("::").unwrap_or((path, ""));
        if !library(record.language, root) {
            continue;
        }
        let brought = import.names.of(&record.import_names);
        if brought.is_empty() {
            let here = import
                .here
                .or_else(|| project.find(path.rsplit(['/', ':']).next()?));
            if let Some(key) = here {
                names.insert(
                    key,
                    if matches!(root, "console" | "node:console") {
                        Name::Console
                    } else if method(last) {
                        Name::Method
                    } else {
                        Name::Library
                    },
                );
            }
        }
        for item in brought {
            let original = project.name(item.name);
            let name = if matches!(root, "console" | "node:console") {
                if severity(original) {
                    Name::Method
                } else {
                    Name::Console
                }
            } else if method(original) {
                Name::Method
            } else if factory(original) || (root == "pino" && original == "default") {
                Name::Factory
            } else if original == "logger" {
                Name::Logger
            } else {
                Name::Library
            };
            names.insert(item.here, name);
        }
    }
    Ok(names)
}

struct Loggers {
    names: Names,
    receivers: HashSet<(Option<crate::engine::facts::RowId>, NameId)>,
}

impl Loggers {
    fn new(project: &Project, record: &FileRecord, work: &Work) -> Result<Self, Reason> {
        let names = imports(project, record, work)?;
        let mut receivers = HashSet::new();
        work.draw(record.notes.len() as u64)?;
        for note in record.notes_of(NAME).iter().filter(|n| n.kind == BIND) {
            let Some(name) = note.name else { continue };
            let call = &record.calls[note.line as usize];
            let path = call.callee.of(&record.callee_names);
            let (Some(first), Some(&last)) = (path.first(), path.last()) else {
                continue;
            };
            let source = names.get(first);
            if source == Some(&Name::Factory)
                || (source == Some(&Name::Library)
                    && (factory(project.name(last)) || project.name(*first) == "pino"))
            {
                receivers.insert((call.function, name));
            }
        }
        Ok(Self { names, receivers })
    }

    fn logged(&self, project: &Project, record: &FileRecord, row: usize) -> Result<bool, Reason> {
        let call = &record.calls[row];
        let path = call.callee.of(&record.callee_names);
        let (Some(&first), Some(&last)) = (path.first(), path.last()) else {
            return Ok(false);
        };
        let name = project.name(last);
        let root = project.name(first);
        let source = self.names.get(&first);
        if call.form == CallForm::Macro {
            return Ok(
                (matches!(root, "tracing" | "log") && path.len() > 1 && method(name))
                    || source == Some(&Name::Method)
                    || (source == Some(&Name::Library) && method(name)),
            );
        }
        if self.receivers.contains(&(call.function, first)) {
            return Ok(method(name) && path.len() > 1);
        }
        let shadow = NameUse::find(&record.name_uses, call.function, first)
            .is_some_and(|u| u.flags().has(NameFlags::MADE_HERE));
        if shadow && source.is_some() {
            return Ok(false);
        }
        if path.len() == 1 {
            return Ok(source == Some(&Name::Method));
        }
        let builtin = source.is_none()
            && root == "console"
            && matches!(
                record.language,
                SourceLanguage::TypeScript | SourceLanguage::JavaScript | SourceLanguage::Script
            );
        if builtin || source == Some(&Name::Console) {
            return Ok(!shadow && path.len() == 2 && severity(name));
        }
        if !method(name) {
            return Ok(false);
        }
        if (self.receivers.contains(&(None, first)) && !shadow)
            || matches!(source, Some(Name::Library | Name::Logger))
        {
            return Ok(true);
        }
        if matches!(root, "log" | "logger" | "logging" | "slog" | "tracing") {
            return Err(Reason::UnclearLink);
        }
        Ok(false)
    }
}

struct Side<'a> {
    project: &'a Project,
    wrappers: HashSet<(&'a Path, &'a str)>,
}

impl<'a> Side<'a> {
    fn new(project: &'a Project, declared: Option<&'a Declared>) -> Self {
        let wrappers = declared
            .into_iter()
            .flat_map(|d| &d.log_wrappers)
            .map(|w| (Path::new(&w.path), w.function.as_str()))
            .collect();
        Self { project, wrappers }
    }
    fn count(&self, record: &FileRecord, work: &Work) -> Result<Option<u32>, Reason> {
        let project = self.project;
        let links = project.links(work)?;
        let logs = Loggers::new(project, record, work)?;
        let mut count = 0;
        work.draw(1 + (record.calls.len() + record.callee_names.len()) as u64)?;
        for row in 0..record.calls.len() {
            let at = RowRef {
                file: record.file,
                row: u32::try_from(row).map_err(|_size| Reason::TooLarge)?,
            };
            if let Link::Certain(target) = links.target(at) {
                let item = &project.record(target.file).ok_or(Reason::PartUnread)?.items
                    [target.row as usize];
                let file = project
                    .sources()
                    .file(target.file)
                    .ok_or(Reason::PartUnread)?;
                count += u32::from(
                    self.wrappers
                        .contains(&(file.path.as_ref(), project.name(item.name))),
                );
                continue;
            }
            match logs.logged(project, record, row) {
                Ok(found) => count += u32::from(found),
                Err(Reason::UnclearLink) => return Ok(None),
                Err(why) => return Err(why),
            }
        }
        Ok(Some(count))
    }
    fn before(&self, old: Option<FileId>, work: &Work, path: &Path) -> Result<BaseValue, Reason> {
        let Some(id) = old else {
            return Ok(BaseValue::Absent);
        };
        let Some(record) = self.project.record(id) else {
            return Ok(BaseValue::Unknown(Reason::PartUnread));
        };
        if record.lines.code == 0 {
            return Ok(BaseValue::Absent);
        }
        let Some(count) = self.count(record, work)? else {
            return Ok(BaseValue::Unknown(Reason::UnclearLink));
        };
        let file = self.project.sources().file(id).ok_or(Reason::PartUnread)?;
        let moved = path != file.path.as_ref();
        Ok(BaseValue::Known {
            value: rate(count, record.lines.code),
            pair: if moved {
                PairKind::Moved
            } else {
                PairKind::Same
            },
            path: moved.then(|| Arc::clone(&file.path)),
        })
    }
}

fn rate(count: u32, lines: u32) -> Value {
    Value::exact(Amount::Number(1000.0 * f64::from(count) / f64::from(lines)))
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let work = view.work();
    let project = view.head();
    let head = Side::new(project, view.optional_declarations()?);
    let declarations = view.base_declared()?;
    let set = view.sources();
    let bases = functions::bases(view)?
        .iter()
        .enumerate()
        .map(|(i, base)| (Side::new(base, declarations.get(i)), old_files(set, i)))
        .collect::<Vec<_>>();
    let moves = changed::moves(set)
        .map(|(old, new)| (new.as_ref(), old))
        .collect::<HashMap<_, _>>();
    let mut others = Vec::new();
    let mut upper = Vec::new();
    let mut seen = 0;
    for record in project.records() {
        let file = set.file(record.file).ok_or(Reason::PartUnread)?;
        let lines = record.lines.code;
        if !file.class.may_get_finding() || !out.reads(ROW, record.language) || lines == 0 {
            continue;
        }
        seen += 1;
        let path = file.path.as_ref();
        let original = moves.get(path).copied().unwrap_or(path);
        let mut old = Vec::new();
        for (i, (base, files)) in bases.iter().enumerate() {
            let id = if file.side.has(SideSet::base(i)) {
                Some(record.file)
            } else {
                files.get(original).copied()
            };
            old.push(base.before(id, work, path)?);
        }
        let place = Place {
            path: Some(Arc::clone(&file.path)),
            ..Place::project()
        };
        let Some(count) = head.count(record, work)? else {
            others.push(0.);
            upper.push(f64::INFINITY);
            uncertain(out, &place, &old, file);
            continue;
        };
        let value = rate(count, lines);
        let number = value.amount.as_number().ok_or(Reason::Undefined)?;
        upper.push(number);
        if !changed::is_changed(file) && functions::is_unchanged(&old, value) {
            others.push(number);
            continue;
        }
        emit(
            out,
            place,
            count,
            lines,
            Sides {
                head: value,
                bases: old,
            },
        );
    }
    let complete = |side: &Project| {
        side.settings().gaps.is_empty() && side.records().iter().all(|r| r.gaps.is_empty())
    };
    if view.all_files_available()
        && complete(project)
        && bases.iter().all(|(base, _)| complete(base.project))
    {
        out.weighed(ROW);
    }
    out.looked(ROW, seen);
    out.population(ROW, others);
    out.upper_population(ROW, upper);
    Ok(())
}

fn uncertain(out: &mut Answers<'_>, place: &Place, old: &[BaseValue], file: &SourceFile) {
    let gap = place.gap(Reason::UnclearLink);
    if !changed::is_changed(file)
        && old
            .iter()
            .all(|v| matches!(v, BaseValue::Unknown(Reason::UnclearLink)))
    {
        out.unknown_before(ROW, gap);
    } else {
        out.unknown(ROW, gap);
    }
}

fn emit(out: &mut Answers<'_>, place: Place, count: u32, lines: u32, sides: Sides) {
    out.explain(
        ROW,
        &place,
        format!(
            "{count} log call{} in {lines} code line{}",
            if count == 1 { "" } else { "s" },
            if lines == 1 { "" } else { "s" }
        ),
    );
    out.value(ROW, place, sides, Rests::OnPlace);
}
