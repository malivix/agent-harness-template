//! Functions, their owners and their names.

use super::super::super::super::facts::{FunctionFlags, ParameterKind, Visibility};
use super::{Read, read};

/// Each function as `owner.name`, with `!` when it has no body.
fn names(text: &str) -> Vec<String> {
    let read = read(text);
    assert_eq!(read.gaps(), 0, "{text}: {:?}", read.tree.gaps);
    let functions = read.tree.functions.iter();
    functions
        .map(|function| full_name(&read, function))
        .collect()
}

fn full_name(
    read: &Read<'_>,
    function: &super::super::super::super::facts::FunctionMark,
) -> String {
    let owner = function.owner.map(|owner| {
        let name = read.tree.items[owner as usize].name;
        format!("{}.", read.token(name))
    });
    let mark = if function.flags.has(FunctionFlags::NO_BODY) {
        "!"
    } else {
        ""
    };
    format!(
        "{}{}{mark}",
        owner.unwrap_or_default(),
        read.token(function.name)
    )
}

#[test]
fn a_function_has_a_name_and_an_owner() {
    for (text, wanted) in [
        ("function a() { function b() {} }", vec!["a", "a.b"]),
        ("const a = () => 1, b = function () {}", vec!["a", "b"]),
        ("const a = function b() {}", vec!["b"]),
        ("const a = f(() => 1)", vec![]),
        ("const a = function () {}.bind(b)", vec![]),
        ("const a = (() => 1)", vec![]),
        (
            "x = { a() {}, b: () => 1, get c() { return 1 }, async *d() {} }",
            vec!["a", "b", "c", "d"],
        ),
        (
            "class A { constructor() {} static b = () => 1; get() {} set = 1; #c() {} }",
            vec!["A.constructor", "A.b", "A.get", "A.#c"],
        ),
        ("const A = class { b() {} }", vec!["A.b"]),
        ("export default function () {}", vec!["default"]),
        ("export default class { a() {} }", vec!["default.a"]),
        ("function a(): void; function a() {}", vec!["a!", "a"]),
        ("interface A { b(): void; c: () => void }", vec!["A.b!"]),
        (
            "abstract class A { abstract b(): void; private async c() {} }",
            vec!["A.b!", "A.c"],
        ),
        ("namespace N { export function a() {} }", vec!["N.a"]),
        ("declare module 'm' { function a(): void }", vec!["'m'.a!"]),
        ("class A { static { function a() {} } }", vec!["A.a"]),
        (
            "class A { ['b']() {} 'c'() {} 1() {} }",
            vec!["A.[", "A.'c'", "A.1"],
        ),
        ("a ? (b) : c => d", vec![]),
        ("a ? (b): c => d : e", vec![]),
        (
            "const f = async <T,>(a: T): Promise<Map<A, B>> => { }",
            vec!["f"],
        ),
    ] {
        assert_eq!(names(text), wanted, "{text}");
    }
}

#[test]
fn each_closure_counts_apart() {
    for (text, wanted) in [
        ("f(() => () => 1)", 2),
        ("f(async a => a, function () {})", 2),
        ("a ? (b) : c => d", 1),
        ("a ? (b): c => d : e", 1),
        ("function f(a = () => 1) { return () => 2 }", 2),
        ("const a = () => 1", 0),
    ] {
        let read = read(text);
        assert_eq!(read.gaps(), 0, "{text}");
        assert_eq!(read.tree.closures.len(), wanted, "{text}");
        for closure in &read.tree.closures {
            let node = &read.tree.nodes[closure.node.0 as usize];
            assert_eq!(format!("{:?}", node.kind), "Closure", "{text}");
        }
    }
}

#[test]
fn marks_keep_their_nodes_when_a_ternary_goes_around_them() {
    let read = read("a((b) => c(b)) ? d : e");
    let nodes = &read.tree.nodes;
    let kind = |index: u32| format!("{:?}", nodes[index as usize].kind);
    assert_eq!(kind(read.tree.closures[0].node.0), "Closure");
    assert!(
        read.tree
            .calls
            .iter()
            .all(|call| kind(call.node.0) == "Call")
    );
}

#[test]
fn a_function_knows_its_parameters_and_its_result() {
    let read = read("function f(this: A, a: B, b?: C, c = 1, ...d: D[]): E | F {}");
    assert_eq!(read.gaps(), 0);
    let kinds: Vec<_> = read.tree.parameters.iter().map(|one| one.kind).collect();
    assert_eq!(
        kinds,
        [
            ParameterKind::Receiver,
            ParameterKind::Needed,
            ParameterKind::Optional,
            ParameterKind::Optional,
            ParameterKind::Rest,
        ]
    );
    let result = read.tree.functions[0].result.expect("it has a result");
    assert_eq!(read.bytes(result.first, result.last), "E | F");
    assert_eq!(read.tree.nodes[0].count, 5);
}

#[test]
fn only_what_other_files_see_is_public() {
    let public = |text: &str| -> Vec<String> {
        let read = read(text);
        let functions = read.tree.functions.iter();
        functions
            .filter(|function| function.flags.has(FunctionFlags::PUBLIC))
            .map(|function| read.token(function.name))
            .collect()
    };
    assert_eq!(public("export function a() {} function b() {}"), ["a"]);
    assert_eq!(public("export { a as b }; function a() {}"), ["a"]);
    assert_eq!(public("export default a; const a = () => 1"), ["a"]);
    assert_eq!(
        public("export class A { a() {} private b() {} protected c() {} #d() {} }"),
        ["a"]
    );
    assert_eq!(public("class A { a() {} }"), Vec::<String>::new());
    assert_eq!(public("export const a = { b() {} }"), Vec::<String>::new());
    assert_eq!(public("export function a() { function b() {} }"), ["a"]);
    // CommonJS.
    let four = "function a() {} function b() {} const c = () => 1; class D { d() {} }";
    for (text, wanted) in [
        ("module.exports = { a, D }", vec!["a", "d"]),
        ("module.exports = { x: a, b: 1, c() {} }", vec!["a"]),
        ("module.exports = a", vec!["a"]),
        ("module.exports.x = b; exports.y = c", vec!["b", "c"]),
        ("exports = module.exports = a", vec!["a"]),
        ("exports.x = exports.y = a", vec!["a"]),
        (
            "if (x) { module.exports = { ...{ a }, b } }",
            vec!["a", "b"],
        ),
        // Nobody knows which one comes out of a call.
        ("module.exports = wrap(a, [new D()])", vec!["a", "d"]),
        ("module.exports = x ? a : b", vec!["a", "b"]),
        (
            "module.exports = { x: () => a(b), y: function () { c() } }",
            vec![],
        ),
        (
            "module.exports = class extends D { x() { a() } }",
            vec!["x"],
        ),
        ("module.exports = { x: y.a, z: (b) => c }", vec![]),
        (
            "exports = { a }; module.a = b; a.exports = c; x = a",
            vec![],
        ),
        ("exports.x === a; exports.x += b", vec![]),
    ] {
        assert_eq!(public(&format!("{four} {text}")), wanted, "{text}");
    }
    let read = read("const a = exports.b = () => { }; const c = 1");
    let items: Vec<_> = read.tree.items.iter().map(|item| item.visibility).collect();
    assert_eq!(items, [Visibility::Public, Visibility::Private]);
    assert_eq!(public("module.exports = function a() {}"), ["a"]);
}
