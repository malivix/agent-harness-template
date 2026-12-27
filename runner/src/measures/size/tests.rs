//! What the planted faults of `fixtures/measures/size/` do not show.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::files::old_files;
use super::weight;
use crate::engine::answer::Reason;
use crate::engine::facts::{
    ByteOrigin, Change, FileId, FileLook, PathClass, SideSet, SourceFile, SourceLanguage, SourceSet,
};
use crate::fixture::Random;
use crate::measures::shape::tests::{change, judged, told};

/// A made type: its text, and its weight at `depth` by the definition.
fn made(random: &mut Random, deepest: u32, depth: u64) -> (String, u64) {
    let count = random.below(3) + 1;
    let inside: Vec<_> = if deepest == 0 {
        Vec::new()
    } else {
        (0..count)
            .map(|_| made(random, deepest - 1, depth + 1))
            .collect()
    };
    let sum: u64 = inside.iter().map(|(_, weight)| weight).sum();
    let texts = || inside.iter().map(|(text, _)| text.as_str());
    let list = texts().collect::<Vec<_>>().join(", ");
    match random.below(6) {
        0 if deepest > 0 => (format!("Map<{list}>"), depth + sum),
        1 if deepest > 0 => (format!("[{list}]"), sum),
        2 if deepest > 0 => (format!("readonly (a: {list}) => Out"), sum + depth),
        3 if deepest > 0 => {
            // Only the largest part counts, and a name in a part is no type.
            let largest = inside.iter().map(|(_, weight)| *weight).max();
            let parts = texts().collect::<Vec<_>>().join("; part?: ");
            (format!("{{ part?: {parts} }}"), largest.unwrap())
        }
        4 => ("'a text, < not a type'".to_owned(), depth),
        5 => ("std.io.Result".to_owned(), depth),
        _ => ("Key".to_owned(), depth),
    }
}

#[test]
fn a_weight_is_the_sum_of_the_depths() {
    let mut random = Random::new(32);
    let mut largest = 0;
    for _ in 0..2_000 {
        let (text, expected) = made(&mut random, 4, 1);
        assert_eq!(
            weight(&text, SourceLanguage::TypeScript),
            expected,
            "{text}"
        );
        largest = largest.max(expected);
    }
    assert!(largest > 60, "{largest}");
    for (text, expected) in [
        ("&'a mut dyn Fn(&'a str) -> std :: io :: Result<()>", 4),
        ("(bool, Vec<u8>)", 7),
        ("Check { path: PathBuf, all: Vec<u8> }", 6),
        // An attribute is no part of the type, whatever its texts hold.
        (
            "Run { #[arg(long, value = \"a]\", all = [b, c])] path: PathBuf, # [arg(d)] all: u8 }",
            3,
        ),
    ] {
        assert_eq!(weight(text, SourceLanguage::Rust), expected, "{text}");
    }
    assert_eq!(weight("dict[str, 'Key'] | None", SourceLanguage::Python), 6);
    let escaped = "'it\\'s' | Map<Key, Key>";
    assert_eq!(weight(escaped, SourceLanguage::TypeScript), 6);
}

/// Go writes `name type` with nothing between the two, and a line end between the parts is lost.
#[test]
fn the_names_in_a_go_type_are_no_types() {
    for (text, expected) in [
        ("map[string][]*pkg.Key", 4),
        (
            "func(ctx context.Context, name string) (n int, err error)",
            9,
        ),
        ("func(context.Context, string) (int, error)", 9),
        ("struct {A int `json:\"a\"` B, C *pkg.Key D []string}", 3),
        ("struct {In map[string][]Key Out chan int}", 8),
        (
            "interface {Get(k string) (string, error) Set(k string) error}",
            10,
        ),
        ("func(int, chan string) error", 8),
    ] {
        assert_eq!(weight(text, SourceLanguage::Go), expected, "{text}");
    }
}

/// Quotes only delay a type in Python, so to remove them changes nothing.
#[test]
fn a_quoted_type_weighs_as_much_as_a_bare_one() {
    let row = "written-type-complexity";
    let list = "dict[str, list[dict[str, tuple[int, set[int]]]]]";
    let of = |written: &str| format!("def run(a: {written}): pass\n");
    let (quoted, bare) = (of(&format!("\"{list}\"")), of(list));
    assert_eq!(change(row, "a.py", &quoted, &bare), ["run 32 -> 32"]);
    // What `Annotated` adds is no type, whatever it holds.
    for (text, expected) in [
        (
            "Annotated[dict[str, int], Query(title=\"a ] b\", all=[1, 2])] | None",
            10,
        ),
        ("Annotated[Key, 1", 3),
        ("typing.Literal[\"a b\", 'c']", 5),
    ] {
        assert_eq!(weight(text, SourceLanguage::Python), expected, "{text}");
    }
}

/// Brackets without a partner, quotes without an end and letters of more than one byte.
#[test]
fn a_broken_type_has_a_weight_and_no_panic() {
    let signs: Vec<char> = "<>[](){}'\"`-=:?.é日 ab;,".chars().collect();
    let mut random = Random::new(33);
    for _ in 0..20_000 {
        let length = random.below(12);
        let text: String = (0..length).filter_map(|_| random.pick(&signs)).collect();
        for language in [
            SourceLanguage::Rust,
            SourceLanguage::Script,
            SourceLanguage::Go,
            SourceLanguage::Python,
        ] {
            assert!(weight(&text, language) <= 200, "{text}");
        }
    }
}

