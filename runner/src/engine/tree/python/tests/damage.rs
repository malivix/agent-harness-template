//! Input that is wrong, deep or large.

use super::super::super::super::answer::Reason;
use super::super::super::super::facts::{NodeKind, TokenSpan, Tree};
use super::{File, file, read};
use crate::fixture::Random;

/// Each of these is refused by Python, so none may look like a tree without a doubt.
const REFUSED: &[&str] = &[
    "a b",
    "a = ",
    "a = = 1",
    "f(a b)",
    "f(a",
    "a)",
    "[a, (b]",
    "a + * b",
    "a.1",
    "a.",
    "if a\n  b",
    "if a:\nb",
    "if a:",
    "a\n  b",
    "if a:\n    b\n  c",
    "else: a",
    "try: a",
    "try:\n  a\nb",
    "for a: b",
    "for a in: b",
    "while: a",
    "def f: pass",
    "def f(a b): pass",
    "def (a): pass",
    "def f(a) -> : pass",
    "class : pass",
    "class A(b: pass",
    "@a\nb",
    "@a",
    "async a",
    "async if a: b",
    "lambda a b: c",
    "lambda a",
    "a if b",
    "a if b else",
    "print 'a'",
    "print a",
    "raise A, 'b'",
    "exec 'a' in b",
    "a <> b",
    "import",
    "import a.",
    "import a as",
    "from a",
    "from import a",
    "from a import",
    "from a import (b",
    "global",
    "f'{a'",
    "f'{a b}'",
    "f'{}'",
    "f'a",
    "{a: b c}",
    "a[b c]",
    "with a as: b",
    "match a:\n  case 1: b\n  c",
    "match a:\n  case 1 2: b\n",
    "match a:\n  case -b: c\n",
    "match a:\n  case {b}: c\n",
    "type A",
    "type A = ",
    "if a: for b in c: d",
    "del",
    "assert",
    "not",
    "a := 1 2",
    "from a import b,",
    "1 = a",
    "f() = a",
    "'a': b",
    "del f()",
    "for 1 in a: b",
    "{a: b, c}",
    "{a, b: c}",
    "a[]",
    "a = 0755",
    "def f(*): pass",
    "def f(a, **): pass",
    "def f(**, a): pass",
];

#[test]
fn what_python_refuses_has_a_gap() {
    for text in REFUSED {
        let file = read(text).unwrap();
        assert!(!file.tree.gaps.is_empty(), "{text:?} {}", file.shape());
        check(&file);
    }
}

#[test]
fn reading_goes_on_after_a_gap() {
    let text = "def f(a b):\n  c d\n  g(e f)\n  return 1\ndef h(): pass\n";
    let file = read(text).unwrap();
    assert_eq!(
        file.shape(),
        "Function1:f(Block(Statement Statement(Call1:g) Return)) Function:h(Block(Statement))"
    );
    let gaps = file.tree.gaps.iter();
    let gaps: Vec<&str> = gaps.map(|gap| file.span(gap.span)).collect();
    assert_eq!(gaps, ["b", "d", "f"]);
}

#[test]
fn a_block_that_nobody_asked_for_is_still_read() {
    let file = read("a\n    if b: c\nd\n").unwrap();
    assert_eq!(
        file.shape(),
        "Statement Block(If(Condition Block(Statement))) Statement"
    );
    assert_eq!(file.tree.gaps.len(), 1);
}

#[test]
fn deep_nesting_ends_in_a_reason() {
    let depth = |open: &str, middle: &str, close: &str, count: usize| {
        let text = open.repeat(count) + middle + &close.repeat(count);
        read(&text).err()
    };
    for (open, middle, close) in [
        ("(", "a", ")"),
        ("[", "a", "]"),
        ("{a: ", "b", "}"),
        ("f(", "a", ")"),
        ("a[", "b", "]"),
        ("lambda: ", "a", ""),
        ("(a if b else ", "c", ")"),
        ("(", "a", ") = 1"),
        ("f(a=[b for c in ", "d", "])"),
    ] {
        assert_eq!(depth(open, middle, close, 100), None, "{open}");
        assert_eq!(
            depth(open, middle, close, 300),
            Some(Reason::TooDeep),
            "{open}"
        );
    }
    let blocks: String = (0..300)
        .map(|spaces| " ".repeat(spaces) + "if a:\n")
        .collect();
    assert_eq!(read(&blocks).err(), Some(Reason::TooDeep));
    let holes = "f'{".repeat(300) + "a" + &"}'".repeat(300);
    assert_eq!(read(&holes).err(), Some(Reason::TooDeep));
    let patterns = format!("match a:\n case {}b{}: c", "[".repeat(300), "]".repeat(300));
    assert_eq!(read(&patterns).err(), Some(Reason::TooDeep));
}

#[test]
fn chains_are_no_nesting() {
    let elif = "elif a: b\n".repeat(5_000);
    let ternary = "a if b else ".repeat(5_000);
    for text in [
        format!("if a: b\n{elif}"),
        format!("{ternary} c"),
        format!("a{}", " + a".repeat(5_000)),
        format!("a{}", ".b(c)".repeat(5_000)),
        format!("a{}", "[0]".repeat(5_000)),
        format!("{} b", "a = ".repeat(5_000)),
        format!("{}a", "not ".repeat(5_000)),
    ] {
        check(&file(&text));
    }
}

