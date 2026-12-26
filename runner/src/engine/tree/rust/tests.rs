//! The tree of Rust texts. A tree is compared as one line: each node by its name, with its flags
//! as `name+`, its count as `name:2`, and what is below it in brackets.

use std::fmt::Write as _;

use super::super::super::Fuel;
use super::super::super::answer::Reason;
use super::super::super::facts::{
    Access, CallMark, FunctionFlags, FunctionMark, ImportKind, ItemKind, LiteralUse, MemberKind,
    NodeKind, ParameterKind, Rows, SourceLanguage, TokenKind, TokenSpan, Tokens, Tree, TypeForm,
    Visibility,
};
use super::super::super::{lexer, tree as read_tree};
use crate::fixture::Random;

struct File {
    text: Vec<u8>,
    tokens: Tokens,
    tree: Tree,
    /// Steps of the lexer and of the tree reader.
    steps: [u64; 2],
}

fn read(text: &[u8]) -> Result<File, Reason> {
    let (mut tokens, mut tree) = (Tokens::default(), Tree::default());
    let mut lexing = Fuel::for_text(text.len());
    lexer::tokens(SourceLanguage::Rust, text, &mut lexing, &mut tokens)?;
    let mut reading = Fuel::for_tree(tokens.len());
    read_tree(SourceLanguage::Rust, text, &tokens, &mut reading, &mut tree)?;
    let file = File {
        text: text.to_vec(),
        tokens,
        tree,
        steps: [lexing.spent(), reading.spent()],
    };
    file.check();
    Ok(file)
}

/// Reads a text that must have no gap.
fn whole(text: &str) -> File {
    let file = read(text.as_bytes()).unwrap();
    assert_eq!(file.gaps(), Vec::<String>::new(), "{text}");
    file
}

impl File {
    /// Every node lies inside the one around it, and every mark points at its own node.
    fn check(&self) {
        let (tree, count) = (&self.tree, u32::try_from(self.tokens.len()).unwrap());
        let mut ends = vec![u32::try_from(tree.nodes.len()).unwrap()];
        for (index, node) in (0..).zip(&tree.nodes) {
            while ends.last().is_some_and(|&end| end <= index) {
                ends.pop();
            }
            let end = index + 1 + node.size;
            assert!(ends.last().is_some_and(|&around| end <= around));
            assert!(node.token < count);
            ends.push(end);
        }
        let kind = |node: super::NodeIndex| tree.nodes[node.index()].kind;
        for mark in &tree.functions {
            assert_eq!(kind(mark.node), NodeKind::Function);
            assert_eq!(tree.items[mark.item as usize].name, mark.name);
        }
        for mark in &tree.closures {
            assert_eq!(kind(mark.node), NodeKind::Closure);
        }
        for mark in &tree.calls {
            assert_eq!(kind(mark.node), NodeKind::Call);
            assert_eq!(
                mark.arguments.of(&tree.arguments).len(),
                mark.arguments.len() as usize
            );
        }
        for (row, item) in (0..).zip(&tree.items) {
            assert!(item.owner.is_none_or(|owner| owner < row));
            assert!(item.span.first <= item.span.last && item.span.last < count);
        }
    }

    fn word(&self, token: u32) -> String {
        String::from_utf8_lossy(self.tokens.text(token, &self.text)).into_owned()
    }

    fn words(&self, tokens: impl IntoIterator<Item = u32>) -> String {
        let words: Vec<String> = tokens.into_iter().map(|token| self.word(token)).collect();
        words.join(" ")
    }

    fn span(&self, span: TokenSpan) -> String {
        self.words(span.first..=span.last)
    }

    fn segments(&self, rows: Rows) -> String {
        self.words(rows.of(&self.tree.segments).iter().copied())
    }

    fn gaps(&self) -> Vec<String> {
        let bytes = self.tokens.gaps.iter().map(|gap| {
            let text = &self.text[gap.start as usize..gap.end as usize];
            String::from_utf8_lossy(text).into_owned()
        });
        let tokens = self.tree.gaps.iter().map(|gap| self.span(gap.span));
        bytes.chain(tokens).collect()
    }

    fn shape(&self) -> String {
        let mut out = String::new();
        let mut ends: Vec<u32> = Vec::new();
        for (index, node) in (0..).zip(&self.tree.nodes) {
            while ends.last().is_some_and(|&end| end <= index) {
                ends.pop();
                out.push(']');
            }
            if index > 0 && !out.ends_with('[') {
                out.push(' ');
            }
            write!(out, "{:?}", node.kind).unwrap();
            if node.flags != 0 {
                out.push('+');
            }
            if node.count != 0 {
                write!(out, ":{}", node.count).unwrap();
            }
            if matches!(node.kind, NodeKind::Define | NodeKind::Assign) {
                write!(out, "={}", self.word(node.token)).unwrap();
            }
            if node.size > 0 {
                out.push('[');
                ends.push(index + 1 + node.size);
            }
        }
        out.push_str(&"]".repeat(ends.len()));
        out
    }

