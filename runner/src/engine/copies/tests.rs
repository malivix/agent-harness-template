//! The search against a slow one that shares no code with it, and its limits.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::super::answer::LineRange;
use super::*;
use crate::engine::facts::{
    ByteOrigin, Change, FactSet, FileLook, FileRecord, PathClass, SideSet, SourceFile,
    SourceLanguage, Tokens,
};
use crate::engine::project::copy_windows::copy_marks;
use crate::engine::project::token_facts::TokenFacts;
use crate::engine::{Fuel, NameTable, ProjectParts, ProjectSettings, tokens};
use crate::fixture::Random;

const LEAST: usize = CopyIndex::MIN_TOKENS as usize;

/// Files in memory.
#[derive(Debug)]
struct Texts(Vec<String>);

impl ByteSource for Texts {
    fn read(&self, file: &SourceFile, into: &mut Vec<u8>) -> Result<(), Reason> {
        let number: usize = file
            .path
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap()
            .parse()
            .unwrap();
        into.clear();
        into.extend(self.0[number].bytes());
        Ok(())
    }
}

/// A project of the texts, each a file of its own.
fn project(language: SourceLanguage, texts: &Texts) -> Project {
    let mut files = Vec::new();
    let mut records = Vec::new();
    for (number, text) in (0..).zip(&texts.0) {
        files.push(SourceFile {
            path: Arc::from(Path::new(&format!("{number}.x"))),
            language: Some(language),
            class: PathClass::Product,
            new_class: None,
            hidden: false,
            side: SideSet::HEAD,
            origin: ByteOrigin::Disk,
            size: text.len() as u64,
            look: FileLook::Unknown,
        });
        let mut read = Tokens::default();
        let mut fuel = Fuel::for_text(text.len());
        tokens(language, text.as_bytes(), &mut fuel, &mut read).unwrap();
        let facts = TokenFacts::new(text.as_bytes(), &read);
        let mut record = FileRecord::empty(FileId(number), language);
        record.tokens = u32::try_from(facts.number.len()).unwrap();
        record.copy_marks = copy_marks(&facts).into();
        records.push(Arc::new(record));
    }
    let parts = ProjectParts {
        sources: Arc::new(SourceSet {
            root: PathBuf::new(),
            files,
            gaps: Vec::new(),
            modules: Vec::new(),
            change: Change {
                head: None,
                bases: Ok(Vec::new()),
                files: Vec::new(),
                commits: Vec::new(),
            },
        }),
        records,
        names: Arc::new(NameTable::default()),
        kept: Vec::new(),
        pairs: Vec::new(),
        settings: ProjectSettings {
            packages: Vec::new(),
            aliases: Vec::new(),
            source_folders: Vec::new(),
            gaps: Vec::new(),
        },
    };
    Project::new(parts, 40)
}

/// Unlimited work.
fn free() -> Work {
    Work::new(u64::MAX, None, FactSet::default())
}

/// What a token of the test language counts as. The names and values differ in the text.
fn kind(word: &str) -> &str {
    match word.as_bytes()[0] {
        b'n' => "name",
        b'0'..=b'9' => "value",
        _ => word,
    }
}

/// A block as positions: the file and place here, the file and place there, and its length.
type Block = ((usize, usize), (usize, usize), usize);

/// Adds the longest runs of 60 and more equal tokens from `start` on, without a shift.
fn add_runs(files: &[Vec<&str>], start: [(usize, usize); 2], into: &mut BTreeSet<Block>) {
    let [(one, a), (two, b)] = start;
    let mut length = 0;
    for step in 0.. {
        let pair = (files[one].get(a + step), files[two].get(b + step));
        if pair.0.is_some() && pair.0 == pair.1 {
            length += 1;
            continue;
        }
        if length >= LEAST {
            let first = step - length;
            into.insert(((one, a + first), (two, b + first), length));
        }
        length = 0;
        if pair.0.is_none() || pair.1.is_none() {
            break;
        }
    }
}