#[test]
fn twice_the_text_costs_twice_the_steps() {
    let steps = |head: &str, piece: &str, count: usize| {
        let text = head.to_owned() + &piece.repeat(count);
        read(&text).unwrap().steps
    };
    for (head, piece) in [
        ("", "a = f(b, c=1)\n"),
        ("", "if a: b\n"),
        ("if a: b\n", "elif a: b\n"),
        ("a = [", "(1, 'b', c.d),"),
        ("a = ", "b if c else "),
        ("a = ", "f(b) if c else "),
        ("", "a = "),
        ("", "match "),
        ("", "match a:\n case b: c\n"),
        ("", "f'{a:{b}}'"),
        ("", "a.b.c.d()."),
        ("", "a, "),
        ("", "if break {}\n"),
        ("", "def f(a=lambda: 1): return a\n"),
        ("", "(a\n"),
        ("", "a: "),
        ("f(", "x for x in y "),
        ("try: a\n", "except a, b: c\n"),
    ] {
        let (once, twice) = (steps(head, piece, 5_000), steps(head, piece, 10_000));
        assert!(twice * 10 <= once * 22, "{piece}: {once} {twice}");
    }
}

/// The nodes in front of an `if` or a `for` move when that word comes, so each level costs more.
/// Far beyond real code that ends with a reason and not with a wrong tree.
#[test]
fn ternaries_and_generators_inside_each_other_end_with_a_tree_or_a_reason() {
    for (open, close) in [
        ("(", " if b else c)"),
        ("[", " if b else c for d in e]"),
        ("f(", " for a in b)"),
    ] {
        let text = |count: usize| open.repeat(count) + "a" + &close.repeat(count);
        check(&file(&text(25)));
        assert_eq!(read(&text(250)).err(), Some(Reason::OutOfFuel), "{open}");
    }
}

/// Any order of words gives a sound tree inside of the fuel.
#[test]
fn any_tokens_give_a_sound_tree() {
    let words = [
        "a", "b", ".", ",", ":", "=", "+=", ":=", "(", ")", "[", "]", "{", "}", "\n", "\n ",
        "\n  ", "if", "elif", "else", "for", "in", "while", "try", "except", "finally", "with",
        "as", "def", "class", "lambda", "async", "await", "match", "case", "_", "type", "import",
        "from", "return", "yield", "raise", "del", "global", "assert", "and", "or", "not", "is",
        "1", "'x'", "f'{", "}'", "*", "**", "->", "@", ";", "|", "-", "/", "...",
    ];
    let mut random = Random::new(17);
    for _ in 0..30_000 {
        let count = random.below(40);
        let text: String = (0..count)
            .map(|_| (*random.pick(&words).unwrap()).to_owned() + " ")
            .collect();
        match read(&text) {
            Ok(file) => check(&file),
            Err(reason) => panic!("{reason}: {text:?}"),
        }
    }
}

/// Each node lies inside of the one around it, and each mark points at what it names.
fn check(file: &File<'_>) {
    let tree = &file.tree;
    let count = u32::try_from(tree.nodes.len()).unwrap();
    let mut ends: Vec<u32> = Vec::new();
    for (index, node) in (0..).zip(&tree.nodes) {
        while ends.last().is_some_and(|&end| end <= index) {
            ends.pop();
        }
        let end = index + 1 + node.size;
        assert!(end <= ends.last().copied().unwrap_or(count));
        assert!((node.token as usize) < file.tokens.len());
        ends.push(end);
    }
    let kind = |node: super::super::NodeIndex| tree.nodes[node.index()].kind;
    assert!(
        tree.functions
            .iter()
            .all(|own| kind(own.node) == NodeKind::Function)
    );
    assert!(
        tree.closures
            .iter()
            .all(|own| kind(own.node) == NodeKind::Closure)
    );
    assert!(
        tree.calls
            .iter()
            .all(|own| kind(own.node) == NodeKind::Call)
    );
    for span in spans(tree) {
        assert!(span.first <= span.last, "{:?} {span:?}", file.text);
        assert!((span.last as usize) < file.tokens.len());
    }
    for own in &tree.calls {
        let found = own.arguments.of(&tree.arguments).len();
        assert_eq!(u32::try_from(found).unwrap(), own.arguments.len());
    }
}

fn spans(tree: &Tree) -> Vec<TokenSpan> {
    let mut spans = tree.bases.clone();
    spans.extend(tree.functions.iter().map(|own| own.span));
    spans.extend(tree.functions.iter().filter_map(|own| own.result));
    spans.extend(tree.closures.iter().map(|own| own.span));
    spans.extend(tree.items.iter().flat_map(|own| [own.span, own.signature]));
    spans.extend(tree.arguments.iter().map(|own| own.value));
    spans.extend(tree.field_uses.iter().map(|own| own.receiver));
    spans.extend(tree.parameters.iter().filter_map(|own| own.written));
    spans.extend(tree.members.iter().filter_map(|own| own.written));
    spans.extend(tree.gaps.iter().map(|own| own.span));
    spans
}