const LENGTH: &str = "function-length";

#[test]
fn only_whole_lines_that_pass_on_an_error_are_left_out() {
    let go = |body: &str| format!("package a\nfunc run() error {{\n{body}}}\n");
    let python = |body: &str| format!("def run():\n{body}");
    let script = |body: &str| format!("function run() {{\n{body}}}\n");
    for (path, base, now, expected) in [
        (
            "a.go",
            go("a()\n"),
            go("a()\nif err != nil {\n\n // why\n return err\n}\n"),
            "run 3 -> 3",
        ),
        // The line does the work.
        (
            "a.go",
            go("a()\n"),
            go("if err := a(); err != nil {\n return err\n}\n"),
            "run 3 -> 3",
        ),
        // Another statement stands on the same line.
        (
            "a.go",
            go("a()\n"),
            go("a(); if err != nil {\n return err }; b()\n"),
            "run 3 -> 4",
        ),
        (
            "a.py",
            python("    a()\n"),
            python(
                "    try:\n        a()\n    except B as e:\n        raise C(\n            e,\n        )\n",
            ),
            "run 2 -> 3",
        ),
        (
            "a.ts",
            script("a()\n"),
            script("try {\na()\n} catch (e) {\nthrow e\n}\n"),
            "run 3 -> 5",
        ),
        (
            "a.ts",
            script("a()\n"),
            script("try {\na()\n}\ncatch (e) {\nthrow e\n}\n"),
            "run 3 -> 5",
        ),
        // Each line of a template is one.
        (
            "a.ts",
            script("a()\n"),
            script("a(`b\n\nc\n${d}\ne\n`)\n"),
            "run 3 -> 8",
        ),
    ] {
        assert_eq!(change(LENGTH, path, &base, &now), [expected], "{now}");
    }
}

#[test]
fn a_test_and_a_receiver_give_no_arguments() {
    let row = "arguments-and-flags";
    let list = "a, b, c, d, e, f";
    let of = |path: &str, text: String| told(&judged(row, &[(path, &text)], Some(&[])));
    assert_eq!(
        of("test_a.py", format!("def test_a({list}): pass\n")),
        ["not here"]
    );
    assert_eq!(
        of("a.py", format!("def a({list}): pass\n")),
        ["a new -> 6!"]
    );
    let method = format!(
        "class A:\n    @classmethod\n    def a(cls, {}): pass\n",
        &list[3..]
    );
    assert_eq!(of("a.py", method), ["a new -> 5"]);
    assert_eq!(
        of("a.ts", "class A { a(this: A, b: B) {} }\n".to_owned()),
        ["a new -> 1"]
    );
    assert_eq!(
        of("a.ts", "interface A { a(b: B): C }\n".to_owned()),
        ["not here"]
    );
}

#[test]
fn a_file_is_compared_with_its_old_name() {
    let row = "file-length";
    let lines = |count: usize| "work()\n".repeat(count);
    let long = lines(501);
    // Git reports a rename only for equal or similar text, and the case only for equal one.
    let renamed = judged(row, &[("b.py", &long)], Some(&[("a.py", &long)]));
    assert_eq!(told(&renamed), ["unchanged"]);
    assert_eq!(
        change(row, "a.py", &lines(501), &lines(900)),
        ["file 501 -> 900"]
    );
    assert_eq!(
        change(row, "a.py", &lines(500), &long),
        ["file 500 -> 501!"]
    );
    let new = judged(row, &[("a.py", &long)], Some(&[]));
    assert_eq!(told(&new), ["file new -> 501!"]);
    assert_eq!(told(&judged(row, &[("a.py", &long)], None)), ["unknown"]);
}

/// Two merge bases can have two old versions of one file.
#[test]
fn each_merge_base_has_its_own_old_file() {
    let path: Arc<Path> = Arc::from(Path::new("a.py"));
    let sides = [SideSet::HEAD, SideSet::base(0), SideSet::base(1)];
    let file = |side| SourceFile {
        path: Arc::clone(&path),
        language: Some(SourceLanguage::Python),
        class: PathClass::Product,
        new_class: None,
        hidden: false,
        side,
        origin: ByteOrigin::Disk,
        size: 0,
        look: FileLook::Unknown,
    };
    let set = SourceSet {
        root: PathBuf::new(),
        files: sides.into_iter().map(file).collect(),
        gaps: Vec::new(),
        modules: Vec::new(),
        change: Change {
            head: None,
            bases: Err(Reason::NoMergeBase),
            files: Vec::new(),
            commits: Vec::new(),
        },
    };
    let old = |at| old_files(&set, at).get(&*path).copied();
    assert_eq!([old(0), old(1)], [Some(FileId(1)), Some(FileId(2))]);
}

#[test]
fn a_part_that_nobody_read_leaves_a_file_open() {
    let bad = "x = 1\n".repeat(499) + "y = = 1\n";
    let got = change("file-length", "a.py", "x = 1\n", &bad);
    assert_eq!(got, ["file 1 -> at least 500?"]);
}

#[test]
fn a_file_that_was_not_read_at_the_base_is_not_new() {
    let base = "#".repeat(9 << 20);
    let got = change("file-length", "a.py", &base, &"x = 1\n".repeat(501));
    assert_eq!(got, ["file unknown -> 501?"]);
}
