//! The first pass over files in memory, in the small language of [`small`](super::small).

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use super::super::answer::{Gap, PairKind, Reason};
use super::super::facts::{
    ByteOrigin, Change, ChangeStatus, ChangedFile, FactGroup, FactSet, FileId, FileLook, FileText,
    KeptFunction, PathClass, RowRef, SideSet, SourceFile, SourceLanguage, SourceSet, TokenKind,
    Tokens,
};
use super::super::read::{parse, read_with};
use super::super::{ByteSource, Limits, Notes, Project, ReadPlan, Reading, Work};
use super::small;
use crate::fixture::Random;
use crate::measures::{Answers, Unit, UnitName, View};

const BASE: FactSet = FactSet::of(&[FactGroup::Base]);
const FLOW: FactSet = FactSet::of(&[FactGroup::Base, FactGroup::Flow]);

/// Files in memory, by their number.
#[derive(Debug, Default)]
struct Memory {
    files: Vec<SourceFile>,
    texts: Vec<Result<Vec<u8>, Reason>>,
    renamed: Vec<ChangedFile>,
    units: Vec<&'static dyn Unit>,
    /// The readers of the real languages, and not [`small`].
    is_real: bool,
}

impl ByteSource for Memory {
    fn read(&self, file: &SourceFile, into: &mut Vec<u8>) -> Result<(), Reason> {
        let position = self.files.iter().position(|own| own == file);
        let text = self.texts[position.unwrap()].as_ref();
        into.clear();
        into.extend_from_slice(text.map_err(|&reason| reason)?);
        Ok(())
    }
}

fn base(position: usize) -> SideSet {
    SideSet::base(position)
}

fn both() -> SideSet {
    SideSet::HEAD.with(base(0))
}

impl Memory {
    /// Add them sorted by path and then by side.
    fn add(mut self, path: &str, side: SideSet, text: &str) -> Self {
        self.texts.push(Ok(text.as_bytes().to_vec()));
        self.files.push(SourceFile {
            path: Arc::from(Path::new(path)),
            language: SourceLanguage::of(Path::new(path)),
            class: PathClass::Product,
            new_class: None,
            hidden: false,
            side,
            origin: ByteOrigin::Disk,
            size: text.len() as u64,
            look: FileLook::Unknown,
        });
        self
    }

    fn unread(mut self, path: &str, side: SideSet, reason: Reason) -> Self {
        self = self.add(path, side, "");
        *self.texts.last_mut().unwrap() = Err(reason);
        self
    }

    fn renamed(mut self, from: &str, to: &str) -> Self {
        self.renamed.push(ChangedFile {
            path: Arc::from(Path::new(to)),
            old_path: Some(Arc::from(Path::new(from))),
            status: ChangeStatus::Renamed,
            added: Vec::new(),
            removed: Vec::new(),
        });
        self
    }

    fn read(&self, bases: usize, needs: FactSet, limits: &Limits) -> Reading {
        self.read_from(self, bases, needs, limits)
    }

    fn read_from(
        &self,
        source: &dyn ByteSource,
        bases: usize,
        needs: FactSet,
        limits: &Limits,
    ) -> Reading {
        let set = SourceSet {
            root: "".into(),
            files: self.files.clone(),
            gaps: Vec::new(),
            modules: Vec::new(),
            change: Change {
                head: None,
                bases: Ok((0..bases).map(|base| base.to_string()).collect()),
                files: self.renamed.clone(),
                commits: Vec::new(),
            },
        };
        let plan = ReadPlan {
            units: &self.units,
            needs,
            settings: Vec::new(),
        };
        let parse = if self.is_real { parse } else { small::parse };
        read_with(&Arc::new(set), source, plan, limits, parse).unwrap()
    }
}

fn with_threads(threads: usize) -> Limits {
    Limits {
        threads,
        ..Limits::gate()
    }
}

/// Everything that a reading holds, with names as text.
fn shown(reading: &Reading) -> String {
    let mut text = format!("{:?}\n", reading.gaps);
    let names: Vec<&str> = reading.head.names().texts().collect();
    writeln!(text, "{names:?}").unwrap();
    let bases = reading.bases.iter().flatten();
    for project in [&reading.head].into_iter().chain(bases) {
        writeln!(text, "{:?}\n{:?}", project.records(), project.pairs()).unwrap();
        for kept in kept(project) {
            writeln!(text, "{:?}", (kept.row, kept.in_sample, &kept.parameters)).unwrap();
            writeln!(text, "{:?}\n{:?}", kept.tokens.value, kept.nodes).unwrap();
        }
    }
    text
}