    fn functions(&self) -> Vec<(String, String)> {
        let functions = self.tree.functions.iter();
        functions
            .map(|mark| {
                let owner = mark.owner.map(|owner| self.tree.items[owner as usize].name);
                (
                    self.word(mark.name),
                    owner.map_or_else(String::new, |name| self.word(name)),
                )
            })
            .collect()
    }

    fn call(&self, index: usize) -> (String, CallMark) {
        let mark = self.tree.calls[index];
        (self.segments(mark.callee), mark)
    }

    fn literals(&self) -> Vec<(String, LiteralUse)> {
        let literals = self.tree.literals.iter();
        literals
            .map(|mark| (self.word(mark.token), mark.usage))
            .collect()
    }
}

/// The nodes of the body of `fn f() { ... }`, without the function and its block.
fn body(text: &str) -> String {
    let file = whole(&format!("fn f() {{ {text} }}"));
    let shape = file.shape();
    let inner = shape.strip_prefix("Function[Block[");
    let inner = inner.and_then(|rest| rest.strip_suffix("]]"));
    inner.unwrap_or(&shape).to_owned()
}

#[test]
fn statements_and_branches_leave_their_nodes() {
    assert_eq!(body(""), "Function[Block]");
    assert_eq!(body("a; b"), "Statement Statement");
    assert_eq!(
        body("if a { b } else if c { } else { d(); }"),
        "If[Condition Block[Statement] If+[Condition Block Block+[Statement[Call]]]]"
    );
    assert_eq!(
        body("let x = if a { 1 } else { 2 };"),
        "Statement[Define=x If[Condition Block[Statement] Block+[Statement]]]"
    );
    assert_eq!(
        body("if a {} x"),
        "If[Condition Block] Statement",
        "an `if` ends its statement"
    );
    assert_eq!(
        body("return a?; "),
        "Return[Return+]",
        "a return is a statement itself"
    );
    assert_eq!(body("{ } unsafe { a }"), "Block Block[Statement]");
}

#[test]
fn loops_say_what_ends_them() {
    assert_eq!(
        body("'a: loop { while b { continue 'a } }"),
        "Loop+[Block[Loop[Condition Block[Continue+]]]]"
    );
    assert_eq!(
        body("for (i, j) in list.iter() { break; }"),
        "Loop[Condition[Define=i Define=j Call] Block[Break]]"
    );
    let file = whole("fn f() { x(); 'a: for i in x() { while x() { x() } } }");
    let depths: Vec<u8> = file.tree.calls.iter().map(|call| call.loop_depth).collect();
    assert_eq!(depths, [0, 0, 2, 2], "the head of a `while` runs each time");
    let label = file
        .tree
        .nodes
        .iter()
        .find(|node| node.kind == NodeKind::Loop);
    assert_eq!(file.word(label.unwrap().token), "'a");
}

#[test]
fn a_match_has_an_arm_for_each_way() {
    assert_eq!(
        body("match x { 1 | 2 => a, Some(n) if n > 5 && b => { c } _ => return, }"),
        "Switch:3[Condition Arm:2[Condition Block[Statement]] \
         Arm:1[Condition[Define=n And+] Block[Statement]] \
         DefaultArm:1[Condition Block[Return]]]"
    );
    assert_eq!(body("match x {}"), "Switch[Condition]");
    // Only without a guard the arm takes all that is left.
    assert_eq!(
        body("match x { _ if y => 1, (_) => 2, other => 3 }"),
        "Switch:3[Condition Arm:1[Condition Block[Statement]] \
         DefaultArm:1[Condition Block[Statement]] \
         Arm:1[Condition[Define=other] Block[Statement]]]"
    );
}

#[test]
fn a_let_with_else_is_a_branch() {
    assert_eq!(
        body("let Some(y) = x.find(|a| a) else { return 0 };"),
        "Statement[Define=y If[Condition[Call:1[Closure:1[Condition[Statement[Define=a]]]]] Block[Return]]]"
    );
    assert_eq!(
        body("let y = if a { b } else { c } + d;"),
        "Statement[Define=y If[Condition Block[Statement] Block+[Statement]]]"
    );
}

#[test]
fn a_block_that_goes_on_is_part_of_a_statement() {
    let file = whole("fn f() { match a { _ => b.map(|x| x) }.c(|y| y)?; d }");
    assert_eq!(
        file.shape(),
        "Function[Block[Statement[Switch:1[Condition DefaultArm:1[Condition \
         Block[Statement[Call:1[Closure:1[Condition[Statement[Define=x]]]]]]]] \
         Call:1[Closure:1[Condition[Statement[Define=y]]]] Return+] Statement]]"
    );
    assert_eq!(
        body("{ a }.b(); vec! { 1 }.len(); vec! { 1 } c"),
        "Statement[Block[Statement] Call] Statement[Call+ Call] Statement[Call+] Statement"
    );
}