fn search(index: &CopyIndex, file: u32, texts: &Texts, work: &Work) -> Result<FoundCopies, Reason> {
    let found = index.search(&[FileId(file)], texts, work);
    found.map(|mut found| found.pop().unwrap())
}

/// All longest runs, by comparing every two places.
fn slow(files: &[Vec<&str>]) -> BTreeSet<Block> {
    let mut found = BTreeSet::new();
    for (one, here) in files.iter().enumerate() {
        for (two, there) in files.iter().enumerate() {
            // The diagonal of a file with itself is no copy.
            let from = usize::from(one == two);
            for b in from..there.len() {
                add_runs(files, [(one, 0), (two, b)], &mut found);
            }
            for a in 1..here.len() {
                add_runs(files, [(one, a), (two, 0)], &mut found);
            }
        }
    }
    found
}

fn holds(big: &Block, small: &Block) -> bool {
    let inside = |own: (usize, usize), its: (usize, usize)| {
        own.0 == its.0 && own.1 <= its.1 && its.1 + small.2 <= own.1 + big.2
    };
    big != small && inside(big.0, small.0) && inside(big.1, small.1)
}

/// The whole block repeats itself within 30 tokens.
fn is_table(files: &[Vec<&str>], block: &Block) -> bool {
    let ((file, start), _, length) = *block;
    let text = &files[file][start..start + length];
    (1..=30).any(|period| text[period..] == text[..length - period])
}

/// A window of the block stands at more places than a search compares.
fn is_crowded(files: &[Vec<&str>], block: &Block) -> bool {
    let ((file, start), _, length) = *block;
    let mut own = files[file][start..start + length].windows(30);
    own.any(|window| {
        let places = files.iter().flat_map(|text| text.windows(30));
        places.filter(|&other| other == window).count() > Places::MOST
    })
}

/// Pieces that come again, some of them tables, with other tokens between them.
fn made_files(random: &mut Random) -> Vec<String> {
    let words = [
        "n", "7", "+", "-", ",", "(", ")", ";", "if", "let", "=", ".",
    ];
    let piece = |numbers: &mut Random| -> Vec<&str> {
        let few = 1 + numbers.below(12) as usize;
        let length = 1 + numbers.below(90) as usize;
        let one: Vec<&str> = (0..length)
            .map(|_| *numbers.pick(&words[..few]).unwrap())
            .collect();
        if numbers.below(3) > 0 {
            return one;
        }
        let period = length.min(1 + numbers.below(35) as usize);
        one[..period]
            .iter()
            .copied()
            .cycle()
            .take(20 + numbers.below(120) as usize)
            .collect()
    };
    let pieces: Vec<Vec<&str>> = (0..6).map(|_| piece(random)).collect();
    let file = |numbers: &mut Random| {
        let mut all: Vec<&str> = Vec::new();
        for _ in 0..numbers.below(6) {
            all.extend(numbers.pick(&pieces).unwrap());
            for _ in 0..numbers.below(3) {
                all.push(numbers.pick(&words).unwrap());
            }
        }
        let mut text = String::new();
        for word in all {
            let own = numbers.below(9);
            match word {
                "n" | "7" => text.extend([word, &own.to_string()]),
                other => text += other,
            }
            text += if own == 0 { "\n" } else { " " };
        }
        text
    };
    (0..3).map(|_| file(random)).collect()
}