fn kept(project: &Project) -> &[Arc<KeptFunction>] {
    let work = Work::new(1 << 20, None, FLOW);
    project.kept(&work).unwrap()
}

fn name_of(project: &Project, row: RowRef) -> String {
    let path = &project.sources().file(row.file).unwrap().path;
    let name = project.name(project.function(row).unwrap().name);
    format!("{}:{name}", path.display())
}

/// `head <- base`, or `-` for none.
fn pairs(reading: &Reading) -> Vec<(String, String, PairKind)> {
    let base = &reading.bases.as_ref().unwrap()[0];
    let show = |project: &Project, row: Option<RowRef>| {
        row.map_or_else(|| "-".to_owned(), |row| name_of(project, row))
    };
    let pairs = base.pairs().iter();
    pairs
        .map(|pair| {
            let (new, old) = (show(&reading.head, pair.head), show(base, pair.base));
            (new, old, pair.kind)
        })
        .collect()
}

fn random_project(files: u32) -> Memory {
    let mut random = Random::new(17);
    let mut memory = Memory::default();
    for file in 0..files {
        let mut text = String::new();
        for _ in 0..random.below(12) {
            let (name, called) = (random.below(300), random.below(300));
            let number = random.below(50);
            writeln!(
                text,
                "fn f{name}(a) {{ let v{number} = a; if a {{ f{called}(v{number}, {number}); }} }}"
            )
            .unwrap();
        }
        let path = format!("{file:04}.rs");
        memory = match file % 7 {
            0 => memory
                .add(&path, SideSet::HEAD, &text)
                .add(&path, base(0), &format!("{text} fn g{file}() {{ a; }}"))
                .add(&path, base(1), &format!("fn h() {{ b; }} {text}")),
            1 if file % 5 == 0 => memory.unread(&path, both(), Reason::Unreadable),
            2 if file % 4 == 0 => memory.add(&path, both(), "PANIC"),
            _ => memory.add(&path, both().with(base(1)), &text),
        };
    }
    memory
}

#[test]
fn one_thread_gives_the_same_as_eight() {
    let memory = random_project(300);
    let limits = |threads| Limits {
        sample: 100,
        ..with_threads(threads)
    };
    let one = memory.read(2, FLOW, &limits(1));
    let in_sample = kept(&one.head).iter().filter(|kept| kept.in_sample).count();
    assert_eq!(in_sample, 100);
    let expected = shown(&one);
    for threads in [2, 3, 8, 8, 8] {
        let other = memory.read(2, FLOW, &limits(threads));
        assert!(shown(&other) == expected, "{threads} threads");
        assert_eq!(other.counts.tokens, one.counts.tokens);
        assert_eq!(other.counts.lexer_steps, one.counts.lexer_steps);
        assert_eq!(other.counts.tree_steps, one.counts.tree_steps);
    }
}

#[test]
fn a_file_that_panics_or_is_not_read_is_a_gap_and_the_others_go_on() {
    let memory = Memory::default()
        .add("a.rs", both(), "fn f() { }")
        .add("b.rs", both(), "PANIC")
        .unread("c.rs", both(), Reason::HiddenByGit)
        .add("d.md", both(), "PANIC")
        .add("e.rs", both(), "fn g() { }");
    let reading = memory.read(1, FactSet::default(), &with_threads(2));
    let gap = |file: usize, reason| {
        let id = FileId(u32::try_from(file).unwrap());
        (id, Gap::file(&memory.files[file].path, reason))
    };
    let expected = [gap(1, Reason::Unreadable), gap(2, Reason::HiddenByGit)];
    assert_eq!(reading.gaps.files, expected);
    assert_eq!(reading.head.records().len(), 2);
    assert_eq!(reading.counts.files, 2);
    assert_eq!(reading.bases.unwrap_err(), Reason::UndeclaredFact);
}

