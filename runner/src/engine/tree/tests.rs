//! The tree reader under a toy language: `if a { } else { }`, `{ }`, `x(...)` and `a ? b : c`.

use super::super::answer::Reason;
use super::super::facts::{
    CallMark, ClosureMark, Keyword, Node, NodeIndex, NodeKind, Operator, Rows, SourceLanguage,
    TokenKind, TokenSpan, Tokens, Tree,
};
use super::super::{Fuel, Scanner, TreeReader, lexer};
use crate::fixture::Random;

fn lex(text: &str) -> Tokens {
    let mut tokens = Tokens::default();
    let mut fuel = Fuel::for_text(text.len());
    let language = SourceLanguage::Script;
    let bytes = text.as_bytes();
    let mut scanner = Scanner::new(language, bytes, &[], &mut fuel, &mut tokens).unwrap();
    while let Some(byte) = scanner.peek() {
        let start = scanner.place();
        if byte.is_ascii_alphabetic() {
            scanner
                .take_while(|next| next.is_ascii_alphabetic())
                .unwrap();
            scanner.word(start).unwrap();
        } else if byte == b' ' {
            scanner.bump(1).unwrap();
        } else if scanner.operator().unwrap().is_none() {
            scanner.unknown_byte().unwrap();
        }
    }
    scanner.finish().unwrap();
    tokens
}

fn block(reader: &mut TreeReader<'_>) -> Result<(), Reason> {
    reader.enter()?;
    let node = reader.open(NodeKind::Block)?;
    if reader.eat_operator(Operator::BraceOpen)? {
        while !reader.is_operator(Operator::BraceClose) && !reader.at_end() {
            let since = reader.place();
            statement(reader)?;
            reader.moved(since)?;
        }
        reader.eat_operator(Operator::BraceClose)?;
    }
    reader.close(node);
    reader.leave();
    Ok(())
}

fn statement(reader: &mut TreeReader<'_>) -> Result<(), Reason> {
    if reader.is_operator(Operator::BraceOpen) {
        return block(reader);
    }
    if reader.is_keyword(Keyword::If) {
        let node = reader.open(NodeKind::If)?;
        reader.step()?;
        let condition = reader.open(NodeKind::Condition)?;
        value(reader)?;
        reader.close(condition);
        block(reader)?;
        if reader.eat_keyword(Keyword::Else)? {
            block(reader)?;
        }
        reader.close(node);
        return Ok(());
    }
    value(reader)
}

fn value(reader: &mut TreeReader<'_>) -> Result<(), Reason> {
    let start = reader.moment();
    if reader.kind() != TokenKind::Name {
        return Ok(());
    }
    let is_call =
        reader.ahead(1).0 == TokenKind::Operator && reader.ahead(1).1 == Operator::ParenOpen.code();
    if is_call {
        let node = reader.leaf(NodeKind::Call)?;
        reader.tree().calls.push(CallMark {
            node,
            function: None,
            callee: Rows::default(),
            is_partial: false,
            arguments: Rows::default(),
            loop_depth: 0,
            is_awaited: false,
        });
        reader.step()?;
        reader.skip_group()?;
    } else {
        reader.step()?;
    }
    if reader.eat_operator(Operator::Question)? {
        let node = reader.wrap(start, NodeKind::Ternary)?;
        value(reader)?;
        reader.eat_operator(Operator::Colon)?;
        value(reader)?;
        reader.close(node);
    }
    Ok(())
}

fn read(text: &str, fuel: &mut Fuel) -> Result<Tree, Reason> {
    let tokens = lex(text);
    let mut tree = Tree::default();
    let mut reader = TreeReader::new(text.as_bytes(), &tokens, fuel, &mut tree);
    while !reader.at_end() {
        let since = reader.place();
        statement(&mut reader)?;
        reader.moved(since)?;
    }
    check(&tree);
    Ok(tree)
}

fn tree(text: &str) -> Tree {
    read(text, &mut Fuel::for_tree(text.len())).unwrap()
}

/// Each node lies inside the one around it, and each mark points at its node.
fn check(tree: &Tree) {
    let mut ends: Vec<u32> = Vec::new();
    let count = u32::try_from(tree.nodes.len()).unwrap();
    for (index, node) in (0..).zip(&tree.nodes) {
        while ends.last().is_some_and(|&end| end <= index) {
            ends.pop();
        }
        let end = index + 1 + node.size;
        assert!(end <= ends.last().copied().unwrap_or(count), "{tree:?}");
        ends.push(end);
    }
    for call in &tree.calls {
        assert_eq!(tree.nodes[call.node.index()].kind, NodeKind::Call);
    }
}

fn shape(tree: &Tree) -> Vec<(NodeKind, u32)> {
    tree.nodes
        .iter()
        .map(|node| (node.kind, node.size))
        .collect()
}

