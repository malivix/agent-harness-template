//! Exits that no word in the text shows.

use super::super::super::answer::Reason;
use super::super::super::facts::{FactSet, SourceLanguage};
use super::super::super::{Work, flow};
use super::source::functions;

/// How many blocks a hidden exit can leave.
fn count(language: SourceLanguage, text: &str) -> usize {
    let function = functions(language, text).swap_remove(0);
    let work = Work::new(1_000_000, None, FactSet::default());
    let graph = flow(&function, &work).unwrap();
    graph.hidden_exits(&function, &work).unwrap().iter().count()
}

#[test]
fn a_block_that_only_moves_values_has_none() {
    for (language, text) in [
        (
            SourceLanguage::Rust,
            "fn f(a: bool) -> u8 { let b = a; if b { return 1; } 2 }",
        ),
        (
            SourceLanguage::Python,
            "def f(a):\n    b = a\n    if b:\n        return 1\n    return 2\n",
        ),
        (
            SourceLanguage::Go,
            "func f(a bool) int {\n\tb := a\n\tif b {\n\t\treturn 1\n\t}\n\treturn 2\n}\n",
        ),
        (
            SourceLanguage::JavaScript,
            "function f(a) { const b = a; if (b) { return 1; } return 2; }",
        ),
    ] {
        assert_eq!(count(language, text), 0, "{text}");
    }
}

#[test]
fn what_can_panic_or_throw_has_one() {
    for (language, value) in [
        (SourceLanguage::Rust, "g()"),
        (SourceLanguage::Rust, "a[0]"),
        (SourceLanguage::Rust, "a + 1"),
        (SourceLanguage::Rust, "a.b"),
        (SourceLanguage::Rust, "panic!()"),
        (SourceLanguage::JavaScript, "a.b"),
        (SourceLanguage::JavaScript, "new a"),
        (SourceLanguage::JavaScript, "`${a}`"),
        (SourceLanguage::JavaScript, "await a"),
    ] {
        let open = if language == SourceLanguage::Rust {
            "fn f(a: A)"
        } else {
            "async function f(a)"
        };
        let text = format!("{open} {{ {value}; }}");
        assert_eq!(count(language, &text), 1, "{text}");
    }
    for value in [
        "g()", "a[0]", "a + 1", "a.b", "yield a", "yield", "assert a",
    ] {
        let text = format!("def f(a):\n    {value}\n");
        assert_eq!(count(SourceLanguage::Python, &text), 1, "{text}");
    }
    for value in ["g()", "b = a[0]", "b = a / c", "b = *a"] {
        let text = format!("func f(a A) {{\n\t{value}\n}}\n");
        assert_eq!(count(SourceLanguage::Go, &text), 1, "{text}");
    }
}

#[test]
fn the_graph_of_another_function_is_refused() {
    let found = functions(
        SourceLanguage::Rust,
        "fn f() { a(); } fn g() { if b { c(); } }",
    );
    let work = Work::new(1_000_000, None, FactSet::default());
    let other = flow(&found[1], &work).unwrap();
    assert_eq!(
        other.hidden_exits(&found[0], &work).err(),
        Some(Reason::UnknownForm)
    );
}