#[test]
fn a_gap_at_an_old_version_leaves_the_head_alone() {
    let memory = Memory::default()
        .add("a.rs", SideSet::HEAD, "fn f() { }")
        .unread("a.rs", base(0), Reason::PartialClone);
    let reading = memory.read(1, BASE, &with_threads(8));
    let sources = &reading.sources;
    assert_eq!(reading.gaps.of_side(sources, SideSet::HEAD), []);
    assert_eq!(reading.gaps.of_side(sources, base(0)).len(), 1);
    assert_eq!(reading.head.records().len(), 1);
    // Nobody knows whether the function is new.
    let expected = [("a.rs:f".to_owned(), "-".to_owned(), PairKind::Guessed)];
    assert_eq!(pairs(&reading), expected);
}

#[test]
fn sides_share_what_did_not_change() {
    let memory = Memory::default()
        .add("a.rs", both(), "fn f() { }")
        .add("b.rs", SideSet::HEAD, "fn g() { 1; }")
        .add("b.rs", base(0), "fn g() { 2; }");
    let reading = memory.read(1, FLOW, &with_threads(8));
    let base = &reading.bases.as_ref().unwrap()[0];
    assert!(Arc::ptr_eq(&reading.head.records()[0], &base.records()[0]));
    assert!(Arc::ptr_eq(&kept(&reading.head)[0], &kept(base)[0]));
    let files = |project: &Project| -> Vec<u32> {
        kept(project).iter().map(|kept| kept.row.file.0).collect()
    };
    assert_eq!(
        (files(&reading.head), files(base)),
        (vec![0, 1], vec![0, 2])
    );
}

#[test]
fn functions_are_paired_by_name_then_body_then_rename() {
    let old =
        "fn same() { 1; } fn moved() { 2; } fn gone() { 3; } fn twice() { 4; } fn twice() { 5; }";
    let new = "fn same() { 9; } fn fresh() { 8; } fn twice() { 5; } fn twice() { 6; }";
    let memory = Memory::default()
        .add("a.rs", SideSet::HEAD, new)
        .add("a.rs", base(0), old)
        .add("b.rs", SideSet::HEAD, "fn moved() { 2; } fn other() { 3; }")
        .add("c.rs", base(0), "fn edited() { 1; 1; }")
        .add("d.rs", SideSet::HEAD, "fn edited() { 1; 2; }")
        .add("e.rs", both(), "fn quiet() { }")
        .renamed("c.rs", "d.rs");
    let reading = memory.read(1, BASE, &with_threads(8));
    let expected = [
        ("a.rs:same", "a.rs:same", PairKind::Same),
        ("a.rs:fresh", "-", PairKind::Same),
        ("a.rs:twice", "a.rs:twice", PairKind::Same),
        ("a.rs:twice", "a.rs:twice", PairKind::Same),
        ("b.rs:moved", "a.rs:moved", PairKind::Moved),
        ("b.rs:other", "a.rs:gone", PairKind::Moved),
        ("d.rs:edited", "c.rs:edited", PairKind::Guessed),
    ];
    let found = pairs(&reading);
    let found: Vec<(&str, &str, PairKind)> = found
        .iter()
        .map(|(now, before, kind)| (now.as_str(), before.as_str(), *kind))
        .collect();
    assert_eq!(found, expected);
    let twice = reading.bases.as_ref().unwrap()[0].pairs()[2];
    assert_eq!(twice.base.unwrap().row, 4, "the one with the equal body");
}

/// A file before and after, in a real language.
fn before_and_after(path: &str, old: &str, new: &str) -> Reading {
    let memory = Memory {
        is_real: true,
        ..Memory::default()
    };
    let memory = memory.add(path, SideSet::HEAD, new);
    memory
        .add(path, base(0), old)
        .read(1, BASE, &with_threads(1))
}

