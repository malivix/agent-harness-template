//! Code that is damaged, deep or repeated.

use super::super::super::super::answer::Reason;
use super::super::super::super::facts::{NodeKind, Tree};
use super::super::words;
use super::{Parsed, lex, parse, try_parse};
use crate::fixture::Random;

fn damaged(text: &str) -> Parsed {
    let parsed = try_parse(text).unwrap().0;
    check(&parsed.tree);
    parsed
}

/// Each node lies inside the one around it, and each mark points at its node.
fn check(tree: &Tree) {
    let mut ends: Vec<usize> = vec![tree.nodes.len()];
    for (index, node) in tree.nodes.iter().enumerate() {
        while ends.len() > 1 && ends.last().is_some_and(|&end| end <= index) {
            ends.pop();
        }
        let end = index + 1 + node.size as usize;
        assert!(end <= *ends.last().unwrap());
        ends.push(end);
    }
    let functions = tree.functions.iter().map(|own| own.node.index());
    check_kind(tree, functions, NodeKind::Function);
    let closures = tree.closures.iter().map(|own| own.node.index());
    check_kind(tree, closures, NodeKind::Closure);
    let calls = tree.calls.iter().map(|own| own.node.index());
    check_kind(tree, calls, NodeKind::Call);
    for function in &tree.functions {
        assert!(function.span.first <= function.span.last);
        assert!((function.item as usize) < tree.items.len());
    }
}

/// The marks and the nodes of this kind are the same ones in the same order.
fn check_kind(tree: &Tree, marks: impl Iterator<Item = usize>, kind: NodeKind) {
    let nodes = tree.nodes.iter().enumerate();
    let nodes = nodes.filter(|(_, node)| node.kind == kind);
    assert!(marks.eq(nodes.map(|(index, _)| index)), "{kind:?}");
}

#[test]
fn what_is_not_known_is_a_gap_and_reading_goes_on() {
    for (text, gap) in [
        ("func f() { a b c }\nfunc g() {}", "b c"),
        ("func f() { x := }\nfunc g() {}", "}"),
        ("func f() { f(a b) }\nfunc g() {}", "b"),
        ("func f() { if a b { } }\nfunc g() {}", "b"),
        ("hello world\nfunc f() {}\nfunc g() {}", "hello world"),
        ("func f() { switch a { b; case 1: } }\nfunc g() {}", "b"),
        ("func f() {}\n}\nfunc g() {}", "}"),
        ("func f() {}\nfunc {}\nfunc g() {}", "func {}"),
    ] {
        let parsed = damaged(text);
        assert_eq!(parsed.gaps()[0], gap, "{text}");
        assert_eq!(parsed.tree.functions.len(), 2, "{text}");
        let mut reasons = parsed.tree.gaps.iter().map(|own| own.reason);
        assert!(reasons.all(|reason| reason == Reason::UnknownForm));
    }
}

#[test]
fn a_body_without_an_end_hides_the_rest() {
    let parsed = damaged("func f() {}\nfunc g() { if a {\n}\nvar x = 1\nfunc h() {}\n");
    assert_eq!(parsed.tree.items.len(), 2);
    assert!(parsed.gaps()[0].starts_with("{ if a"));
    let other = damaged("func g() { a ]\nvar x = 1\n");
    assert_eq!(other.tree.items.len(), 1);
}

#[test]
fn missing_parts_are_named() {
    for text in [
        "func f() { a + }",
        "func f() { return -\n}",
        "func f() { x := f(,) }",
        "func f() { a. }",
        "var x",
        "type T",
        "type",
        "import x",
        "func f(a int,,) {}",
        "func f() { for i := 0; i < 2; i++ }",
        "func f() { if a { } else b }",
        "func f() { a := [ }",
        "func f() { switch x { case 1 f() } }",
        "func f() { go }",
        "func f() { defer a.b }",
        "func f() { a, b }",
        "func f() { if a := b { } }",
        "func f() { for a := b { } }",
        "package a\nvar x = 1\npackage b",
        "type S struct { 5 }",
        "type I interface { 5 }",
        "var x map",
        "var x = (",
        "func (a T",
        "import (",
        "import (\n5\n)",
    ] {
        assert_ne!(damaged(text).gaps(), [""; 0], "{text}");
    }
}