#[test]
fn a_run_of_equal_operators_starts_once() {
    assert_eq!(
        body("a && b && c || d == e || (f && g)"),
        "Statement[And+ And Or+ Or And+]"
    );
    assert_eq!(
        body("f(a || b, || c)"),
        "Statement[Call:2[Or+ Closure[Condition]]]"
    );
    assert_eq!(
        body("if let Some(x) = a && let B { y, z: (w, _), .. } = b {}"),
        "If[Condition[Define=x And+ Define=y Define=w] Block]"
    );
}

#[test]
fn writes_name_what_they_write() {
    assert_eq!(
        body("x = 1; x += f();"),
        "Statement[Assign=x] Statement[Assign+=x Call]"
    );
    assert_eq!(
        body("(a, b.c, [d, _], S { e, g: h }) = x;"),
        "Statement[Assign=a Assign=d Assign=e Assign=h]"
    );
    assert_eq!(
        body("*x = 1; x[0] = 2; a == b;"),
        "Statement Statement Statement"
    );
    assert_eq!(
        body("(a[i], *b, c(j).d, S(e), g({ h })[k].l) = x;"),
        "Statement[Call:1 Call:1 Call:1[Block[Statement]] Assign=e]",
        "only the names that get a value"
    );
    let file = whole("fn f(&mut self) { self.a.b = 1; self.c += self.0; x.d() }");
    let uses = file.tree.field_uses.iter();
    let uses: Vec<_> = uses
        .map(|mark| (file.span(mark.receiver), file.word(mark.field), mark.access))
        .collect();
    let of = |receiver: &str, field: &str, access| (receiver.into(), field.into(), access);
    assert_eq!(
        uses,
        [
            of("self", "a", Access::Read),
            of("self . a", "b", Access::Write),
            of("self", "c", Access::ReadWrite),
            of("self", "0", Access::Read),
        ]
    );
}

#[test]
fn only_new_names_in_patterns_are_defined() {
    assert_eq!(
        body("if let (ref a, mut b, None, MAX, C::D, 1..=5, e @ [f, .., -1], &g) = x {}"),
        "If[Condition[Define=a Define=b Define=e Define=f Define=g] Block]"
    );
    assert_eq!(
        body("const A: u8 = 1; static B: u8 = 2;"),
        "Statement[Define=A] Statement[Define=B]"
    );
}

#[test]
fn closures_have_marks_and_keep_their_names() {
    let file = whole(
        "fn f() { let a = move |x: u8, (y, _)| -> u8 { x }; b(|| c, async |_| {}, |z| { z }.d()) }",
    );
    assert_eq!(
        file.shape(),
        "Function[Block[Statement[Define=a Closure:2[Block[Statement[Define=x Define=y] \
         Statement]]] Statement[Call:3[Closure[Condition] Closure:1[Block] \
         Closure:1[Condition[Statement[Define=z] Block[Statement] Call]]]]]]"
    );
    let spans: Vec<String> = file
        .tree
        .closures
        .iter()
        .map(|closure| file.span(closure.span))
        .collect();
    assert_eq!(
        spans,
        [
            "move | x : u8 , ( y , _ ) | -> u8 { x }",
            "|| c",
            "async | _ | { }",
            "| z | { z } . d ( )"
        ]
    );
    assert!(
        file.tree
            .closures
            .iter()
            .all(|closure| closure.function == Some(0))
    );
    let outside = whole("static A: fn() = || {};");
    assert_eq!(outside.tree.closures[0].function, None);
}

#[test]
fn calls_know_their_names_and_arguments() {
    let file = whole(
        "fn f() { a::b::<u8>(1, g(2), x).c(); (self.d)(); <T as A>::e(); h().await; i!(3); j[0]() }",
    );
    let calls: Vec<_> = (0..file.tree.calls.len())
        .map(|index| {
            let (names, mark) = file.call(index);
            (names, mark.is_partial, mark.arguments.len())
        })
        .collect();
    let of = |names: &str, is_partial, arguments| (names.to_owned(), is_partial, arguments);
    assert_eq!(
        calls,
        [
            of("a b", false, 3),
            of("g", false, 1),
            of("c", true, 0),
            of("self d", false, 0),
            of("e", true, 0),
            of("h", false, 0),
            of("i", false, 0),
            of("", true, 0),
        ]
    );
    let first = file.call(0).1.arguments.of(&file.tree.arguments);
    let values: Vec<String> = first
        .iter()
        .map(|argument| file.span(argument.value))
        .collect();
    assert_eq!(values, ["1", "g ( 2 )", "x"]);
    let awaited = file.tree.calls.iter().position(|call| call.is_awaited);
    assert_eq!(awaited, Some(5));
}