#[test]
fn it_finds_what_a_comparison_of_every_two_places_finds() {
    let mut random = Random::new(23);
    let (mut blocks, mut tables) = (0, 0);
    for round in 0..200 {
        let texts = Texts(made_files(&mut random));
        let files: Vec<Vec<&str>> = texts
            .0
            .iter()
            .map(|text| text.split_whitespace().map(kind).collect())
            .collect();
        let project = project(SourceLanguage::Rust, &texts);
        let index = copy_index(&project, &free()).unwrap();
        let files_of_all = [FileId(2), FileId(0), FileId(1)];
        let together = index.search(&files_of_all, &texts, &free()).unwrap();
        let alone = [2, 0, 1].map(|number| search(&index, number, &texts, &free()).unwrap());
        assert_eq!(together, alone, "round {round}");
        let mut found: BTreeSet<Block> = BTreeSet::new();
        for number in 0..3 {
            for block in search(&index, number, &texts, &free()).unwrap().blocks {
                let place = |span: CopySpan| (span.file.index(), span.token as usize);
                let new = (place(block.here), place(block.there), block.tokens as usize);
                assert!(found.insert(new), "round {round}: {block:?} comes twice");
            }
        }
        let all = slow(&files);
        let wrong: Vec<_> = found.difference(&all).collect();
        assert_eq!(wrong, Vec::<&Block>::new(), "round {round}: {texts:?}");
        let is_wanted = |block: &&Block| {
            !is_table(&files, block) && !all.iter().any(|other| holds(other, block))
        };
        let wanted: BTreeSet<Block> = all.iter().filter(is_wanted).copied().collect();
        let missing: Vec<_> = wanted
            .difference(&found)
            .filter(|block| !is_crowded(&files, block))
            .collect();
        assert_eq!(missing, Vec::<&Block>::new(), "round {round}: {texts:?}");
        for extra in found.difference(&wanted) {
            assert!(
                is_table(&files, extra),
                "round {round}: {extra:?} is a shifted copy"
            );
        }
        for table in &all {
            // The windows of a table that only repeats itself can share one mark.
            if table.0.0 == table.1.0 && table.0.1.abs_diff(table.1.1) <= 30 {
                continue;
            }
            let touched = |block: &Block| {
                block.0.0 == table.0.0
                    && block.0.1 < table.0.1 + table.2
                    && table.0.1 < block.0.1 + block.2
            };
            assert!(
                found.iter().any(touched),
                "round {round}: nothing over {table:?}"
            );
        }
        blocks += wanted.len();
        tables += all.len() - wanted.len();
    }
    assert!(
        blocks > 200 && tables > 200,
        "{blocks} blocks and {tables} others"
    );
}

/// The blocks of each file and the steps for the index and all searches.
fn found_with(texts: &Texts, steps: u64) -> (Vec<Vec<CopyBlock>>, u64) {
    let project = project(SourceLanguage::Rust, texts);
    let work = Work::new(steps, None, FactSet::default());
    let index = copy_index(&project, &work).unwrap();
    let files: Vec<FileId> = project.records().iter().map(|record| record.file).collect();
    let found = index.search(&files, texts, &work).unwrap();
    (
        found.into_iter().map(|own| own.blocks).collect(),
        work.spent(),
    )
}

/// A function of about 100 tokens that is no table.
fn long_function(name: &str) -> String {
    let steps = [
        "a + 1", "b(2)", "c.d", "[e, 3]", "!f", "g * h", "i as u8", "&j", "(k, 4)", "l?",
    ];
    let lines = steps.map(|step| format!("    let {name} = {step};\n"));
    let end =
        "    if a < b { return c; }\n    while d { e -= 1; }\n    match f { 1 => g, _ => h }\n";
    format!("fn {name}() {{\n{}{end}}}\n", lines.concat())
}

#[test]
fn text_that_repeats_itself_takes_linear_work() {
    let table = |items: usize| format!("const A: [u8; 9] = [{}];", "1, ".repeat(items));
    let calls = |items: usize| format!("fn f() {{ {} }}", "g(a, 1); ".repeat(items));
    let functions = |items: usize| long_function("one").repeat(items / 40);
    let makers: [&dyn Fn(usize) -> String; 3] = [&table, &calls, &functions];
    for (kind, maker) in makers.iter().enumerate() {
        let steps = |items: usize, files: usize| {
            let texts = Texts(vec![maker(items); files]);
            let project = project(SourceLanguage::Rust, &texts);
            let tokens: u32 = project.records().iter().map(|record| record.tokens).sum();
            // What a project of this size gives to one unit.
            let (blocks, spent) = found_with(&texts, u64::from(tokens) * 40 + 100_000);
            for own in blocks {
                assert!((1..80).contains(&own.len()), "{kind}: {} blocks", own.len());
            }
            spent
        };
        for files in [1, 2] {
            let (once, twice) = (steps(10_000, files), steps(20_000, files));
            assert!(twice * 10 <= once * 22, "{kind}: {once} and {twice} steps");
        }
    }
}

