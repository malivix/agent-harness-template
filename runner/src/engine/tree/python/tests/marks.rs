//! The marks: functions, items, members, parameters, calls, fields, imports and literals.

use super::super::super::super::facts::{
    Access, FunctionFlags, ImportKind, ItemKind, LiteralUse, MemberKind, ParameterKind, TypeForm,
    Visibility,
};
use super::{File, file};

const CLASS: &str = "\
class Table(Base, meta=M):
    limit: int = 3
    size = f(1)

    def __init__(self, rows: list[int], *rest, flag=True) -> None:
        self.rows = rows
        self.size = self.rows.count
        self.rows = []
        other.name = 1

    @staticmethod
    async def _make(first):
        def inner(): pass
        class Local:
            def run(self): pass
";

#[test]
fn functions_have_items_and_owners() {
    let file = file(CLASS);
    let tree = &file.tree;
    let functions: Vec<(&str, Option<&str>, FunctionFlags)> = tree
        .functions
        .iter()
        .map(|own| {
            let owner = own
                .owner
                .map(|item| file.text(tree.items[item as usize].name));
            assert_eq!(tree.items[own.item as usize].name, own.name);
            assert_eq!(tree.items[own.item as usize].span, own.span);
            (file.text(own.name), owner, own.flags)
        })
        .collect();
    let none = FunctionFlags::default();
    assert_eq!(
        functions,
        [
            ("__init__", Some("Table"), FunctionFlags::PUBLIC),
            (
                "_make",
                Some("Table"),
                FunctionFlags::ASYNC.with(FunctionFlags::STATIC_METHOD)
            ),
            ("inner", Some("_make"), none),
            ("run", Some("Local"), none),
        ]
    );
    let make = tree.functions[1];
    assert!(file.span(make.span).starts_with("async def _make"));
    assert!(file.span(make.span).ends_with("run(self): pass"));
    let result = tree.functions[0].result.map(|span| file.span(span));
    assert_eq!(result, Some("None"));
}

#[test]
fn items_say_what_others_rely_on() {
    use ItemKind::{Constant, Function, Type, Variable};
    use Visibility::{Private, Public};
    let text = "LIMIT: Final[int] = 3\nname = other = 1\nname = 2\n_own = 0\n\
                type Pair = tuple[int]\nfor row in x: pass\n\
                def f(a: int) -> str: b = 1\n";
    let file = file(text);
    let items: Vec<(ItemKind, Visibility, &str)> = file
        .tree
        .items
        .iter()
        .map(|item| (item.kind, item.visibility, file.span(item.signature)))
        .collect();
    assert_eq!(
        items,
        [
            (Constant, Public, "LIMIT: Final[int]"),
            (Variable, Public, "name"),
            (Variable, Public, "other"),
            (Variable, Private, "_own"),
            (Type, Public, "type Pair = tuple[int]"),
            (Function, Public, "def f(a: int) -> str"),
        ]
    );
    assert_eq!(file.span(file.tree.items[1].span), "name = other = 1");
    let local: Vec<bool> = super::file(CLASS)
        .tree
        .items
        .iter()
        .map(|item| item.is_local)
        .collect();
    assert_eq!(local, [false, false, false, true, true, true]);
}

#[test]
fn classes_have_members_and_bases() {
    let file = file(CLASS);
    let table = file.tree.types[0];
    assert_eq!(table.form, TypeForm::Record);
    let bases = table.bases.of(&file.tree.bases).iter();
    assert_eq!(
        bases.map(|&base| file.span(base)).collect::<Vec<_>>(),
        ["Base"]
    );
    assert_eq!(
        members(&file, 0),
        [
            ("limit", Some("int"), MemberKind::Field),
            ("size", None, MemberKind::Field),
            ("rows", None, MemberKind::Field),
        ]
    );
}

fn members<'a>(file: &'a File<'_>, row: usize) -> Vec<(&'a str, Option<&'a str>, MemberKind)> {
    let members = file.tree.types[row].members.of(&file.tree.members).iter();
    members
        .map(|own| {
            let written = own.written.map(|span| file.span(span));
            (file.text(own.name), written, own.kind)
        })
        .collect()
}

#[test]
fn the_bases_say_what_a_class_is() {
    use TypeForm::{Choice, Interface, Record};
    let text = "class A(enum.Enum):\n  X = 1\n  y: int\nclass B(Protocol[T]): pass\n\
                class C(typing.Protocol):\n  class D: z = 1\n  w = 2\n";
    let file = file(text);
    let forms: Vec<TypeForm> = file.tree.types.iter().map(|own| own.form).collect();
    assert_eq!(forms, [Choice, Interface, Interface, Record]);
    assert_eq!(
        members(&file, 0),
        [
            ("X", None, MemberKind::Variant),
            ("y", Some("int"), MemberKind::Field)
        ]
    );
    assert_eq!(members(&file, 2), [("w", None, MemberKind::Field)]);
    assert_eq!(members(&file, 3), [("z", None, MemberKind::Field)]);
}