#[test]
fn literals_say_what_they_are_used_for() {
    use LiteralUse::{Built, Compared, Expected, Key, Other, Passed, Pattern};
    let file = whole(
        "fn f() { g(1, -2, 3 + x); y == 4; [5, 6]; S { a: 7 }; z[8]; if let 9 = w {} \
         assert_eq!(h(10), 11, \"12\"); assert!(v == 13); vec![14]; 15.k() }",
    );
    let uses: Vec<LiteralUse> = file
        .literals()
        .into_iter()
        .map(|(_, usage)| usage)
        .collect();
    assert_eq!(
        uses,
        [
            Passed, Passed, Other, Compared, Built, Built, Built, Key, Pattern, Other, Expected,
            Passed, Expected, Built, Other
        ]
    );
}

/// A literal is compared when it is all of one side. The sum around it is another value.
#[test]
fn only_a_whole_side_is_compared() {
    use LiteralUse::{Built, Compared, Expected, Other, Passed};
    for (text, wanted) in [
        ("x == 1 + b", vec![Other]),
        ("a + 1 == b", vec![Other]),
        ("x == -1", vec![Compared]),
        ("-1 == x", vec![Compared]),
        ("a < 1 && b", vec![Compared]),
        ("a || 1 != b", vec![Compared]),
        ("x == 1.max(2)", vec![Other, Passed]),
        ("(1) == (x + 2)", vec![Other, Other]),
        ("y = 1 == x", vec![Compared]),
        ("assert_eq!(f(), -1)", vec![Expected]),
        ("assert_eq!(-1, f(), \"m\")", vec![Expected, Passed]),
        ("assert_eq!(f(), 1 - x)", vec![Other]),
        ("assert_eq!(f(), x - 1)", vec![Other]),
        ("assert!(x == -1)", vec![Expected]),
        ("assert!(-1 == x && 2 != y)", vec![Expected, Expected]),
        ("assert!(x < 5, \"m\")", vec![Expected, Passed]),
        ("assert!(x == 1 + b)", vec![Other]),
        ("assert!(x - 1 == b)", vec![Other]),
        ("vec![-1]", vec![Built]),
        ("other!(x == 1, -2)", vec![Other, Passed]),
    ] {
        let file = whole(&format!("fn f() {{ {text}; }}"));
        let found: Vec<LiteralUse> = file.literals().into_iter().map(|one| one.1).collect();
        assert_eq!(found, wanted, "{text}");
    }
}

/// Such an `impl` has no name, and no word of it may look like one.
#[test]
fn a_type_without_a_name_gives_no_name_to_its_impl() {
    for text in [
        "impl A for m!(x) { fn f() {} }",
        "impl dyn B + Send { fn f() {} }",
        "impl A for (B, C) where B: D { fn f() {} }",
        "impl<T> A for [T; 2] { fn f() {} }",
        "impl A for fn(B) -> C { fn f() {} }",
    ] {
        let file = whole(text);
        assert_eq!(file.word(file.tree.items[0].name), "{", "{text}");
        assert_eq!(file.functions(), [("f".to_owned(), "{".to_owned())]);
    }
}

/// Who may write an `impl` can stand before the `trait`.
#[test]
fn a_trait_can_say_who_implements_it() {
    for text in [
        "pub impl(self) trait A { fn f(); }",
        "pub(crate) impl(crate) unsafe trait A { fn f(); }",
        "impl(in a::b) auto trait A { fn f(); }",
    ] {
        let file = whole(text);
        assert_eq!(file.functions(), [("f".to_owned(), "A".to_owned())]);
        assert_eq!(file.tree.types[0].form, TypeForm::Interface);
    }
    assert_eq!(
        whole("impl (A, B) {}").tree.types[0].form,
        TypeForm::Extension
    );
}

#[test]
fn functions_have_items_owners_and_flags() {
    let file = whole(
        "pub fn a() { fn b() {} } struct S; impl S { pub(crate) async fn c(&self) {} fn d() {} } \
         impl fmt::Display for S { fn e() {} } impl X for &mut Vec<S> { fn f() {} } \
         impl X for (A, B) { fn g() {} } pub trait T { fn h(); fn i() {} } \
         mod m { pub unsafe extern \"C\" fn j() {} } #[tokio::test] async fn k() {} \
         #[cfg(all(test, unix))] mod t { fn l() {} } #[cfg(not(test))] fn n() {}",
    );
    let names = file.functions();
    let owned: Vec<(&str, &str)> = names
        .iter()
        .map(|(name, owner)| (name.as_str(), owner.as_str()))
        .collect();
    assert_eq!(
        owned,
        [
            ("a", ""),
            ("b", "a"),
            ("c", "S"),
            ("d", "S"),
            ("e", "S"),
            ("f", "Vec"),
            ("g", "{"),
            ("h", "T"),
            ("i", "T"),
            ("j", "m"),
            ("k", ""),
            ("l", "t"),
            ("n", "")
        ]
    );
    let with = |flag| -> String {
        let functions = file.tree.functions.iter().zip(&names);
        functions
            .filter(|(mark, _)| mark.flags.has(flag))
            .map(|(_, (name, _))| name.as_str())
            .collect()
    };
    assert_eq!(with(FunctionFlags::PUBLIC), "acefghij");
    assert_eq!(with(FunctionFlags::ASYNC), "ck");
    assert_eq!(with(FunctionFlags::TEST), "kl");
    assert_eq!(with(FunctionFlags::NO_BODY), "h");
    let local: Vec<bool> = file
        .tree
        .functions
        .iter()
        .map(|mark| file.tree.items[mark.item as usize].is_local)
        .collect();
    assert_eq!(local.iter().filter(|&&is_local| is_local).count(), 1);
    assert!(local[1]);
}

