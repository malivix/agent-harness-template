//! What is written beside the nodes.

use super::super::super::super::facts::{
    Access, FunctionFlags, ItemKind, LiteralUse, ParameterKind, TypeForm, Visibility,
};
use super::{Parsed, body, parse};

/// The owner of each function by its name, or "".
fn owners(parsed: &Parsed) -> Vec<(&str, &str)> {
    let items = &parsed.tree.items;
    let functions = parsed.tree.functions.iter().map(|function| {
        let item = items[function.item as usize];
        assert_eq!((item.name, item.owner), (function.name, function.owner));
        assert_eq!(item.kind, ItemKind::Function);
        let owner = function.owner.map(|owner| items[owner as usize].name);
        let owner = owner.map_or("", |name| parsed.token(name));
        (parsed.token(function.name), owner)
    });
    functions.collect()
}

#[test]
fn a_method_belongs_to_the_type_of_its_receiver() {
    use TypeForm::{Extension, Record};
    let parsed = parse(
        "type A struct{}\nfunc (a *A) x() {}\nfunc (B[K, V]) y() {}\nfunc (b *(B[K, V])) z() {}\n\
         type B[K, V any] struct{}\nfunc (B[_, _]) w() {}\nfunc v() {}",
    );
    let expected = [("x", "A"), ("y", "B"), ("z", "B"), ("w", "B"), ("v", "")];
    assert_eq!(owners(&parsed), expected);
    let forms: Vec<TypeForm> = parsed.tree.types.iter().map(|own| own.form).collect();
    // A type that was not declared above gets one block of more methods.
    assert_eq!(forms, [Record, Extension, Record]);
    let functions = parsed.tree.functions.iter();
    let rows: Vec<Option<u32>> = functions.map(|own| own.owner).collect();
    assert_eq!(rows, [Some(0), Some(2), Some(2), Some(5), None]);
}

/// Name, type and role of the parameters of a function.
fn parameters(parsed: &Parsed, row: usize) -> Vec<(&str, &str, ParameterKind)> {
    let own = parsed.tree.functions[row].parameters;
    let own = own.of(&parsed.tree.parameters).iter();
    own.map(|own| {
        let name = own.name.map_or("", |name| parsed.token(name));
        (name, parsed.span(own.written.unwrap()), own.kind)
    })
    .collect()
}

#[test]
fn functions_know_their_parts() {
    use ParameterKind::{Needed, Receiver, Rest};
    let parsed = parse(
        "func (t T) M(a, b int, c ...string) (int, error) { return 1, nil }\n\
         func f(int, p.T, []x, y[z])\n\
         func g[K any, V int | ~string](m map[K]V, n [4]int, f func(a int)) *T {}",
    );
    let functions = &parsed.tree.functions;
    assert_eq!(parsed.span(functions[0].result.unwrap()), "(int, error)");
    assert_eq!(parsed.span(functions[2].result.unwrap()), "*T");
    assert_eq!(functions[1].result, None);
    assert_eq!(functions[0].flags, FunctionFlags::PUBLIC);
    assert_eq!(functions[1].flags, FunctionFlags::NO_BODY);
    assert_eq!(functions[2].flags, FunctionFlags::default());
    let item = parsed.tree.items[functions[0].item as usize];
    assert_eq!(
        parsed.span(item.signature),
        "func (t T) M(a, b int, c ...string) (int, error)"
    );
    assert_eq!(item.span, functions[0].span);
    assert!(parsed.span(item.span).ends_with("nil }"));
    assert_eq!(
        parameters(&parsed, 0),
        [
            ("t", "T", Receiver),
            ("a", "int", Needed),
            ("b", "int", Needed),
            ("c", "...string", Rest)
        ]
    );
    assert_eq!(
        parameters(&parsed, 1),
        ["int", "p.T", "[]x", "y[z]"].map(|written| ("", written, Needed))
    );
    assert_eq!(
        parameters(&parsed, 2),
        [
            ("m", "map[K]V", Needed),
            ("n", "[4]int", Needed),
            ("f", "func(a int)", Needed)
        ]
    );
}

