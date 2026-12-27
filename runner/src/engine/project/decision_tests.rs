//! The decisions of functions, with the readers of all languages.

use std::path::Path;
use std::sync::Arc;

use super::super::facts::{
    ByteOrigin, Counts, FileId, FileLook, FileText, PathClass, SideSet, SourceFile, SourceLanguage,
    Tokens, Tree,
};
use super::super::{Fuel, NameTable, record, tokens, tree};

/// The counts of the first function of `text`.
fn counts(path: &str, text: &str) -> Counts {
    let language = SourceLanguage::of(Path::new(path)).unwrap();
    let (mut read, mut made, mut fuel) = (Tokens::default(), Tree::default(), Fuel::new(10_000));
    tokens(language, text.as_bytes(), &mut fuel, &mut read).unwrap();
    tree(language, text.as_bytes(), &read, &mut fuel, &mut made).unwrap();
    assert!(made.gaps.is_empty(), "{text}");
    let file = SourceFile {
        path: Arc::from(Path::new(path)),
        language: Some(language),
        class: PathClass::Product,
        new_class: None,
        hidden: false,
        side: SideSet::HEAD,
        origin: ByteOrigin::Disk,
        size: 1,
        look: FileLook::Unknown,
    };
    let file = FileText {
        id: FileId(0),
        file: &file,
        language,
        text: text.as_bytes(),
        tokens: &read,
        tree: &made,
    };
    let record = record(&file, &mut NameTable::default(), &[]).unwrap();
    record.functions[0].counts
}

#[test]
fn a_switch_that_covers_every_value_has_one_decision_less() {
    for (path, text, cyclomatic) in [
        ("a.rs", "fn f() { }", 1),
        ("a.rs", "fn f() { match a { B => 1, C => 2, D => 3 } }", 3),
        ("a.rs", "fn f() { match a { B => 1, C => 2, _ => 3 } }", 3),
        ("a.rs", "fn f() { match a { b if c => 1, d => 2 } }", 2),
        ("a.rs", "fn f() { match a { _ => 1 } }", 1),
        ("a.rs", "fn f() { match a { } }", 1),
        (
            "a.rs",
            "fn f() { match a { B => match c { _ => 1 }, C => 2 } }",
            2,
        ),
        (
            "a.go",
            "package a\nfunc f() { select { case <-b: case <-c: } }",
            2,
        ),
        (
            "a.go",
            "package a\nfunc f() { select { case <-b: default: } }",
            2,
        ),
        (
            "a.go",
            "package a\nfunc f() { switch a { case 1: case 2: } }",
            3,
        ),
        (
            "a.go",
            "package a\nfunc f() { switch a { case 1: default: } }",
            2,
        ),
        (
            "a.ts",
            "function f() { switch (a) { case 1: b(); case 2: c(); } }",
            3,
        ),
        (
            "a.py",
            "def f():\n  match a:\n    case 1: pass\n    case _: pass\n",
            2,
        ),
    ] {
        assert_eq!(counts(path, text).cyclomatic(), cyclomatic, "{text}");
    }
}

#[test]
fn a_loop_without_a_condition_is_no_decision() {
    for (path, text, cyclomatic) in [
        ("a.rs", "fn f() { loop { a(); } }", 1),
        ("a.rs", "fn f() { while b && c { a(); } }", 3),
        ("a.go", "package a\nfunc f() { for { a() } }", 1),
        ("a.go", "package a\nfunc f() { for b { a() } }", 2),
        ("a.ts", "function f() { for (;;) { a(); } }", 1),
        ("a.py", "def f():\n  for a in b: c()\n", 2),
    ] {
        assert_eq!(counts(path, text).cyclomatic(), cyclomatic, "{text}");
    }
}