#[test]
fn parameters_have_names_types_and_roles() {
    let file = whole(
        "fn f(&'a mut self, mut a: Vec<Vec<u8>>, (b, c): (u8, u8), _: &str) -> Option<u8> where A: B {}",
    );
    let marks: Vec<_> = file
        .tree
        .parameters
        .iter()
        .map(|mark| {
            (
                mark.name.map(|name| file.word(name)),
                mark.written.map(|span| file.span(span)),
                mark.kind,
            )
        })
        .collect();
    let of = |name: Option<&str>, written: Option<&str>, kind| {
        (name.map(str::to_owned), written.map(str::to_owned), kind)
    };
    assert_eq!(
        marks,
        [
            of(Some("self"), None, ParameterKind::Receiver),
            of(Some("a"), Some("Vec < Vec < u8 >>"), ParameterKind::Needed),
            of(None, Some("( u8 , u8 )"), ParameterKind::Needed),
            of(None, Some("& str"), ParameterKind::Needed),
        ]
    );
    let function = file.tree.functions[0];
    assert_eq!(function.parameters.len(), 4);
    assert_eq!(file.span(function.result.unwrap()), "Option < u8 >");
    // The names of a pattern are made in the body.
    assert_eq!(
        file.shape(),
        "Function:4[Block[Statement[Define=b Define=c]]]"
    );
    let foreign = whole("extern \"C\" { fn p(a: u8, ...); }");
    assert_eq!(foreign.tree.parameters[1].kind, ParameterKind::Rest);
}

#[test]
fn types_have_members_and_bases() {
    use TypeForm::{Alias, Choice, Extension, Interface, Record};

    let file = whole(
        "pub struct P<T: Ord = u8> where T: A { pub x: Vec<T>, y: [u8; N * 2] } struct Q(pub u8, P); \
         enum E { A = 1, B(u8), C { d: u8 } } union U { a: u8 } type W = P<Vec<u8>>; \
         trait R: A + 'static + B<C> { type I: A; const K: u8 = 1; } impl R for P {}",
    );
    let forms: Vec<TypeForm> = file.tree.types.iter().map(|mark| mark.form).collect();
    assert_eq!(
        forms,
        [Record, Record, Choice, Record, Alias, Interface, Extension]
    );
    let members = |index: usize| -> Vec<String> {
        let rows = file.tree.types[index].members.of(&file.tree.members);
        rows.iter()
            .map(|member| {
                let written = member.written.map(|span| file.span(span));
                format!("{} {}", file.word(member.name), written.unwrap_or_default())
            })
            .collect()
    };
    assert_eq!(members(0), ["x Vec < T >", "y [ u8 ; N * 2 ]"]);
    assert_eq!(members(1), ["u8 u8", "P P"]);
    assert_eq!(members(2), ["A ", "B ( u8 )", "C { d : u8 }"]);
    let variant = file.tree.types[2].members.start as usize;
    assert_eq!(file.tree.members[variant].kind, MemberKind::Variant);
    let bases = |index: usize| -> Vec<String> {
        let rows = file.tree.types[index].bases.of(&file.tree.bases);
        rows.iter().map(|&span| file.span(span)).collect()
    };
    assert_eq!(bases(5), ["A", "B < C >"]);
    assert_eq!(bases(6), ["R"]);
}

