//! Calls, imports, literals, types and uses of fields.

use super::super::super::super::facts::{
    Access, ImportKind, LiteralUse, Node, Rows, SourceLanguage, TypeForm,
};
use super::{Read, read, try_read};

fn sound(text: &str) -> Read<'_> {
    let read = read(text);
    assert_eq!(
        read.gaps(),
        0,
        "{text}: {:?} {:?}",
        read.tokens.gaps,
        read.tree.gaps
    );
    read
}

fn range(rows: Rows) -> std::ops::Range<usize> {
    rows.start as usize..rows.end as usize
}

#[test]
fn a_call_has_its_names_and_arguments() {
    for (text, wanted) in [
        ("a.b.c(1, 2)", vec!["a.b.c 2"]),
        ("a?.b!(1)", vec!["a.b 1"]),
        ("(a.b)(1)", vec!["a.b 1"]),
        ("a().b()", vec!["a 0", "?b 0"]),
        ("a[0](1)", vec!["? 1"]),
        ("import.meta.a()", vec!["?a 0"]),
        ("new A.B", vec!["A.B 0"]),
        ("a<B<C>>(d)", vec!["a 1"]),
        ("a<<T>(b: T) => T>(c)", vec!["a 1"]),
        ("super(1); this.a()", vec!["super 1", "this.a 0"]),
        ("(a as B)(1)", vec!["? 1"]),
        ("@a.b(1) class C {}", vec!["a.b 1"]),
        ("f(...a,)", vec!["f 1"]),
    ] {
        let read = sound(text);
        let calls: Vec<String> = (read.tree.calls.iter())
            .map(|call| {
                let names = &read.tree.segments[range(call.callee)];
                let names: Vec<String> = names.iter().map(|&name| read.token(name)).collect();
                let start = if call.is_partial { "?" } else { "" };
                format!("{start}{} {}", names.join("."), call.arguments.len())
            })
            .collect();
        assert_eq!(calls, wanted, "{text}");
    }
}

#[test]
fn a_call_with_new_is_marked() {
    for (text, wanted) in [
        ("new A(b())", vec![true, false]),
        ("new A", vec![true]),
        ("new A().b()", vec![true, false]),
        ("new (a.b)(1)", vec![true]),
        ("new (a())(1)", vec![false, true]),
        (
            "new class extends A(B) { c() { d(); } }(1)",
            vec![false, false, true],
        ),
        ("a.new(1)", vec![false]),
    ] {
        let read = sound(text);
        let calls = read.tree.calls.iter();
        let calls: Vec<bool> = calls
            .map(|call| read.tree.nodes[call.node.index()].has(Node::NEW))
            .collect();
        assert_eq!(calls, wanted, "{text}");
    }
}

#[test]
fn a_call_knows_its_loops_and_whether_it_is_awaited() {
    let read = sound("for (a of b()) { while (c()) await d(); } await (e()).f");
    let calls: Vec<_> = (read.tree.calls.iter())
        .map(|call| (call.loop_depth, call.is_awaited))
        .collect();
    assert_eq!(calls, [(0, false), (2, false), (2, true), (0, false)]);
    for (text, wanted) in [
        ("await (g())", vec![true]),
        ("await (g() as any)", vec![true]),
        ("await ((g)())!", vec![true]),
        ("await new P(1)", vec![true]),
        ("await new (g())", vec![false, true]),
        ("await (!g())", vec![false]),
        ("await (g(), a)", vec![false]),
        ("await (a || g())", vec![false]),
        ("await new P(1).a", vec![false]),
    ] {
        let awaited = sound(text);
        let awaited = awaited.tree.calls.iter().map(|call| call.is_awaited);
        assert_eq!(awaited.collect::<Vec<_>>(), wanted, "{text}");
    }
}

/// Only TypeScript gives types to a call. JavaScript compares there.
#[test]
fn javascript_has_no_types_in_a_call() {
    let calls = |language, text: &str| {
        let read = try_read(language, text.as_bytes()).unwrap();
        assert_eq!(read.gaps(), 0, "{text}");
        let calls = read.tree.calls.iter();
        let calls = calls.map(|call| {
            let name = read.tree.nodes[call.node.index()].token;
            format!("{} {}", read.token(name), call.arguments.len())
        });
        calls.collect::<Vec<_>>()
    };
    for (text, wanted) in [
        ("assert(lo < hi, hi > (max));", vec!["assert 2"]),
        ("min(a.x < b.x, c.y > (d.y + 1))", vec!["min 2"]),
        ("z(i < 1, 2 > (q))", vec!["z 2"]),
        ("a < b, c > (d)", vec![]),
        ("new A < b > (c)", vec!["A 0"]),
    ] {
        assert_eq!(calls(SourceLanguage::JavaScript, text), wanted, "{text}");
    }
    for language in [SourceLanguage::TypeScript, SourceLanguage::Script] {
        assert_eq!(calls(language, "f(a < b, c > (d))"), ["f 1", "a 1"]);
    }
    // Looks for types that go too deep say nothing about the file.
    let list = "a < b, ".repeat(600);
    for language in [SourceLanguage::TypeScript, SourceLanguage::JavaScript] {
        assert_eq!(calls(language, &format!("x = [{list}]; f()")), ["f 0"]);
    }
}