#[test]
fn tests_are_known_by_name_and_parameter() {
    let is_test = |text: &str| {
        let parsed = parse(text);
        parsed.tree.functions[0].flags.has(FunctionFlags::TEST)
    };
    for text in [
        "func TestA(t *testing.T) {}",
        "func Test_a(t *testing.T) {}",
        "func TestMain(m *testing.M) {}",
        "func BenchmarkA(b *testing.B) {}",
        "func FuzzA(f *testing.F) {}",
        "func ExampleA() {}",
    ] {
        assert!(is_test(text), "{text}");
    }
    for text in [
        "func Testable(t *testing.T) {}",
        "func TestA(t *other.T) {}",
        "func TestA(a int) {}",
        "func ExampleConfig() Config {}",
        "func (s *S) TestA(t *testing.T) {}",
    ] {
        assert!(!is_test(text), "{text}");
    }
}

#[test]
fn items_are_what_other_code_can_name() {
    use ItemKind::{Constant, Function, Type, Variable};
    use Visibility::{Package, Private, Public};
    let parsed = parse(
        "package p\nconst A, b = 1, 2\nvar (\n\tc, D int = 1, 2\n\t_ I = nil\n)\n\
         type (\n\te = int\n)\n\
         func f() { var x = 1; type y struct{}; _ = func() { type z int } }",
    );
    let items = &parsed.tree.items;
    let found = items.iter().map(|item| {
        let name = parsed.token(item.name);
        (name, item.kind, item.visibility, item.owner)
    });
    assert_eq!(
        found.collect::<Vec<_>>(),
        [
            ("A", Constant, Public, None),
            ("b", Constant, Package, None),
            ("c", Variable, Package, None),
            ("D", Variable, Public, None),
            ("e", Type, Package, None),
            ("f", Function, Package, None),
            ("y", Type, Private, Some(5)),
            ("z", Type, Private, Some(5)),
        ]
    );
    assert!(items[..6].iter().all(|item| !item.is_local));
    assert!(items[6..].iter().all(|item| item.is_local));
    let spans = |row: usize| {
        let item = items[row];
        (parsed.span(item.signature), parsed.span(item.span))
    };
    assert_eq!(spans(0), ("A", "const A, b = 1, 2"));
    assert_eq!(spans(2), ("c, D int", "c, D int = 1, 2"));
    assert_eq!(spans(3), ("D int", "c, D int = 1, 2"));
    assert_eq!(spans(4), ("e = int", "e = int"));
}

#[test]
fn types_list_their_members_and_bases() {
    let parsed = parse(
        "type S struct {\n\ta, b int `tag`\n\t*p.Base\n\tList[int]\n\tc [2]int\n\
         \td struct{ x int }\n}\n\
         type I interface {\n\tio.Reader\n\tM(x int) error\n\t~int | string\n}\n\
         type A = S\ntype N int\ntype G[P any, Q int] []P\ntype H [n]int\ntype K [n * 2]int\n\
         type L[P *C,] int\ntype O [2]struct{ y int }",
    );
    let types = &parsed.tree.types;
    let members = |row: usize| -> Vec<&str> {
        let own = types[row].members.of(&parsed.tree.members).iter();
        own.map(|member| parsed.token(member.name)).collect()
    };
    let bases = |row: usize| -> Vec<&str> {
        let own = types[row].bases.of(&parsed.tree.bases).iter();
        own.map(|&base| parsed.span(base)).collect()
    };
    assert_eq!(types.len(), 9);
    assert_eq!(types[0].form, TypeForm::Record);
    assert_eq!(members(0), ["a", "b", "*", "List", "c", "d"]);
    assert_eq!(bases(0), ["*p.Base", "List[int]"]);
    assert_eq!(types[1].form, TypeForm::Interface);
    assert_eq!(bases(1), ["io.Reader"]);
    assert!(types[1].members.is_empty());
    for own in &types[2..] {
        assert_eq!(own.form, TypeForm::Alias);
        assert!(own.members.is_empty() && own.bases.is_empty());
    }
    let written = parsed.tree.members.iter();
    let written: Vec<&str> = written
        .map(|member| parsed.span(member.written.unwrap()))
        .collect();
    assert_eq!(
        written,
        [
            "int",
            "int",
            "*p.Base",
            "List[int]",
            "[2]int",
            "struct{ x int }"
        ]
    );
    assert_eq!(owners(&parsed), [("M", "I")]);
    assert!(
        parsed.tree.functions[0]
            .flags
            .has(FunctionFlags::NO_BODY.with(FunctionFlags::PUBLIC))
    );
}