#[test]
fn items_have_a_kind_a_reach_and_a_signature() {
    use Visibility::{Package, Private, Public};

    let file = whole(
        "pub const A: u8 = 1; static mut B: u8 = 2; pub(super) mod m { const _: () = (); } \
         pub fn f<T>(a: T) -> u8 { const C: u8 = 1; struct D; 1 } pub(self) type G = u8;",
    );
    let items: Vec<_> = file
        .tree
        .items
        .iter()
        .map(|item| {
            let name = file.word(item.name);
            (
                name,
                item.kind,
                item.visibility,
                item.is_local,
                file.span(item.signature),
            )
        })
        .collect();
    let of = |name: &str, kind, visibility, is_local, signature: &str| {
        (
            name.to_owned(),
            kind,
            visibility,
            is_local,
            signature.to_owned(),
        )
    };
    assert_eq!(
        items,
        [
            of("A", ItemKind::Constant, Public, false, "pub const A : u8"),
            of("B", ItemKind::Variable, Private, false, "static mut B : u8"),
            of("m", ItemKind::Module, Package, false, "pub ( super ) mod m"),
            of(
                "f",
                ItemKind::Function,
                Public,
                false,
                "pub fn f < T > ( a : T ) -> u8"
            ),
            of("D", ItemKind::Type, Private, true, "struct D ;"),
            of(
                "G",
                ItemKind::Type,
                Private,
                false,
                "pub ( self ) type G = u8"
            ),
        ]
    );
}

#[test]
fn imports_are_one_mark_for_each_path() {
    let file = whole(
        "use a::b::{self, c as d, e::f, g::{h, *}, i}; pub use super::super::j; use k; \
         mod l; extern crate m as n; #[cfg(test)] use self::super::o::p; \
         #[path = \"q.rs\"] #[cfg(unix)] mod r { mod s; #[path = \"t\"] pub mod u; } fn v() { use w; }",
    );
    let imports: Vec<String> = file
        .tree
        .imports
        .iter()
        .map(|mark| {
            let names = mark.names.of(&file.tree.import_names).iter();
            let names: Vec<String> = names
                .map(|name| match name.here {
                    Some(here) => format!("{}={}", file.word(name.name), file.word(here)),
                    None => file.word(name.name),
                })
                .collect();
            format!(
                "{:?} {}{} {}{}^{} [{}] {}{}{}",
                mark.form,
                file.word(mark.token),
                mark.file
                    .map_or(String::new(), |own| format!(" {}", file.word(own))),
                mark.owner.map_or(String::new(), |own| {
                    format!("{}: ", file.word(file.tree.items[own as usize].name))
                }),
                file.segments(mark.path),
                mark.level,
                names.join(","),
                if mark.hands_on { "on" } else { "" },
                mark.here
                    .map_or(String::new(), |own| format!("={}", file.word(own))),
                if mark.kind == ImportKind::TestOnly {
                    "test"
                } else {
                    ""
                },
            )
        })
        .collect();
    assert_eq!(
        imports,
        [
            "Path use a b^0 [self,c=d] ",
            "Path use a b e^0 [f] ",
            "Path use a b g^0 [h,*] ",
            "Path use a b^0 [i] ",
            "Path use ^2 [j] on",
            "Path use ^0 [k] ",
            "Module mod l^0 [] ",
            "Package extern m^0 [] =n",
            "Path use self o^1 [p] test",
            "Module mod r: s^0 [] ",
            "Module mod \"t\" r: u^0 [] on",
            "Path use v: ^0 [w] ",
        ]
    );
}

#[test]
fn signs_that_close_two_lists_are_taken_apart() {
    whole("fn f() { let a: Vec<Vec<u8>>= b; let c: Vec<u8>= d; let e: A<B<C<u8>>>= g; }");
    whole("fn f(a: <<T as A>::B as C>::D) -> impl Fn(&dyn A) -> Box<dyn B + 'a> + Send {}");
    whole("struct S<const N: usize = { 1 + 1 }, T: A<B = C>>([T; N]);");
    assert_eq!(body("a as usize as Vec<Vec<u8>> >> b < c"), "Statement");
    assert_eq!(
        body("a::<Vec<u8>>(|x| x << 1)"),
        "Statement[Call:1[Closure:1[Condition[Statement[Define=x]]]]]"
    );
}

#[test]
fn a_header_ends_before_its_block() {
    assert_eq!(
        body("if a == B {} if (C { d }).e {}"),
        "If[Condition Block] If[Condition Block]"
    );
    assert_eq!(body("for i in 0.. {}"), "Loop[Condition[Define=i] Block]");
    assert_eq!(
        body("while { a } {}"),
        "Loop[Condition[Block[Statement]] Block]"
    );
    assert_eq!(
        body("match a { b => C { d }, }"),
        "Switch:1[Condition Arm:1[Condition[Define=b] Block[Statement]]]"
    );
    assert_eq!(body("if break {}"), "If[Condition[Break] Block]");
    assert_eq!(
        body("if x.any(|y| y) {}"),
        "If[Condition[Call:1[Closure:1[Condition[Statement[Define=y]]]]] Block]"
    );
}

#[test]
fn expressions_outside_of_bodies_are_kept() {
    let file = whole("fn f(a: [u8; if true { 1 } else { 2 }]) {} struct S { b: [u8; g()] }");
    assert_eq!(
        file.shape(),
        "Function:1[Block[Statement[If[Condition Block[Statement] Block+[Statement]]]]] \
         Statement[Call]"
    );
    assert_eq!(whole("const A: u8 = b(1);").shape(), "Statement[Call:1]");
}