/// Flow asks the tree where a name is made. A parameter that is missing there reads as the outer
/// variable of the same name.
#[test]
fn a_closure_makes_its_parameters_in_its_body_in_each_language() {
    for (language, text) in [
        (SourceLanguage::Rust, "fn f() { g(|total, b| total + b); }"),
        (
            SourceLanguage::Go,
            "package a\nfunc f() { g(func(total, b int) int { return total + b }) }",
        ),
        (
            SourceLanguage::Python,
            "def f():\n  g(lambda total, b: total + b)\n",
        ),
        (
            SourceLanguage::TypeScript,
            "function f() { g((total: A, b) => total + b); }",
        ),
        (
            SourceLanguage::Script,
            "function f() { g(function (total, b) { return total + b; }); }",
        ),
        (
            SourceLanguage::JavaScript,
            "function f() { g((total, b) => total + b); }",
        ),
    ] {
        let mut tokens = Tokens::default();
        let bytes = text.as_bytes();
        let mut lexing = Fuel::for_text(text.len());
        lexer::tokens(language, bytes, &mut lexing, &mut tokens).unwrap();
        let mut tree = Tree::default();
        let mut reading = Fuel::for_tree(tokens.len());
        super::tree(language, bytes, &tokens, &mut reading, &mut tree).unwrap();
        let [closure] = &tree.closures[..] else {
            panic!("{language:?}: {:?}", tree.closures);
        };
        let first = closure.node.index();
        let size = tree.nodes[first].size as usize;
        assert_eq!(tree.nodes[first].count, 2, "{language:?}");
        let shape = tree.nodes[first + 1..=first + size].iter();
        let shape: Vec<NodeKind> = shape.map(|node| node.kind).take(4).collect();
        let [NodeKind::Block | NodeKind::Condition, rest @ ..] = &shape[..] else {
            panic!("{language:?}: {shape:?}");
        };
        let wanted = [NodeKind::Statement, NodeKind::Define, NodeKind::Define];
        assert_eq!(rest, wanted, "{language:?}");
        assert!(tree.parameters.is_empty(), "{language:?}");
    }
}

#[test]
fn nodes_know_how_many_are_below() {
    use NodeKind::{Block, Condition, If};
    assert_eq!(size_of::<Node>(), 12);
    let found = shape(&tree("if a { { } } else { }"));
    assert_eq!(
        found,
        [(If, 4), (Condition, 0), (Block, 1), (Block, 0), (Block, 0)]
    );
}

#[test]
fn a_node_can_be_put_around_what_was_read() {
    use NodeKind::{Call, Ternary};
    let tree = tree("f(x) ? g() : h()");
    assert_eq!(
        shape(&tree),
        [(Ternary, 3), (Call, 0), (Call, 0), (Call, 0)]
    );
    let nodes: Vec<NodeIndex> = tree.calls.iter().map(|call| call.node).collect();
    assert_eq!(nodes, [NodeIndex(1), NodeIndex(2), NodeIndex(3)]);
}

#[test]
fn a_wrap_moves_every_mark_with_its_node() {
    use NodeKind::{Closure, Condition, Ternary};
    let tokens = lex("a b c");
    let (mut fuel, mut tree) = (Fuel::for_tree(3), Tree::default());
    let mut reader = TreeReader::new(b"a b c", &tokens, &mut fuel, &mut tree);
    let closure = |node| ClosureMark {
        node,
        span: TokenSpan { first: 0, last: 1 },
        function: None,
    };
    let before = reader.leaf(NodeKind::Closure).unwrap();
    reader.tree().closures.push(closure(before));
    reader.step().unwrap();
    let start = reader.moment();
    let inside = reader.leaf(NodeKind::Closure).unwrap();
    reader.tree().closures.push(closure(inside));
    reader.step().unwrap();
    let [outer, inner] = reader
        .wrap_in(start, [NodeKind::Ternary, NodeKind::Condition])
        .unwrap();
    reader.close(inner);
    reader.close(outer);
    let wanted = [(Closure, 0), (Ternary, 2), (Condition, 1), (Closure, 0)];
    assert_eq!(shape(&tree), wanted);
    let places: Vec<u32> = tree.nodes.iter().map(|node| node.token).collect();
    assert_eq!(
        places,
        [0, 1, 1, 1],
        "a new node starts where the old ones do"
    );
    let marks: Vec<NodeIndex> = tree.closures.iter().map(|own| own.node).collect();
    assert_eq!(marks, [NodeIndex(0), NodeIndex(3)]);
}

#[test]
fn deep_nesting_ends_in_a_reason() {
    let nested = |depth: usize| {
        let text = format!("{}{}", "{".repeat(depth), "}".repeat(depth));
        read(&text, &mut Fuel::for_tree(text.len())).map(|tree| tree.nodes.len())
    };
    assert_eq!(nested(256), Ok(256));
    assert_eq!(nested(257), Err(Reason::TooDeep));
}

#[test]
fn a_rule_that_does_not_move_leaves_a_gap() {
    let tree = tree("} } a");
    assert_eq!(tree.gaps.len(), 2);
    assert!(
        tree.gaps
            .iter()
            .all(|gap| gap.reason == Reason::UnknownForm)
    );
}

#[test]
fn a_reader_that_stands_still_runs_out_of_fuel() {
    let tokens = lex("a");
    let (mut fuel, mut tree) = (Fuel::new(100), Tree::default());
    let mut reader = TreeReader::new(b"a", &tokens, &mut fuel, &mut tree);
    let end = loop {
        if let Err(reason) = reader.enter() {
            break reason;
        }
        reader.leave();
    };
    assert_eq!(end, Reason::OutOfFuel);
}

#[test]
fn any_tokens_give_a_sound_tree() {
    let words = [
        "if ", "else ", "a ", "b ", "{", "}", "(", ")", "? ", ": ", "+ ", "@ ",
    ];
    let mut random = Random::new(5);
    for _ in 0..5_000 {
        let count = random.below(40);
        let text: String = (0..count).map(|_| *random.pick(&words).unwrap()).collect();
        tree(&text);
    }
}