#[test]
fn closures_know_the_function_around_them() {
    let parsed = parse("var a = func() { }\nfunc f() { g(func() int { return h(func() {}) }) }");
    let closures = parsed.tree.closures.iter().map(|closure| {
        let node = parsed.tree.nodes[closure.node.index()];
        assert_eq!(node.token, closure.span.first);
        (parsed.span(closure.span), closure.function)
    });
    assert_eq!(
        closures.collect::<Vec<_>>(),
        [
            ("func() { }", None),
            ("func() int { return h(func() {}) }", Some(0)),
            ("func() {}", Some(0)),
        ]
    );
}

#[test]
fn imports_keep_their_path_and_their_name_here() {
    let parsed = parse("import \"a/b\"\nimport (\n\t. \"c\"\n\t_ \"d\"\n\n\tx \"e\"; \"f\"\n)");
    let imports = parsed.tree.imports.iter().map(|import| {
        let path = import.path.of(&parsed.tree.segments);
        assert_eq!(path.len(), 1);
        let names = import.names.of(&parsed.tree.import_names).iter();
        let names = names.map(|own| {
            let here = own.here.map_or("", |here| parsed.token(here));
            (parsed.token(own.name), here)
        });
        let names: Vec<(&str, &str)> = names.collect();
        (parsed.token(import.token), parsed.token(path[0]), names)
    });
    assert_eq!(
        imports.collect::<Vec<_>>(),
        [
            ("import", "\"a/b\"", vec![]),
            (".", "\"c\"", vec![(".", "")]),
            ("_", "\"d\"", vec![("\"d\"", "_")]),
            ("x", "\"e\"", vec![("\"e\"", "x")]),
            ("\"f\"", "\"f\"", vec![]),
        ]
    );
    assert_eq!(parsed.tree.literals, [], "a path is no literal");
}

/// Callee, whether a part of it has no name, and arguments of each call.
fn calls(parsed: &Parsed) -> Vec<(String, bool, Vec<&str>)> {
    let calls = parsed.tree.calls.iter().map(|call| {
        let callee = call.callee.of(&parsed.tree.segments).iter();
        let callee: Vec<&str> = callee.map(|&name| parsed.token(name)).collect();
        let arguments = call.arguments.of(&parsed.tree.arguments).iter();
        let arguments = arguments.map(|own| parsed.span(own.value)).collect();
        (callee.join("."), call.is_partial, arguments)
    });
    calls.collect()
}

#[test]
fn calls_name_what_they_call() {
    let parsed = body(
        "a.b.c(x, y+1, zs...)\nf(1).g(h())\n(p.q)()\n(*r).s()\nl[0]()\nt[int, string]()\n\
         u.v[int, w.x](1)\nfunc() {}()\n[]byte(z)",
    );
    let expected = [
        ("a.b.c", false, vec!["x", "y+1", "zs"]),
        ("f", false, vec!["1"]),
        ("g", true, vec!["h()"]),
        ("h", false, vec![]),
        ("p.q", false, vec![]),
        ("s", true, vec![]),
        ("", true, vec![]),
        ("t", false, vec![]),
        ("u.v", false, vec!["1"]),
        ("", true, vec![]),
        ("", true, vec!["z"]),
    ];
    let expected = expected.map(|(name, partial, own)| (name.to_owned(), partial, own));
    assert_eq!(calls(&parsed), expected);
    let fields: Vec<&str> = parsed
        .tree
        .field_uses
        .iter()
        .map(|own| parsed.token(own.field))
        .collect();
    assert_eq!(fields, ["b"], "what is called is no field");
    let mut functions = parsed.tree.calls.iter().map(|call| call.function);
    assert!(functions.all(|function| function == Some(0)));
}