#[test]
fn a_macro_in_a_function_is_closed() {
    let file = whole(
        "macro_rules! m { ($a:expr) => { fn hidden() { if true { 1 } } } } \
         fn f() { m!(if a { b() }); x::y! [c && d] }",
    );
    assert_eq!(
        file.shape(),
        "Function[Block[Statement[Call+] Statement[Call+]]]"
    );
    assert_eq!(file.tree.functions.len(), 1);
}

/// What a macro hides from the counts of a function is said by the function.
#[test]
fn a_function_says_what_its_macros_hide() {
    let hides = |body: &str| {
        let file = whole(&format!("fn f() {{ {body} }}"));
        file.tree.functions[0].flags.has(FunctionFlags::UNREAD_PART)
    };
    for body in [
        "select! { a = b => { if c { d } } }",
        "select! { a = b() => c, }",
        "m!(a, [match b {}])",
        "assert!(a && b)",
        "assert!(a() || !b)",
        "n!(a()?)",
        "join!(a.await)",
        "m! { fn g() {} }",
        "macro_rules! m { () => { return } }",
        "if a {} g(|x| m!(for y in x {}))",
    ] {
        assert!(hides(body), "{body}");
    }
    for body in [
        "m!(a, &&b, || c, |x| d)",
        "info!(?a, b = ?c)",
        "if a { m!(b == 1) }",
    ] {
        assert!(!hides(body), "{body}");
    }
    // The function around is not the one that hides it.
    let file = whole("fn a() { fn b() { m!(if c {}) } } fn d() -> [u8; m!(a?)];");
    let flags = file.tree.functions.iter();
    let flags = flags.map(|mark| mark.flags.has(FunctionFlags::UNREAD_PART));
    assert_eq!(flags.collect::<Vec<_>>(), [false, true, true]);
}

/// `cfg_x! { mod a; }` gives its items out.
#[test]
fn a_macro_between_items_can_hold_items() {
    let file = whole(
        "cfg_x! { mod a; #[test] fn b() { if c { 1 } } } \
         cfg_if! { if #[cfg(d)] { mod e; } else if #[cfg(f)] { use g::h; } else { fn i() {} } } \
         impl J { cfg_x! { pub fn k(&self) {} } } \
         thread_local! { static L: u8 = 1; static M: u8 = const { 2 } } \
         lazy_static! { static ref N: u8 = 3; } \
         #[cfg(test)] cfg_x! { fn o() {} } \
         cfg_y! { cfg_x! { type P = u8 } } \
         q! { a, 1 => [b; 2] }",
    );
    assert_eq!(
        file.shape(),
        "Statement[Call+] Function[Block[If[Condition Block[Statement]]]] \
         Statement[Call+] Function[Block] \
         Statement[Call+] Function:1[Block] \
         Statement[Call+] Statement Statement[Block[Statement]] \
         Statement[Call+] Statement \
         Statement[Call+] Function[Block] \
         Statement[Call+] Statement[Call+]"
    );
    assert_eq!(file.tree.imports.len(), 3);
    let is_test = |mark: &FunctionMark| mark.flags.has(FunctionFlags::TEST);
    let tests = file.tree.functions.iter().map(is_test);
    assert_eq!(tests.collect::<Vec<_>>(), [true, false, false, true]);
    assert_eq!(file.tree.literals.len(), 6);
    // A form that only the macro knows is a gap, and what follows is read.
    let gaps = read(b"m! { a: b; fn c() {} }").unwrap();
    assert_eq!(gaps.gaps(), ["a", ": b ;"]);
    assert_eq!(gaps.tree.functions.len(), 1);
}

#[test]
fn what_is_not_understood_is_a_gap() {
    let gaps = |text: &str| read(text.as_bytes()).unwrap().gaps();
    assert_eq!(gaps("fn a() {} x y z fn b() {}"), ["x", "y", "z"]);
    assert_eq!(gaps("fn a() { b c; d }"), ["c"]);
    assert_eq!(gaps("fn a() { b(c d, e) }"), ["d"]);
    assert_eq!(gaps("fn a() { b + ; }"), [";"]);
    assert_eq!(gaps("fn a() { b(c; }"), ["( c ;"]);
    assert_eq!(gaps("fn a() { \u{2192} }"), ["\u{2192}"]);
    assert_eq!(gaps("fn a() { \"b }"), ["\"b }", "{"]);
    assert_eq!(gaps("struct A { b }"), ["}"]);
    // The code behind a gap is read again.
    let file = read(b"fn a() { ??? } fn b() { if c {} }").unwrap();
    assert_eq!(file.functions().len(), 2);
    assert!(
        file.shape()
            .ends_with("Function[Block[If[Condition Block]]]")
    );
}