#[test]
fn parameters_have_roles() {
    use ParameterKind::{Needed, Optional, Receiver, Rest};
    let kinds = |text: &str| -> Vec<(String, Option<String>, ParameterKind)> {
        let file = file(text);
        let own = file.tree.functions[0].parameters;
        let own = own.of(&file.tree.parameters).iter();
        own.map(|one| {
            let written = one.written.map(|span| file.span(span).to_owned());
            (file.text(one.name.unwrap()).to_owned(), written, one.kind)
        })
        .collect()
    };
    let one = |name: &str, written: Option<&str>, kind| {
        (name.to_owned(), written.map(str::to_owned), kind)
    };
    assert_eq!(
        kinds("def f(a, /, b: int, c=1, *d: *T, e: x.Y = 2, **g): pass"),
        [
            one("a", None, Needed),
            one("b", Some("int"), Needed),
            one("c", None, Optional),
            one("d", Some("*T"), Rest),
            one("e", Some("x.Y"), Optional),
            one("g", None, Rest),
        ]
    );
    assert_eq!(kinds("class A:\n  def f(self, a): pass")[0].2, Receiver);
    assert_eq!(
        kinds("class A:\n  @staticmethod\n  def f(a): pass")[0].2,
        Needed
    );
    assert_eq!(kinds("class A:\n  def f(*a): pass")[0].2, Rest);
}

#[test]
fn only_names_that_a_test_runner_takes_are_tests() {
    for (text, wanted) in [
        ("def test_a(): pass", true),
        ("def testA(): pass", true),
        ("class T:\n  def test(self): pass", true),
        ("def testing(): pass", false),
        ("def latest_a(): pass", false),
    ] {
        let is_test = file(text).tree.functions[0].flags.has(FunctionFlags::TEST);
        assert_eq!(is_test, wanted, "{text}");
    }
}

#[test]
fn calls_know_their_names_and_arguments() {
    let text = "def f():\n  for a in g():\n    x.y(1, *b, key=[c(2)], **d)\n  \
                while h(): (a\n   .i)(j)\n  await k.l().m(n for n in o(p(n) for n in q))\n";
    let file = file(text);
    let calls: Vec<String> = file
        .tree
        .calls
        .iter()
        .map(|call| {
            assert_eq!(call.function, Some(0));
            let callee = call.callee.of(&file.tree.segments).iter();
            let first = call.is_partial.then_some("?");
            let shown: Vec<&str> = first
                .into_iter()
                .chain(callee.map(|&own| file.text(own)))
                .collect();
            let arguments = call.arguments.of(&file.tree.arguments).iter();
            let arguments: Vec<String> = arguments
                .map(|own| {
                    let name = own
                        .name
                        .map_or(String::new(), |name| format!("{}~", file.text(name)));
                    name + file.span(own.value)
                })
                .collect();
            let mark = if call.is_awaited { "!" } else { "" };
            format!(
                "{mark}{} {}({})",
                call.loop_depth,
                shown.join("."),
                arguments.join(" | ")
            )
        })
        .collect();
    assert_eq!(
        calls,
        [
            "0 g()",
            "1 x.y(1 | *b | key~[c(2)] | **d)",
            "1 c(2)",
            "1 h()",
            "1 a.i(j)",
            "0 k.l()",
            "!0 ?.m(n for n in o(p(n) for n in q))",
            "0 o(p(n) for n in q)",
            "1 p(n)",
        ]
    );
}

#[test]
fn fields_are_read_or_written() {
    use Access::{Read, ReadWrite, Write};
    let text = "a.b.c = d.e\na.f += g().h\na.i.j()\ndel k.l\nm[0].n\nfor o.p in q: pass\n";
    let file = file(text);
    let fields: Vec<(&str, &str, Access)> = file
        .tree
        .field_uses
        .iter()
        .map(|own| (file.span(own.receiver), file.text(own.field), own.access))
        .collect();
    assert_eq!(
        fields,
        [
            ("a", "b", Read),
            ("a.b", "c", Write),
            ("d", "e", Read),
            ("a", "f", ReadWrite),
            ("g()", "h", Read),
            ("a", "i", Read),
            ("k", "l", Write),
            ("m[0]", "n", Read),
            ("o", "p", Write),
        ]
    );
}