/// The lexer joins the end of a type with the `=` behind it. That is no part of the type.
#[test]
fn a_type_has_the_same_text_with_and_without_a_space_before_the_equal_sign() {
    for (joined, wanted) in [
        ("let b: Promise<void>= x;", "b: Promise<void>"),
        ("let b: A<B<void>>= x;", "b: A<B<void>>"),
        ("let b: A<B<C<void>>>= x;", "b: A<B<C<void>>>"),
        ("function f(b: A<B>= x) {}", "A<B>"),
        ("class C { b: A<B<D>>= x }", "A<B<D>>"),
        ("class C { constructor(private b: A<B>= x) {} }", "A<B>"),
        ("const f = (b): A<B>=> x;", "A<B>"),
        ("const f = (b): A<B<C>>=> x;", "A<B<C>>"),
    ] {
        let spaced = joined.replacen(">=", "> =", 1);
        let reading = before_and_after("a.ts", &spaced, joined);
        let names = reading.head.names();
        let has_it = |project: &Project| {
            let record = &project.records()[0];
            let signatures = record.items.iter().map(|item| Some(item.signature));
            let parameters = record.parameters.iter().map(|one| one.written);
            let members = record.members.iter().map(|one| one.written);
            let results = record.functions.iter().map(|one| one.result);
            let mut texts = signatures.chain(parameters).chain(members).chain(results);
            texts.any(|text| text.is_some_and(|text| names.name(text) == wanted))
        };
        assert!(has_it(&reading.bases.as_ref().unwrap()[0]), "{spaced}");
        assert!(has_it(&reading.head), "{joined}");
    }
}

/// Everything after the first edit has the order and another body, so only the place can tell.
#[test]
fn a_function_is_paired_with_the_one_in_the_same_impl_or_with_the_same_computed_name() {
    let cases = [
        (
            "a.rs",
            "impl From<A> for E { fn from(a: A) { x(1) } } impl From<B> for E { fn from(b: B) { y(1) } }",
            "impl From<B> for E { fn from(b: B) { y(2) } } impl From<A> for E { fn from(a: A) { x(2) } }",
        ),
        (
            "a.rs",
            "impl T for (A, B) { fn f() { x(1) } } impl T for [A; 2] { fn f() { y(1) } }",
            "impl T for [A; 2] { fn f() { y(2) } } impl T for (A, B) { fn f() { x(2) } }",
        ),
        (
            "a.ts",
            "class C { [a.b]() { x(1) } [a.c]() { y(1) } }",
            "class C { [a.c]() { y(2) } [a.b]() { x(2) } }",
        ),
        (
            "a.ts",
            "const o = { [a]() { x(1) }, [b]() { y(1) } }",
            "const o = { [b]() { y(2) }, [a]() { x(2) } }",
        ),
    ];
    for (path, old, new) in cases {
        let reading = before_and_after(path, old, new);
        let project = &reading.bases.as_ref().unwrap()[0];
        let rows: Vec<_> = project
            .pairs()
            .iter()
            .map(|pair| (pair.head.unwrap().row, pair.base.unwrap().row, pair.kind))
            .collect();
        let wanted = [(0, 1, PairKind::Same), (1, 0, PairKind::Same)];
        assert_eq!(rows, wanted, "{new}");
    }
}

#[test]
fn an_impl_that_is_written_in_another_way_keeps_its_functions_as_a_guess() {
    let old = "impl<T> A<T> { fn f() { x(1) } }";
    let new = "impl<T: B> A<T> where T: C { fn f() { x(2) } }";
    let reading = before_and_after("a.rs", old, new);
    let pairs = pairs(&reading);
    assert_eq!(pairs.len(), 1);
    assert_eq!(
        (pairs[0].1.as_str(), pairs[0].2),
        ("a.rs:f", PairKind::Guessed)
    );
}

/// `::a` is always a package. Without the mark it could be a module of the same name.
#[test]
fn the_leading_separator_of_an_import_reaches_the_record() {
    let text = "use ::a::B; use c::D; use {::e::F, g::H}; use ::{i::J, k}; use l;";
    let reading = before_and_after("a.rs", "", text);
    let names = reading.head.names();
    let record = &reading.head.records()[0];
    let found: Vec<_> = record
        .imports
        .iter()
        .map(|import| {
            let brought = import.names.of(&record.import_names).iter();
            let brought: Vec<&str> = brought.map(|name| names.name(name.name)).collect();
            (names.name(import.path), brought.join(","), import.is_global)
        })
        .map(|(path, brought, is_global)| (format!("{path}/{brought}"), is_global))
        .collect();
    let global: Vec<&str> = found
        .iter()
        .filter(|own| own.1)
        .map(|own| own.0.as_str())
        .collect();
    let near: Vec<&str> = found
        .iter()
        .filter(|own| !own.1)
        .map(|own| own.0.as_str())
        .collect();
    assert_eq!(global, ["a/B", "e/F", "i/J", "/k"], "{found:?}");
    assert_eq!(near, ["c/D", "g/H", "/l"], "{found:?}");
}