#[test]
fn deep_code_ends_in_a_reason() {
    let deep = |open: &str, close: &str, count: usize| {
        let (open, close) = (open.repeat(count), close.repeat(count));
        try_parse(&format!("func f() {{ x = {open}a{close} }}")).map(|_| ())
    };
    for (open, close) in [
        ("(", ")"),
        ("f(", ")"),
        ("a[", "]"),
        ("T{", "}"),
        ("func() { x = ", " }"),
        ("[]T{", "}"),
    ] {
        assert_eq!(deep(open, close, 80), Ok(()), "{open}");
        assert_eq!(deep(open, close, 100_000), Err(Reason::TooDeep), "{open}");
    }
    let (open, close) = ("if a { ".repeat(200), "} ".repeat(200));
    let blocks = parse(&format!("func f() {{ {open}{close} }}"));
    assert!(blocks.tree.nodes.len() > 600);
    for piece in ["func() ", "struct{ a ", "map[", "chan ("] {
        let text = format!("var x {}int", piece.repeat(1_000));
        assert!(try_parse(&text).is_ok(), "{piece}: open brackets are gaps");
    }
    let closed = format!("var x {}int{}", "map[".repeat(1_000), "]int".repeat(1_000));
    assert_eq!(try_parse(&closed).map(|_| ()), Err(Reason::TooDeep));
}

#[test]
fn chains_are_not_deep() {
    let many = 20_000;
    for text in [
        format!("var x = a{}", " + a".repeat(many)),
        format!("var x = {}a", "!".repeat(many)),
        format!("var x = a{}", ".b".repeat(many)),
        format!("var x = a{}", "()".repeat(many)),
        format!("var x {}int", "[]".repeat(many)),
        format!("var x {}int", "func() ".repeat(many)),
        format!("func f() {{ if a {{ }}{} }}", " else if a { }".repeat(many)),
        format!("func f() {{ {} }}", "l: ".repeat(many)),
    ] {
        parse(&text);
    }
}

#[test]
fn twice_the_code_costs_twice_the_steps() {
    let pieces = [
        "a.b(c)\n",
        "if a { }\n",
        "x := f(1, 2)\n",
        "for i := 0; i < n; i++ { g() }\n",
        "a[",
        "x = a && b\n",
        "]",
        "f(",
        "if a b\n",
        "var a, b int\n",
        "type t struct { a, b int }\n",
        "switch a { case 1: }\n",
        "case ",
        "func() { }()\n",
        "x.y.z = 1\n",
        "; ",
        "a b ",
        "{ (",
        "for f(",
        "x = T{a: 1}\n",
    ];
    for piece in pieces {
        let steps = |count: usize| {
            // What nests would end at the limit, so each function holds only a few.
            let part = format!("func f() {{\n{}\n}}\n", piece.repeat(20));
            try_parse(&part.repeat(count)).unwrap().1
        };
        let (once, twice, four) = (steps(200), steps(400), steps(800));
        assert!(twice * 10 <= once * 22, "{piece}: {once} {twice}");
        assert!(four * 10 <= twice * 22, "{piece}: {twice} {four}");
    }
}

#[test]
fn any_code_gives_a_sound_tree() {
    let pieces = [
        "func ",
        "f",
        "a ",
        "(",
        ")",
        "{",
        "}",
        "[",
        "]",
        "\n",
        "; ",
        ", ",
        ".",
        ":= ",
        "= ",
        "if ",
        "else ",
        "for ",
        "range ",
        "switch ",
        "select ",
        "case ",
        "default",
        ": ",
        "1 ",
        "\"s\" ",
        "&& ",
        "|| ",
        "* ",
        "<-",
        "...",
        "type ",
        "struct ",
        "interface ",
        "map",
        "chan ",
        "var ",
        "const ",
        "return ",
        "break ",
        "go ",
        "import ",
        "func f() {",
        "~",
        "++",
        "fallthrough",
        "goto ",
        "package ",
        "T{",
        "a.b",
        ".(type)",
        "? ",
    ];
    let mut random = Random::new(17);
    for _ in 0..20_000 {
        let count = random.below(60);
        let text: String = (0..count).map(|_| *random.pick(&pieces).unwrap()).collect();
        damaged(&text);
    }
}

#[test]
fn an_empty_file_has_no_nodes() {
    for text in ["", "\n\n", "// only a comment", "package p"] {
        assert_eq!(parse(text).tree, Tree::default());
    }
}

#[test]
fn both_halves_agree_on_the_known_words() {
    let tokens = lex("");
    let word = |number: u32| tokens.names.text(number, b"");
    assert_eq!(word(words::BLANK), b"_");
    assert_eq!(word(*words::ASSERTIONS.start()), b"assert");
    assert_eq!(word(*words::ASSERTIONS.end()), b"require");
    assert_eq!(word(*words::COMPARING.start()), b"Equal");
    assert_eq!(word(*words::COMPARING.end()), b"JSONEq");
    assert_eq!(tokens.names.len(), *words::COMPARING.end() + 1);
}