#[test]
fn a_renamed_block_names_its_lines_on_both_sides() {
    let texts = Texts(vec![
        format!("fn keep() {{}}\n\n{}", long_function("one")),
        format!("// A comment.\n{}", long_function("other_name")),
        "fn alone() { 1 + 2 }".to_owned(),
    ]);
    let (blocks, _) = found_with(&texts, 1 << 20);
    let [first, second, third] = blocks.try_into().unwrap();
    assert_eq!((first.len(), second.len(), third.len()), (1, 1, 0));
    let (here, there) = (first[0].here, first[0].there);
    assert_eq!((here.file, there.file), (FileId(0), FileId(1)));
    assert_eq!(here.lines, LineRange { first: 3, last: 17 });
    assert_eq!(there.lines, LineRange { first: 2, last: 16 });
    assert_eq!((here.token, there.token), (6, 0));
    assert_eq!((second[0].here, second[0].there), (there, here));
}

/// The end of a line is a token in Python, and nobody wrote it. A text can have several lines.
#[test]
fn a_python_block_counts_only_written_tokens() {
    let body = "    if a.b(1):\n        c = [d, 2]\n    e += f\n    g(h, '''x\ny''')\n".repeat(3);
    let texts = Texts(vec![
        format!("def one(a):\n{body}"),
        format!("import x\n\ndef two(z):\n{}", body.replace("    ", "  ")),
    ]);
    let project = project(SourceLanguage::Python, &texts);
    let index = copy_index(&project, &free()).unwrap();
    let blocks = search(&index, 0, &texts, &free()).unwrap().blocks;
    let across: Vec<_> = blocks
        .iter()
        .filter(|block| block.there.file == FileId(1))
        .collect();
    assert_eq!(across.len(), 1);
    assert_eq!(across[0].here.lines, LineRange { first: 1, last: 16 });
    assert_eq!(across[0].there.lines, LineRange { first: 3, last: 18 });
    assert_eq!(across[0].tokens, 6 + 3 * 24);
}