#[test]
fn calls_count_the_loops_that_repeat_them() {
    let parsed = body(
        "for a(); b(); c() { d(); for e() { f(func() { g() }) } }\n\
         for range h() { i() }\nj()",
    );
    let depths = parsed.tree.calls.iter().map(|call| {
        let name = parsed.tree.nodes[call.node.index()].token;
        (parsed.token(name), call.loop_depth)
    });
    assert_eq!(
        depths.collect::<Vec<_>>(),
        [
            ("a", 0),
            ("b", 1),
            ("c", 1),
            ("d", 1),
            ("e", 2),
            ("f", 2),
            ("g", 2),
            ("h", 0),
            ("i", 1),
            ("j", 0),
        ]
    );
}

#[test]
fn fields_are_read_and_written() {
    use Access::{Read, ReadWrite, Write};
    let parsed = body(
        "a.b.c = d.e\nx.n++\ny.m += 1\nf().g[0] = 1\nh.call(i.j)\nz := &p.T{k: 1}\n\
         q.r, s = 1, 2\nvar v p.T\nswitch w.o.(type) { case p.U: }",
    );
    let uses = parsed.tree.field_uses.iter().map(|own| {
        let field = parsed.token(own.field);
        (parsed.span(own.receiver), field, own.access)
    });
    assert_eq!(
        uses.collect::<Vec<_>>(),
        [
            ("a", "b", Read),
            ("a.b", "c", Write),
            ("d", "e", Read),
            ("x", "n", ReadWrite),
            ("y", "m", ReadWrite),
            ("f()", "g", Read),
            ("i", "j", Read),
            ("q", "r", Write),
            ("w", "o", Read),
        ]
    );
}

#[test]
fn only_a_whole_side_is_compared() {
    use LiteralUse::{Compared, Other};
    for (text, wanted) in [
        ("x = b == 1 + c", Other),
        ("x = b + 1 == c", Other),
        ("x = b == -1", Compared),
        ("x = -1 == b", Compared),
        ("x = b < 1 && c", Compared),
    ] {
        let parsed = body(text);
        assert_eq!(parsed.tree.literals[0].usage, wanted, "{text}");
    }
}

/// As `go/parser` decides it: what can only be a type makes a list of it.
#[test]
fn a_bracket_behind_a_new_type_is_a_list_or_a_length() {
    for (text, is_list) in [
        ("type A[P (*int),] int", true),
        ("type A[P (int), Q any] int", true),
        ("type A[P (interface{})] int", true),
        ("type A[P *int,] int", true),
        ("type A[P *C | ~int] int", true),
        ("type A[P *struct{}] int", true),
        ("type A[P *[]int] int", true),
        ("type A[P any] int", true),
        ("type A [n * 2]int", false),
        ("type A [n * f(1, 2)]int", false),
        ("type A [n * C | D]int", false),
        ("type A [n(2)]int", false),
        ("type A [n]int", false),
        ("type A [n * (m)]int", false),
    ] {
        let parsed = parse(&format!("package p\n{text}\n"));
        assert_eq!(parsed.tree.gaps, [], "{text}");
        assert_eq!(parsed.list_of_types(), is_list, "{text}");
    }
}

#[test]
fn literals_know_their_use() {
    use LiteralUse::{Built, Compared, Expected, Key, Other, Passed, Pattern};
    let parsed = body(
        "if a == 1 || \"b\" != c || d+2 > 3 { }\nf(4, -5, 6+7)\nx := []int{8, 9: 10, -11: 12}\n\
         y[13] = 14\nswitch z { case 15, 'q': }\nassert.Equal(t, 16, w, \"m\")\n\
         assert.True(t, v, \"n\")",
    );
    let found = parsed.tree.literals.iter();
    let found = found.map(|own| (parsed.token(own.token), own.usage));
    assert_eq!(
        found.collect::<Vec<_>>(),
        [
            ("1", Compared),
            ("\"b\"", Compared),
            ("2", Other),
            ("3", Compared),
            ("4", Passed),
            ("5", Passed),
            ("6", Other),
            ("7", Other),
            ("8", Built),
            ("9", Key),
            ("10", Built),
            ("11", Key),
            ("12", Built),
            ("13", Key),
            ("14", Other),
            ("15", Pattern),
            ("'q'", Pattern),
            ("16", Expected),
            ("\"m\"", Passed),
            ("\"n\"", Passed),
        ]
    );
}