/// The end of a template has all the lines from its last hole on.
#[test]
fn a_function_that_ends_in_a_template_has_all_its_lines() {
    let text = "// x\nconst main = (a) => `one ${a}\ntwo\nthree\nfour`\n";
    let reading = before_and_after("a.ts", "", text);
    let function = &reading.head.records()[0].functions[0];
    assert_eq!((function.lines.first, function.lines.last), (2, 5));
    assert_eq!(function.counts.code_lines, 4);
}

#[test]
fn the_sample_takes_as_many_functions_from_one_file_as_it_needs() {
    let text = "fn a() { 1; } fn b() { 2; } fn c() { 3; } fn d() { 4; }";
    let memory = Memory::default().add("a.rs", SideSet::HEAD, text);
    let count = |sample| {
        let limits = Limits {
            sample,
            ..with_threads(1)
        };
        kept(&memory.read(0, FLOW, &limits).head).len()
    };
    assert_eq!([count(1), count(3), count(9)], [1, 3, 4]);
}

/// A few files of such text would need far more memory than their size tells.
#[test]
fn a_file_with_a_record_out_of_all_proportion_is_a_gap() {
    let read = |text: &str| {
        let memory = Memory {
            is_real: true,
            ..Memory::default()
        };
        let memory = memory.add("a.rs", SideSet::HEAD, text);
        let reading = memory.read(0, BASE, &with_threads(1));
        let gaps = reading.gaps.files.iter().map(|(_, gap)| gap.reason);
        gaps.collect::<Vec<_>>()
    };
    assert_eq!(
        read(&"fn f(){} ".repeat(1_000)),
        [],
        "a small one is no danger"
    );
    assert_eq!(read(&"fn f(){} ".repeat(100_000)), [Reason::TooLarge]);
    // Each text has a place in the table of names, and the tree does not say that they differ.
    let texts: Vec<String> = (0..200_000).map(|own| format!("\"{own:x}\"")).collect();
    let texts = format!("const A: &[&str] = &[{}];", texts.join(","));
    assert_eq!(read(&texts), [Reason::TooLarge]);
    assert_eq!(
        read(
            &"/// Says it.\npub fn name(argument: u8) {\n    call(argument);\n}\n\n".repeat(30_000)
        ),
        []
    );
}

#[test]
fn several_equal_names_without_an_equal_body_are_a_guess() {
    let memory = Memory::default()
        .add("a.rs", SideSet::HEAD, "fn f() { 1; } fn f() { 2; }")
        .add("a.rs", base(0), "fn f() { 3; } fn f() { 4; } fn f() { 5; }");
    let kinds: Vec<PairKind> = pairs(&memory.read(1, BASE, &with_threads(1)))
        .iter()
        .map(|pair| pair.2)
        .collect();
    assert_eq!(
        kinds,
        [PairKind::Guessed, PairKind::Guessed, PairKind::Same]
    );
}

#[test]
fn the_bases_say_why_there_is_none() {
    let memory = Memory::default().add("a.rs", both(), "");
    let why = |bases, needs| {
        memory
            .read(bases, needs, &with_threads(1))
            .bases
            .unwrap_err()
    };
    assert_eq!(why(0, BASE), Reason::NoMergeBase);
    assert_eq!(why(5, BASE), Reason::TooManyBases);
    assert_eq!(why(1, FactSet::default()), Reason::UndeclaredFact);
}