#[test]
fn imports_know_when_they_count() {
    use ImportKind::{Late, Normal, TypeOnly};
    let text = "import a.b as c, d\nfrom ...e.f import g as h, i\nfrom .... import *\n\
                if typing.TYPE_CHECKING:\n  import j\nelse:\n  import k\n\
                def l():\n  from m import n\nclass o:\n  import p\n\
                lazy import q.r as s, t; lazy from .u import (v as w, x)\nlazy = lazy\n";
    let file = file(text);
    let imports: Vec<(String, String, u16, ImportKind, bool)> = file
        .tree
        .imports
        .iter()
        .map(|own| {
            let path = own.path.of(&file.tree.segments).iter();
            let path: Vec<&str> = path.map(|&one| file.text(one)).collect();
            let new_name = own
                .here
                .map_or(String::new(), |here| format!("~{}", file.text(here)));
            let names = own.names.of(&file.tree.import_names).iter();
            let names: Vec<String> = names
                .map(|one| {
                    let here = one
                        .here
                        .map_or(String::new(), |here| format!("~{}", file.text(here)));
                    file.text(one.name).to_owned() + &here
                })
                .collect();
            (
                path.join(".") + &new_name,
                names.join(" "),
                own.level,
                own.kind,
                own.hands_on,
            )
        })
        .collect();
    let one = |path: &str, names: &str, level, kind, hands_on| {
        (path.to_owned(), names.to_owned(), level, kind, hands_on)
    };
    assert_eq!(
        imports,
        [
            one("a.b~c", "", 0, Normal, true),
            one("d", "", 0, Normal, true),
            one("e.f", "g~h i", 3, Normal, true),
            one("", "*", 4, Normal, true),
            one("j", "", 0, TypeOnly, true),
            one("k", "", 0, Normal, true),
            one("m", "n", 0, Late, false),
            one("p", "", 0, Normal, false),
            one("q.r~s", "", 0, Late, true),
            one("t", "", 0, Late, true),
            one("u", "v~w x", 1, Late, true),
        ]
    );
    let owners = file.tree.imports.iter().map(|own| own.owner);
    let owners = owners.map(|own| own.map(|own| file.text(file.tree.items[own as usize].name)));
    let owners: Vec<Option<&str>> = owners.collect();
    assert_eq!(owners[5..8], [None, Some("l"), Some("o")]);
}

#[test]
fn only_a_whole_side_is_compared() {
    use LiteralUse::{Compared, Expected, Key, Other};
    for (text, wanted) in [
        ("a == 1 + b", Other),
        ("a + 1 == b", Other),
        ("a == -1", Compared),
        ("-1 == a", Compared),
        ("-1 + b == a", Other),
        ("a == -1 + b", Other),
        ("a < 1 and b", Compared),
        ("a or 1 not in b", Compared),
        ("f(a + 1)", Other),
        ("assert a == 1 + b", Other),
        ("assert a and (b == -1)", Expected),
        ("{-1: a}", Key),
    ] {
        let file = file(text);
        assert_eq!(file.tree.literals[0].usage, wanted, "{text}");
    }
}

#[test]
fn literals_know_their_use() {
    use LiteralUse::{Built, Compared, Expected, Key, Other, Passed, Pattern};
    let text = "a = 1\nf(2, k=3)\nb[4:5]\n{'6': 7, 8: [9]}\n(10, 11)\n(12)\nif c == 13 != 14: pass\n\
                assert c == 15, 16\nself.assertEqual(c, 17)\nd < '18' '19'\n20 in e\nf'{21}'\n\
                match g:\n  case 22 | {23: '24'}: pass\n";
    let file = file(text);
    let found: Vec<(&str, LiteralUse)> = file
        .tree
        .literals
        .iter()
        .map(|own| (file.text(own.token), own.usage))
        .collect();
    assert_eq!(
        found,
        [
            ("1", Other),
            ("2", Passed),
            ("3", Passed),
            ("4", Key),
            ("5", Key),
            ("'6'", Key),
            ("7", Built),
            ("8", Key),
            ("9", Built),
            ("10", Built),
            ("11", Built),
            ("12", Other),
            ("13", Compared),
            ("14", Compared),
            ("15", Expected),
            ("16", Other),
            ("17", Expected),
            ("'18'", Compared),
            ("'19'", Compared),
            ("20", Compared),
            ("f'", Other),
            ("21", Other),
            ("22", Pattern),
            ("23", Pattern),
            ("'24'", Pattern),
        ]
    );
}

#[test]
fn closures_keep_their_node_when_a_ternary_goes_around_them() {
    let file = file("def f():\n  g((lambda: h((lambda: a) if b else c)) if d else e)\nlambda: 1");
    let closures: Vec<(&str, Option<u32>)> = file
        .tree
        .closures
        .iter()
        .map(|own| {
            let node = file.tree.nodes[own.node.index()];
            assert_eq!(node.kind, super::NodeKind::Closure);
            assert_eq!(node.token, own.span.first);
            (file.span(own.span), own.function)
        })
        .collect();
    assert_eq!(
        closures,
        [
            ("lambda: h((lambda: a) if b else c)", Some(0)),
            ("lambda: a", Some(0)),
            ("lambda: 1", None),
        ]
    );
}
