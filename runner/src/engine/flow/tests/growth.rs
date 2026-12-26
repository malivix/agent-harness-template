//! Twice the function costs at most 2.2 times the work, and nothing here goes deep.

use super::super::super::facts::{FactSet, SourceLanguage};
use super::super::super::{Limits, Work, def_use, flow};
use super::source::functions;

/// The language, what comes before, what repeats and what comes behind.
type Form = (SourceLanguage, &'static str, &'static str, &'static str);

const FORMS: &[Form] = &[
    (
        SourceLanguage::Rust,
        "fn f(a: bool) {",
        "if a { b(); }\n",
        "}",
    ),
    (
        SourceLanguage::Rust,
        "fn f(a: u8) { ",
        "if a == 1 { b(); } else ",
        "{} }",
    ),
    (
        SourceLanguage::Rust,
        "fn f(a: bool) -> bool { a",
        " && a",
        " }",
    ),
    (
        SourceLanguage::Rust,
        "fn f(a: u8) { match a {",
        "1 if b => c(),\n",
        "_ => {} } }",
    ),
    (SourceLanguage::Rust, "fn f(a: A) {", "a.b()?;\n", "}"),
    (
        SourceLanguage::Rust,
        "fn f(a: A) {",
        "let c = |b| a;\n",
        "}",
    ),
    (
        SourceLanguage::TypeScript,
        "function f(a) { ",
        "a < b; ",
        "}",
    ),
    (
        SourceLanguage::TypeScript,
        "function f(a) { ",
        "for (const b of a) { if (b) continue; }\n",
        "}",
    ),
    (
        SourceLanguage::TypeScript,
        "function f(a) { return ",
        "a ? 1 : ",
        "2; }",
    ),
    (
        SourceLanguage::TypeScript,
        "function f(a) { try {",
        "a();\n",
        "} catch (b) { c(b); } }",
    ),
    (
        SourceLanguage::TypeScript,
        "function f(a) { try {",
        "if (a) return 1;\n",
        "} finally { b(); } }",
    ),
    (
        SourceLanguage::Python,
        "def f(a):\n",
        "    try:\n        a()\n    except E:\n        b()\n",
        "",
    ),
    (
        SourceLanguage::Python,
        "def f(a):\n    a()\n",
        "    c = [b for b in a if b or a]\n",
        "",
    ),
    (
        SourceLanguage::Go,
        "func f(a bool) {\n",
        "\tif a {\n\t\tgoto b\n\t}\n",
        "b:\n\ta()\n}\n",
    ),
    (
        SourceLanguage::Go,
        "func f(a A) {\n",
        "\tdefer a.b()\n",
        "}\n",
    ),
];

fn text(form: &Form, times: usize) -> String {
    let (_, open, middle, close) = form;
    [open, middle.repeat(times).as_str(), close].concat()
}

#[test]
fn twice_the_function_is_twice_the_work() {
    for form in FORMS {
        let steps = |times: usize| {
            let function = functions(form.0, &text(form, times)).swap_remove(0);
            let work = Work::new(u64::MAX, None, FactSet::default());
            flow(&function, &work).unwrap();
            work.spent()
        };
        let (once, twice) = (steps(500), steps(1_000));
        assert!(twice * 10 <= once * 22, "{once} and {twice} for {form:?}");
    }
}

/// 2,000 writes that can all reach the end: 4 million pairs, but one bit set for each block.
#[test]
fn two_thousand_flat_ifs_stay_inside_the_limit() {
    let forms: &[Form] = &[
        (
            SourceLanguage::Rust,
            "fn f(a: bool) { let mut b = 0;",
            "if a { b = 1; }\n",
            "b }",
        ),
        (
            SourceLanguage::Python,
            "def f(a):\n    b = 0\n",
            "    if a:\n        b = 1\n",
            "    return b\n",
        ),
        (
            SourceLanguage::Go,
            "func f(a bool) int {\n\tb := 0\n",
            "\tif a {\n\t\tb = 1\n\t}\n",
            "\treturn b\n}\n",
        ),
        (
            SourceLanguage::TypeScript,
            "function f(a) { let b = 0;",
            "if (a) { b = 1; }\n",
            "return b; }",
        ),
        (
            SourceLanguage::Rust,
            "fn f(a: bool) {",
            "if a { b(); }\n",
            "}",
        ),
    ];
    for form in forms {
        let function = functions(form.0, &text(form, 2_000)).swap_remove(0);
        let limit = Limits::gate().steps_per_token * function.tokens.len() as u64;
        let work = Work::new(limit, None, FactSet::default());
        let graph = flow(&function, &work).unwrap();
        let used = def_use(&graph, &function, &work);
        assert!(used.is_ok(), "{:?} for {form:?}", used.err());
    }
}