#[test]
fn a_kept_function_stands_on_its_own() {
    let text = "// first\nfn a() { }\n// é\nfn b(x, y) {\n  if x { c(\"é\", y); }\n}";
    let memory = Memory::default()
        .add("a.rs", SideSet::HEAD, text)
        .add("a.rs", base(0), "");
    let reading = memory.read(1, FLOW, &with_threads(1));
    let own = &kept(&reading.head)[1];
    assert_eq!(&*own.text, &text.as_bytes()[text.find("fn b").unwrap()..]);
    assert_eq!((own.first_line, own.tokens.line_of(15)), (4, 2));
    let name = |name| reading.head.name(name).to_owned();
    let parameters: Vec<String> = own.parameters.iter().map(|&own| name(own)).collect();
    assert_eq!(parameters, ["x", "y"]);
    assert_eq!(own.nodes.len(), 1 + own.nodes[0].size as usize);
    assert_eq!(own.nodes[0].token, 1);
    assert_eq!(own.tokens.kind.last(), Some(&TokenKind::End));
    assert_eq!(own.tokens.text(1, &own.text), b"b");
    let c = reading.head.find("c").unwrap().number();
    assert!(own.tokens.value.contains(&c));
    for (token, &mate) in own.tokens.mate.iter().enumerate() {
        assert!(mate == Tokens::NONE || own.tokens.mate[mate as usize] as usize == token);
    }
}

#[test]
fn a_function_that_is_too_long_for_flow_is_missed_only_there() {
    let long = "a; ".repeat(50);
    let memory = Memory::default()
        .add(
            "a.rs",
            SideSet::HEAD,
            &format!("fn f() {{ {long} }} fn g() {{ }}"),
        )
        .add("a.rs", base(0), "fn f() { } fn g() { }");
    let limits = Limits {
        kept_tokens: 50,
        ..with_threads(1)
    };
    let reading = memory.read(1, FLOW, &limits);
    let work = Work::new(1 << 20, None, FLOW);
    assert_eq!(reading.head.kept(&work).unwrap().len(), 1);
    assert_eq!(work.missed()[0].1, Reason::TooLarge);
    let base_work = Work::new(1 << 20, None, FLOW);
    let base = &reading.bases.as_ref().unwrap()[0];
    assert_eq!(base.kept(&base_work).unwrap().len(), 2);
    assert_eq!(base_work.missed(), []);
}

/// Says that each file has 8 MiB, and counts how many are open at the same time.
#[derive(Debug, Default)]
struct LargeFiles {
    open: AtomicUsize,
    most: AtomicUsize,
}

impl ByteSource for LargeFiles {
    fn read(&self, _file: &SourceFile, into: &mut Vec<u8>) -> Result<(), Reason> {
        let open = self.open.fetch_add(1, Ordering::SeqCst) + 1;
        self.most.fetch_max(open, Ordering::SeqCst);
        // Time for the other workers to come in.
        thread::sleep(Duration::from_millis(5));
        self.open.fetch_sub(1, Ordering::SeqCst);
        into.clear();
        Ok(())
    }
}

#[test]
fn only_as_many_large_files_are_open_as_the_memory_allows() {
    let mut memory = Memory::default();
    for file in 0..8 {
        memory = memory.add(&format!("{file}.rs"), both(), "");
    }
    for file in &mut memory.files {
        file.size = 8 << 20;
    }
    let most = |bytes| {
        let source = LargeFiles::default();
        let limits = Limits {
            memory: bytes,
            ..with_threads(8)
        };
        let reading = memory.read_from(&source, 1, FLOW, &limits);
        assert_eq!(reading.counts.files, 8, "none waits for ever");
        source.most.into_inner()
    };
    assert!(most(Limits::gate().memory) <= 2);
    // One that needs more than there is runs alone.
    assert_eq!(most(1 << 20), 1);
}

fn break_on_bad(text: &[u8]) {
    assert!(!text.starts_with(b"fn bad"), "a fault on purpose");
}

/// A unit with a fault that shows in one file.
#[derive(Debug)]
struct Faulty;

impl Unit for Faulty {
    fn name(&self) -> UnitName {
        UnitName("faulty")
    }

    fn read(&self, file: &FileText<'_>, _notes: &mut Notes<'_>) -> Result<(), Reason> {
        break_on_bad(file.text);
        Ok(())
    }

    fn run(&self, _view: &View<'_>, _out: &mut Answers<'_>) -> Result<(), Reason> {
        Ok(())
    }
}

