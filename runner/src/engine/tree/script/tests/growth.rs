//! Twice the input costs at most 2.2 times the work, and depth has a limit.

use super::super::super::super::answer::Reason;
use super::super::super::super::facts::SourceLanguage;
use super::try_read;

/// A text that grows by repeating: `open`, then `middle`, then `close`.
struct Growing {
    open: &'static str,
    middle: &'static str,
    close: &'static str,
}

const fn growing(open: &'static str, middle: &'static str, close: &'static str) -> Growing {
    Growing {
        open,
        middle,
        close,
    }
}

impl Growing {
    fn text(&self, times: usize) -> String {
        [
            &self.open.repeat(times),
            self.middle,
            &self.close.repeat(times),
        ]
        .concat()
    }
}

/// Forms that lie one behind the other, or that a loop reads although they look nested.
const FLAT: &[Growing] = &[
    growing("name ", "", ""),
    growing("a\n", "", ""),
    growing("a + ", "a", ""),
    growing("a.b", ".c", ""),
    growing("a ? b : ", "c", ""),
    growing("a ? (b) : ", "c", ""),
    growing("if (a) {} else ", "{}", ""),
    growing("if (a) { break } ", "", ""),
    growing("{ a = b(c); } ", "", ""),
    growing("/* a */", "", ""),
    growing("/* a ", "", ""),
    growing("/", "", ""),
    growing("a = /b", "", ""),
    growing("(/[", "", ""),
    growing("`${/[", "", ""),
    growing("a!!/", "", ""),
    growing("'", "", ""),
    growing("`", "", ""),
    growing("`${a}` + ", "b", ""),
    growing("!", "a", ""),
    growing("a!", "", ""),
    growing("a!/", "", ""),
    growing("!/", "", ""),
    growing("(", "", ""),
    growing(")", "", ""),
    growing("}", "", ""),
    growing("<", "", ""),
    growing(">", "", ""),
    growing("a = b ? (c): d => e;", "", ""),
    growing("function f(a: B<C>): D { }", "", ""),
    growing("class A extends B { c = () => 1; }", "", ""),
    growing("type A = B | C;", "", ""),
    growing("import { a } from 'b';", "", ""),
    growing("export { a };", "", ""),
    growing("@a ", "class B {}", ""),
    growing("case ", "", ""),
    growing("let a: ", "", ""),
    growing("async ", "", ""),
    growing("a < b, ", "", ""),
    growing("of /", "", ""),
    growing("case 1: { a }\n/", "", ""),
    growing("exports.a = ", "b", ""),
    growing("a << b << ", "c", ""),
    growing("a < b < ", "c", ""),
    growing("f<", "a", ""),
];

/// Forms that lie inside each other. More than 256 of them end with a reason, so they are measured
/// below that, and many times in one file.
const NESTED: &[Growing] = &[
    growing("x: ", "a", ""),
    growing("(a) => ", "b", ""),
    growing("`${", "a", "}`"),
    growing("(", "a", ")"),
    growing("[", "a", "]"),
    growing("f(", "a", ")"),
    growing("({ a: ", "b", "})"),
    growing("{", "a", "}"),
    growing("if (a) {", "b", "}"),
    growing("(() => {", "b", "})()"),
    growing("a ? ", "b", " : c"),
    growing("a ? (b): c => ", "d", " : e"),
    growing("x = function (a = ", "c", ") {}"),
    growing("[a = ", "b", "] = c"),
    growing("class A { b() {", "c", "} }"),
    growing("switch (a) { default: ", "c", "}"),
    growing("for (a of b) {", "c", "}"),
];

/// Types in brackets. Only their end counts, and the partner of the bracket gives it at once, so
/// they have no depth.
const SKIPPED: &[Growing] = &[
    growing("(a: ", "b", ") => c"),
    growing("a as { b: ", "c", "}"),
];

const MARKUP: &[Growing] = &[
    growing("<a>", "b", "</a>"),
    growing("<A b={", "c", "}/>"),
    growing("<a>{", "b", "}</a>"),
    growing("<a>(", "b", ""),
    growing("{<a>(", "b", ""),
    growing("<a ", "b", ""),
    growing("<A<", "b", ""),
];

fn steps(text: &str) -> (u64, u64) {
    let read = try_read(SourceLanguage::Script, text.as_bytes());
    read.unwrap_or_else(|reason| panic!("{reason:?}: {text:.60}"))
        .steps
}

fn is_linear(small: u64, large: u64) -> bool {
    large * 10 <= small * 22
}

/// Compares the work for a text and for one of twice its size.
fn assert_linear(once: &str, twice: &str) {
    let (small, large) = (steps(once), steps(twice));
    assert!(
        is_linear(small.0, large.0),
        "lexer {small:?} {large:?}: {once:.60}"
    );
    assert!(
        is_linear(small.1, large.1),
        "tree {small:?} {large:?}: {once:.60}"
    );
}

#[test]
fn flat_forms_cost_twice_the_work() {
    for form in FLAT {
        assert_linear(&form.text(5_000), &form.text(10_000));
    }
}

#[test]
fn nested_forms_cost_twice_the_work() {
    for form in NESTED.iter().chain(SKIPPED).chain(MARKUP) {
        // Deeper by a factor of two, and then more often by the same.
        assert_linear(&form.text(30), &form.text(60));
        let line = format!("{};\n", form.text(40));
        assert_linear(&line.repeat(50), &line.repeat(100));
    }
}

#[test]
fn a_very_long_line_and_a_name_used_often_cost_no_more() {
    let line = |times: usize| format!("x = [{}];", "'a', b, 12, ".repeat(times));
    assert_linear(&line(20_000), &line(40_000));
    let names = |times: usize| "total = total + total;\n".repeat(times);
    assert_linear(&names(33_334), &names(66_668));
    let long = |length: usize| "a".repeat(length);
    assert_linear(&long(100_000), &long(200_000));
}

#[test]
fn deep_nesting_stops_with_a_reason() {
    for form in NESTED {
        let text = form.text(5_000);
        let read = try_read(SourceLanguage::TypeScript, text.as_bytes());
        assert_eq!(
            read.map(|read| read.gaps()),
            Err(Reason::TooDeep),
            "{}",
            form.open
        );
    }
}

/// The nodes of a test move when its `?` comes. So a test inside a test inside a test costs more
/// with each level, and far beyond real code that ends with a reason too.
#[test]
fn tests_inside_tests_end_with_a_tree_or_a_reason() {
    let form = growing("(", "a", " ? b : c)");
    let read = |times: usize| {
        let text = form.text(times);
        try_read(SourceLanguage::TypeScript, text.as_bytes()).map(|read| read.gaps())
    };
    assert_eq!(read(25), Ok(0));
    assert_eq!(read(200), Err(Reason::OutOfFuel));
}