#[test]
fn an_import_has_its_path_and_names() {
    use ImportKind::{Late, Normal, TypeOnly};
    for (text, path, kind, names) in [
        ("import 'a'", "'a'", Normal, vec![]),
        (
            "import a, { b as c } from 'd'",
            "'d'",
            Normal,
            vec!["import a", "b c"],
        ),
        (
            "import * as a from 'b' with { type: 'json' }",
            "'b'",
            Normal,
            vec!["* a"],
        ),
        ("import type from 'a'", "'a'", Normal, vec!["import type"]),
        ("import type A from 'a'", "'a'", TypeOnly, vec!["import A"]),
        ("import { type A } from 'a'", "'a'", TypeOnly, vec!["A"]),
        (
            "import { type A, b } from 'a'",
            "'a'",
            Normal,
            vec!["A", "b"],
        ),
        ("import { type as } from 'a'", "'a'", TypeOnly, vec!["as"]),
        (
            "import { type as as } from 'a'",
            "'a'",
            Normal,
            vec!["type as"],
        ),
        (
            "import { type as as b } from 'a'",
            "'a'",
            TypeOnly,
            vec!["as b"],
        ),
        (
            "export { type as b, type as as } from 'a'",
            "'a'",
            Normal,
            vec!["type b", "type as"],
        ),
        ("import a = require('b')", "'b'", Normal, vec!["= a"]),
        ("export { a as b } from 'c'", "'c'", Normal, vec!["a b"]),
        ("export * from 'a'", "'a'", Normal, vec!["*"]),
        ("const a = require('b')", "'b'", Normal, vec![]),
        ("function f() { return import('b') }", "'b'", Late, vec![]),
        ("let a: import('b').C", "'b'", TypeOnly, vec![]),
    ] {
        let read = sound(text);
        let [import] = read.tree.imports.as_slice() else {
            panic!("{text}: {:?}", read.tree.imports);
        };
        assert_eq!(read.token(read.tree.segments[range(import.path)][0]), path);
        assert_eq!(import.kind, kind, "{text}");
        let found: Vec<String> = (read.tree.import_names[range(import.names)].iter())
            .map(|name| {
                let here = name.here.map(|here| format!(" {}", read.token(here)));
                format!("{}{}", read.token(name.name), here.unwrap_or_default())
            })
            .collect();
        assert_eq!(found, names, "{text}");
        assert_eq!(import.hands_on, text.starts_with("export"), "{text}");
    }
    assert_eq!(sound("import('./' + a); require(b)").tree.imports, []);
}

#[test]
fn a_literal_has_its_use() {
    use LiteralUse::{Built, Compared, Expected, Key, Other, Passed, Pattern};
    for (text, wanted) in [
        ("f(1, -2, 3 + x)", vec![Passed, Passed, Other]),
        ("a === 1; 2 < b", vec![Compared, Compared]),
        ("a === 1 + b; c + 2 < d", vec![Other, Other]),
        ("a === -1; -2 < b", vec![Compared, Compared]),
        ("a < 1 && 2 != b", vec![Compared, Compared]),
        ("x = { 'a': 1 }", vec![Key, Built]),
        ("switch (a) { case 1: }", vec![Pattern]),
        ("expect(1).toBe(2)", vec![Passed, Expected]),
        ("assert.equal(1, 2)", vec![Passed, Expected]),
        ("a = `b${'c'}d${1}`", vec![Other, Other, Other]),
        ("let a: 'b' | `c${D}e`", vec![Other, Other]),
        ("/a[/]b/g.test(c)", vec![Other]),
    ] {
        let read = sound(text);
        let uses: Vec<_> = read.tree.literals.iter().map(|one| one.usage).collect();
        assert_eq!(uses, wanted, "{text}");
    }
}

#[test]
fn a_type_has_its_form_members_and_bases() {
    use TypeForm::{Alias, Choice, Interface, Record};
    for (text, form, members, bases) in [
        (
            "class A extends B<C> implements D, E.F { a = 1; b?: C; c() {} }",
            Record,
            "a b",
            "B<C>|D|E.F",
        ),
        (
            "class A { constructor(private a: B, c: D) {} }",
            Record,
            "a",
            "",
        ),
        (
            "interface A extends B, C { a: D; b(): E; [k: string]: F }",
            Interface,
            "a",
            "B|C",
        ),
        ("type A = { a: B, readonly b?: C }", Record, "a b", ""),
        ("type A = 'a' | 'b'", Choice, "'a' 'b'", ""),
        (
            "type A<T> = T extends (infer U)[] ? U : never",
            Alias,
            "",
            "",
        ),
        ("type A = { [K in B]-?: C[K] }", Record, "", ""),
        ("const enum A { B, C = 1 }", Choice, "B C", ""),
    ] {
        let read = sound(text);
        let [mark] = read.tree.types.as_slice() else {
            panic!("{text}: {:?}", read.tree.types);
        };
        assert_eq!(mark.form, form, "{text}");
        let found: Vec<_> = (read.tree.members[range(mark.members)].iter())
            .map(|member| read.token(member.name))
            .collect();
        assert_eq!(found.join(" "), members, "{text}");
        let types: Vec<_> = (read.tree.bases[range(mark.bases)].iter())
            .map(|base| read.bytes(base.first, base.last))
            .collect();
        assert_eq!(types.join("|"), bases, "{text}");
    }
}

#[test]
fn a_field_is_read_written_or_both() {
    let read = sound("a.b = c.d; e.f += 1; g.h++; i.j(); [k.l] = m");
    let uses: Vec<_> = (read.tree.field_uses.iter())
        .map(|field| (read.token(field.field), field.access))
        .collect();
    let wanted = [
        ("b", Access::Write),
        ("d", Access::Read),
        ("f", Access::ReadWrite),
        ("h", Access::ReadWrite),
        ("l", Access::Write),
    ];
    assert_eq!(uses, wanted.map(|(name, access)| (name.to_owned(), access)));
}