#[test]
fn a_unit_that_panics_costs_one_file() {
    let mut memory = Memory::default()
        .add("a.rs", both(), "fn a() { x; }")
        .add("b.rs", both(), "fn bad() { y; }")
        .add("c.rs", both(), "fn c() { z; }");
    memory.units = vec![&Faulty];
    let reading = memory.read(1, BASE, &with_threads(1));
    let gaps: Vec<_> = reading.gaps.files.iter().map(|(id, _)| *id).collect();
    assert_eq!(gaps, [FileId(1)]);
    assert_eq!(reading.head.records().len(), 2);
    assert_eq!(reading.head.find("bad"), None, "nothing half done stays");
}

#[test]
fn twice_the_files_cost_at_most_2_2_times_the_steps() {
    let steps = |files| {
        let counts = random_project(files).read(2, FLOW, &with_threads(4)).counts;
        [counts.lexer_steps, counts.tree_steps, counts.name_steps]
    };
    let (small, large) = (steps(700), steps(1_400));
    for (one, two) in small.into_iter().zip(large) {
        assert!(two * 10 <= one * 22, "{one} {two}");
    }
}

/// Files of all languages that call each other, more than one thread takes at once.
fn linked_project() -> Memory {
    let mut memory = Memory {
        is_real: true,
        ..Memory::default()
    };
    for (path, text) in [
        (
            "go/m{}.go",
            "package go\nfunc go{}() { go{next}(); a.total() }\n",
        ),
        (
            "py/m{}.py",
            "from .m{next} import total\nclass A{}:\n  def get(self): return self.total() + total()\ndef total(): pass\n",
        ),
        (
            "rs/m{}.rs",
            "use super::m{next}::total; pub struct A{}; impl A{} { pub fn get() { total(); } } pub fn total() { if a { A{}::get(); } }\n",
        ),
        (
            "ts/m{}.ts",
            "import { all } from './m{next}'\nfunction total() { all(); a.catch() }\nexport { total as all }\n",
        ),
    ] {
        for number in 0..70 {
            let next = format!("{:02}", (number + 1) % 70);
            let own = format!("{number:02}");
            let fill = |form: &str| form.replace("{next}", &next).replace("{}", &own);
            memory = memory.add(&fill(path), SideSet::HEAD, &fill(text));
        }
    }
    memory
}

#[test]
fn the_number_of_threads_changes_no_join() {
    let memory = linked_project();
    let needs = FactSet::of(&[
        FactGroup::Imports,
        FactGroup::Links,
        FactGroup::Flow,
        FactGroup::DefUse,
    ]);
    let joined = |threads| {
        let limits = Limits {
            sample: 100,
            ..with_threads(threads)
        };
        let project = memory.read(0, needs, &limits).head;
        let work = Work::new(1 << 30, None, needs);
        let mut text = format!(
            "{:?}\n{:?}\n{:?}\n",
            project.imports(&work).unwrap(),
            project.uses(&work).unwrap(),
            project.links(&work).unwrap()
        );
        for own in kept(&project) {
            let flow = project.flow(own.row, &work).unwrap();
            let used = project.def_use(own.row, &work).unwrap();
            writeln!(text, "{flow:?}\n{used:?}").unwrap();
        }
        text
    };
    let one = joined(1);
    assert!(one.contains("Certain") && one.contains("Doubtful"));
    for threads in [2, 5, 8] {
        assert!(joined(threads) == one, "{threads} threads");
    }
}

/// A graph without a part of its function would be shorter than the truth, and say nothing of it.
#[test]
fn a_function_with_an_unread_part_has_no_graph() {
    let memory = Memory {
        is_real: true,
        ..Memory::default()
    };
    let text = "fn a() { b(); }\nfn c() { m!(d && g()); if e { f(); } }\n";
    let memory = memory.add("a.rs", SideSet::HEAD, text);
    let project = memory.read(0, FLOW, &with_threads(1)).head;
    let work = Work::new(1 << 20, None, FLOW);
    let rows: Vec<RowRef> = kept(&project).iter().map(|own| own.row).collect();
    assert_eq!(rows.len(), 2);
    project.flow(rows[0], &work).unwrap();
    assert_eq!(project.flow(rows[1], &work).err(), Some(Reason::PartUnread));
    let absent = RowRef { row: 9, ..rows[0] };
    assert_eq!(project.flow(absent, &work).err(), Some(Reason::PartUnread));
    assert_eq!(
        project.def_use(rows[0], &work).err(),
        Some(Reason::UndeclaredFact)
    );
}