/// Eight pieces of 56 tokens stand in 100 files, and what stands between them differs each time.
/// A random hash can pick no window of one piece, but not of all.
#[test]
fn a_window_at_too_many_places_is_a_doubt_and_no_pass() {
    let words = [
        "n", "7", "+", "-", ",", "(", ")", ";", "if", "let", "=", ".",
    ];
    let mut random = Random::new(5);
    let mut piece = || {
        (0..56)
            .map(|_| *random.pick(&words).unwrap())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let pieces: Vec<String> = (0..8).map(|_| piece()).collect();
    let ends = ["*", "/", "%", "&", "|", "^", "<", ">", "!", "?"];
    let file = |at: usize| pieces.join(&format!("\n{} {}\n", ends[at / 10], ends[at % 10]));
    let texts = Texts((0..100).map(file).collect());
    let project = project(SourceLanguage::Rust, &texts);
    let index = copy_index(&project, &free()).unwrap();
    let found = search(&index, 50, &texts, &free()).unwrap();
    assert_eq!(found.blocks, []);
    assert_ne!(found.doubtful, Vec::<LineRange>::new());
}

#[test]
fn what_cannot_be_compared_is_an_error() {
    let text = long_function("one");
    let mut texts = Texts(vec![text.clone(), text.clone(), text]);
    let project = project(SourceLanguage::Rust, &texts);
    let index = copy_index(&project, &free()).unwrap();
    let search = |file, bytes: &Texts, work: &Work| search(&index, file, bytes, work);
    assert_eq!(search(3, &texts, &free()), Err(Reason::PartUnread));
    let few = Work::new(50, None, FactSet::default());
    assert_eq!(search(0, &texts, &few), Err(Reason::WorkLimit));
    assert_eq!(copy_index(&project, &few).unwrap_err(), Reason::WorkLimit);
    texts.0[0] = format!("use a;\n{}", texts.0[0]);
    assert_eq!(search(0, &texts, &free()), Err(Reason::ChangedMeanwhile));
}

/// A mark that depends on the run would give other copies each time. The numbers are those of the
/// first run.
#[test]
fn the_marks_are_the_same_in_each_run() {
    let texts = Texts(vec![long_function("one")]);
    let project = project(SourceLanguage::Rust, &texts);
    let marks = project.records()[0].copy_marks.iter();
    let marks: Vec<(u64, u32)> = marks.map(|mark| (mark.hash, mark.token)).collect();
    assert_eq!(
        marks[..2],
        [
            (552_950_297_987_601_393, 12),
            (1_214_972_859_361_588_968, 42)
        ]
    );
}

/// The copy in the files beside it does not say that no other place has one.
#[test]
fn a_crowded_window_inside_of_a_block_stays_a_doubt() {
    let texts = Texts(vec![long_function("one"); 100]);
    let project = project(SourceLanguage::Rust, &texts);
    let index = copy_index(&project, &free()).unwrap();
    let found = search(&index, 50, &texts, &free()).unwrap();
    assert_eq!(found.blocks.len(), Places::MOST - 1);
    assert_ne!(found.doubtful, Vec::<LineRange>::new());
}

/// A change of many files reads a partner that all of them share only once.
#[test]
fn a_shared_partner_is_read_once() {
    let texts = Texts(vec![long_function("one"); 20]);
    let project = project(SourceLanguage::Rust, &texts);
    let index = copy_index(&project, &free()).unwrap();
    let read = |files: &[FileId]| {
        let counted = Counted(&texts, AtomicUsize::new(0));
        index.search(files, &counted, &free()).unwrap();
        counted.1.into_inner()
    };
    assert_eq!(read(&[FileId(0)]), 20);
    assert_eq!(read(&[0, 1, 2, 3, 4].map(FileId)), 20);
}

/// Counts what is read.
#[derive(Debug)]
struct Counted<'a>(&'a Texts, AtomicUsize);

impl ByteSource for Counted<'_> {
    fn read(&self, file: &SourceFile, into: &mut Vec<u8>) -> Result<(), Reason> {
        self.1.fetch_add(1, Ordering::Relaxed);
        self.0.read(file, into)
    }
}

/// The threads share the steps, so more of them find neither more nor less.
#[test]
fn the_number_of_threads_changes_neither_the_blocks_nor_the_limit() {
    let own = |number: usize| {
        let shared = long_function(&format!("shared{}", number % 7));
        format!("{shared}fn own() {{ {} }}\n", "f(); ".repeat(number))
    };
    let texts = Texts((0..150).map(own).collect());
    let found = |threads: usize, steps: u64| {
        let project = project(SourceLanguage::Rust, &texts).on(threads);
        let index = copy_index(&project, &free()).unwrap();
        // Half of the files are only partners.
        let files: Vec<FileId> = (0..75).map(FileId).collect();
        let work = Work::new(steps, None, FactSet::default());
        (index.search(&files, &texts, &work), work.spent())
    };
    let (alone, steps) = found(1, u64::MAX);
    assert!(
        alone
            .as_ref()
            .unwrap()
            .iter()
            .any(|one| !one.blocks.is_empty())
    );
    for threads in [1, 2, 8] {
        assert_eq!(found(threads, steps), (alone.clone(), steps));
        assert_eq!(found(threads, steps - 1).0, Err(Reason::WorkLimit));
    }
}