#[test]
fn each_missing_part_is_named() {
    for text in [
        "fn f(a) {}",
        "struct A<B { c: D }",
        "fn f() -> {}",
        "fn () {}",
        "const A = 1;",
        "fn f() { let = 1; }",
        "fn f() { match { } }",
        "fn f() { match a { b => , } }",
        "fn f() { a. }",
        "fn f() { a as ; }",
        "fn f() { |a }",
        "fn f() { || -> u8 1 }",
        "fn f() { for a {} }",
        "fn f() { if a b }",
        "use a::;",
        "impl A",
        "mod a",
        "#",
        "pub",
        "}",
    ] {
        assert!(!read(text.as_bytes()).unwrap().gaps().is_empty(), "{text}");
    }
}

#[test]
fn twice_the_text_costs_twice_the_steps() {
    let inputs = [
        "fn f() { if a { b(c) } }\n",
        "x.y(z)?;",
        "else if a { } ",
        "a && b || ",
        "if break {}",
        "let Some(a) = b(|c| c) else { return };",
        "{ ( [ ",
        ") ] } ",
        "A<B<",
        ">> ",
        "|a| ",
        "use a::{b, ",
        "#[a] ",
        "const unsafe async ",
        "r#\"\"##",
        "/* */ // \n",
        "'a 'b' ",
        "match x { ",
        "1..2.0.0.",
        "static ",
        "&&!-*",
    ];
    for around in [["", ""], ["fn f() { ", " }"], ["fn f() { x = ", "; }"]] {
        for piece in inputs {
            let steps = |count: usize| {
                let text = format!("{}{}{}", around[0], piece.repeat(count), around[1]);
                read(text.as_bytes()).map(|file| file.steps)
            };
            match (steps(5_000), steps(10_000)) {
                (Ok(once), Ok(twice)) => {
                    for (small, large) in once.into_iter().zip(twice) {
                        assert!(large * 10 <= small * 22, "{piece}: {small} {large}");
                    }
                }
                (Err(once), Err(twice)) => {
                    assert_eq!((once, twice), (Reason::TooDeep, Reason::TooDeep), "{piece}");
                }
                other => panic!("{piece}: {other:?}"),
            }
        }
    }
}

#[test]
fn deep_nesting_ends_in_a_reason() {
    let nested = |open: &str, close: &str, count: usize| {
        let text = format!(
            "fn f() {{ {}a{} }}",
            open.repeat(count),
            close.repeat(count)
        );
        read(text.as_bytes()).map(|file| file.gaps().len())
    };
    for (open, close) in [
        ("(", ")"),
        ("[", "]"),
        ("{", "}"),
        ("f(", ")"),
        ("|x| ", ""),
        ("if a {", "}"),
        ("match a { _ => ", "}"),
        ("return ", ""),
        ("loop { fn f() {", "} }"),
        ("let a: [u8; {", "}] = 1;"),
        ("async { S { a: ", "} }"),
    ] {
        assert_eq!(nested(open, close, 1_000), Err(Reason::TooDeep), "{open}");
    }
    for (open, close) in [("(", ")"), ("if a {", "}"), ("f(|x| {", "})")] {
        assert_eq!(nested(open, close, 40), Ok(0), "{open}");
    }
    let types = format!("type A = {}u8{};", "Vec<".repeat(1_000), ">".repeat(1_000));
    assert_eq!(read(types.as_bytes()).err(), Some(Reason::TooDeep));
    // A chain is no nesting.
    let chain = format!("fn f() {{ {} {{}} }}", "if a {} else ".repeat(5_000));
    assert_eq!(whole(&chain).tree.nodes.len(), 5_000 * 3 + 3);
    whole(&format!("fn f() {{ a{} }}", ".b(1)? + c".repeat(5_000)));
}

/// Damaged pieces of a text with all forms: no panic, no loop, and a sound tree.
#[test]
fn damaged_files_end_in_a_tree_or_a_reason() {
    let whole_file = include_bytes!("expressions.rs");
    let pieces: Vec<&[u8]> = whole_file.split_inclusive(|&byte| byte == b' ').collect();
    let mut random = Random::new(17);
    for _ in 0..3_000 {
        let start = random.below(u32::try_from(pieces.len()).unwrap()) as usize;
        let length = random.below(200) as usize;
        let mut text = pieces[start..(start + length).min(pieces.len())].concat();
        for _ in 0..random.below(4) {
            let place = random.below(u32::try_from(text.len()).unwrap()) as usize;
            let signs = b"{}()[]<>|\"'/;=!&\xff";
            if let (Some(byte), Some(sign)) = (text.get_mut(place), random.pick(signs)) {
                *byte = *sign;
            }
        }
        match read(&text) {
            Ok(file) => assert_eq!(file.tokens.kind.last(), Some(&TokenKind::End)),
            Err(reason) => {
                assert_eq!(reason, Reason::NotText);
                std::str::from_utf8(&text).unwrap_err();
            }
        }
    }
}
