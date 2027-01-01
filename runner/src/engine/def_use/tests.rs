//! Single forms: which write each read sees. `flow/tests` has the random functions.

use super::super::answer::Reason;
use super::super::facts::{FactSet, KeptFunction, SourceLanguage};
use super::super::flow::tests::source::functions;
use super::super::{DefUse, Work, def_use, flow};

fn used(function: &KeptFunction) -> (DefUse, Work) {
    let work = Work::new(1_000_000, None, FactSet::default());
    let graph = flow(function, &work).unwrap();
    (def_use(&graph, function, &work).unwrap(), work)
}

/// Each read of `name` as `line<lines of its writes`. The first line is 1, `p` is a parameter, and
/// `*` marks a captured read.
fn seen(language: SourceLanguage, text: &str, name: &str) -> String {
    let function = functions(language, text).swap_remove(0);
    let (used, work) = used(&function);
    let line = |token: u32| {
        let start = function.tokens.start[token as usize] as usize;
        let lines = function.text[..start].split(|&own| own == b'\n');
        lines.count().to_string()
    };
    let writes = |read: usize| {
        let rows = used.definitions_of(read, &work).unwrap().into_iter();
        let rows = rows.map(|row| used.definitions[row as usize]);
        let mut lines: Vec<String> = rows
            .map(|own| {
                if own.is_parameter {
                    "p".into()
                } else {
                    line(own.token)
                }
            })
            .collect();
        lines.sort();
        lines.join(",")
    };
    let is_own = |token: u32| {
        let own = function.tokens.text(token, &function.text);
        own == name.as_bytes() || own.starts_with(b"\"")
    };
    let reads = used.reads.iter().enumerate();
    let mut found: Vec<String> = reads
        .filter(|(_, own)| is_own(own.token))
        .map(|(row, own)| {
            let mark = if own.is_captured { "*" } else { "" };
            format!("{}{mark}<{}", line(own.token), writes(row))
        })
        .collect();
    found.sort();
    found.join(" ")
}

#[track_caller]
fn assert_seen(language: SourceLanguage, text: &str, expected: &str) {
    assert_eq!(seen(language, text, "x"), expected, "{text}");
}

#[test]
fn two_scopes_have_two_variables() {
    let text = "fn f(x: u8) {\n    {\n        let x = 1;\n        g(x);\n    }\n    g(x);\n}\n";
    assert_seen(SourceLanguage::Rust, text, "4<3 6<p");
}

#[test]
fn a_second_write_takes_the_first_away() {
    let text = "def f(x):\n    g(x)\n    x = 1\n    g(x)\n    x = x + 1\n    g(x)\n";
    assert_seen(SourceLanguage::Python, text, "2<p 4<3 5<3 6<5");
}

#[test]
fn a_text_of_rust_reads_the_names_in_it() {
    let text = "fn f() {\n    let x = 1;\n    println!(\"{x}\");\n}\n";
    assert_seen(SourceLanguage::Rust, text, "3<2");
}

#[test]
fn a_bare_return_reads_the_named_results() {
    let text = "func f() (x int) {\n\tx = 1\n\treturn\n}\n";
    let function = functions(SourceLanguage::Go, text).swap_remove(0);
    let (used, work) = used(&function);
    let last = used.reads.len() - 1;
    let rows = used.definitions_of(last, &work).unwrap();
    assert_eq!(rows.len(), 1);
    let token = used.definitions[rows[0] as usize].token;
    assert!(token > used.definitions[0].token, "the write in the body");
}

#[test]
fn self_is_a_parameter() {
    let text = "impl A {\n    fn f(self) {\n        self.g();\n    }\n}\n";
    let function = functions(SourceLanguage::Rust, text).swap_remove(0);
    let (used, work) = used(&function);
    assert_eq!(used.definitions.len(), 1);
    assert!(used.definitions[0].is_parameter);
    assert_eq!(used.reads.len(), 1);
    assert_eq!(used.definitions_of(0, &work), Ok(vec![0]));
}

#[test]
fn a_closure_can_read_every_value() {
    let text = "function f() {\n  let x = 1;\n  const g = () => x;\n  x = 2;\n  g();\n}\n";
    assert_seen(SourceLanguage::TypeScript, text, "3*<2,4");
}

#[test]
fn a_write_in_a_closure_takes_nothing_away() {
    let text = "function f() {\n  let x = 1;\n  g(() => { x = 2; });\n  h(x);\n}\n";
    assert_seen(SourceLanguage::TypeScript, text, "4<2,3");
}

#[test]
fn the_name_of_a_comprehension_is_its_own() {
    let text = "def f(x):\n    a = [x for x in b]\n    g(x)\n";
    assert_seen(SourceLanguage::Python, text, "3<p");
}

#[test]
fn a_comprehension_can_read_what_its_filter_writes() {
    let text =
        "def f(a):\n    return [\n        x\n        for b in a\n        if (x := g(b))\n    ]\n";
    assert_seen(SourceLanguage::Python, text, "3*<5");
}

#[test]
fn a_type_alone_reads_nothing() {
    let text = "def f(a):\n    x: int\n    x = 1\n    g(x)\n";
    assert_seen(SourceLanguage::Python, text, "4<3");
    let script = "function f(a) {\n  const x = (a as { b: B; x?: X }).x;\n  g(x);\n}\n";
    assert_seen(SourceLanguage::TypeScript, script, "3<2");
}

#[test]
fn a_walrus_behind_and_may_not_write() {
    let text = "def f(a, x):\n    if a and (x := g()):\n        h(x)\n    h(x)\n";
    assert_seen(SourceLanguage::Python, text, "3<2 4<2,p");
}

#[test]
fn let_chains_write_only_when_they_fit() {
    let text = "fn f(a: A, x: X) {\n    if let Some(x) = a.b && x.c() {\n        g(x);\n    }\n    g(x);\n}\n";
    // The last read is of the parameter; the name alone gives the pattern too where it reaches.
    let found = seen(SourceLanguage::Rust, text, "x");
    assert!(found.contains("5<") && found.contains('p'), "{found}");
    assert!(found.contains("3<2"), "{found}");
}

#[test]
fn a_pattern_writes_all_its_names() {
    let text = "function f(a) {\n  const { b, c: x = 1, ...d } = a;\n  g(x, b, d);\n}\n";
    assert_seen(SourceLanguage::TypeScript, text, "3<2");
    assert_eq!(seen(SourceLanguage::TypeScript, text, "b"), "3<2");
    assert_eq!(seen(SourceLanguage::TypeScript, text, "d"), "3<2");
}

#[test]
fn with_writes_its_name() {
    let text = "def f():\n    with g() as x:\n        h(x)\n";
    assert_seen(SourceLanguage::Python, text, "3<2");
}

#[test]
fn a_with_can_end_an_error() {
    let text =
        "def f(d, k):\n    x = None\n    with suppress(KeyError):\n        x = d[k]\n    g(x)\n";
    assert_seen(SourceLanguage::Python, text, "5<2,4");
    let outer = "def f(x):\n    try:\n        with a:\n            x = 1\n            b()\n            x = 2\n    except E:\n        g(x)\n    g(x)\n";
    assert_seen(SourceLanguage::Python, outer, "8<4,6,p 9<4,6,p");
    let left = "def f(x):\n    with a:\n        x = b()\n        return x\n    g(x)\n";
    assert_seen(SourceLanguage::Python, left, "4<3 5<3,p");
}

#[test]
fn a_write_that_can_be_left_out_takes_nothing_away() {
    for value in [
        "a?.b(x = 1)",
        "a?.[x = 1]",
        "a?.b.c(1)[2](a, [x = 1])",
        "a?.b<T>(x = 1)",
        "const { b = (x = 1) } = a",
        "const { b: [c = x = 1] } = a",
        "for (const { b = (x = 1) } of a) {}",
    ] {
        let text = format!("function f(a, x) {{\n  {value};\n  g(x);\n}}\n");
        assert_seen(SourceLanguage::TypeScript, &text, "3<2,p");
    }
    let default = "function f(\n  x,\n  b = (x = 1),\n) {\n  g(x);\n}\n";
    assert_seen(SourceLanguage::TypeScript, default, "5<3,p");
    for value in [
        "a < g() < (x := h())",
        "a in b not in [x := h()]",
        "[(x := b) for b in a]",
        "[b for b in a if (x := b)]",
        "assert a, (x := h())",
    ] {
        let text = format!("def f(a, x):\n    {value}\n    g(x)\n");
        assert_seen(SourceLanguage::Python, &text, "3<2,p");
    }
}

#[test]
fn a_write_that_always_runs_takes_the_others_away() {
    for value in [
        "a.b(x = 1)",
        "a?.b; c(x = 1)",
        "b = (x = 1)",
        "const { b } = (x = 1)",
        "a[x = 1]",
    ] {
        let text = format!("function f(a, x) {{\n  {value};\n  g(x);\n}}\n");
        assert_seen(SourceLanguage::TypeScript, &text, "3<2");
    }
    for value in [
        "a < (x := h())",
        "a < b, c < (x := h())",
        "assert (x := h())",
    ] {
        let text = format!("def f(a, x):\n    {value}\n    g(x)\n");
        assert_seen(SourceLanguage::Python, &text, "3<2");
    }
}

#[test]
fn a_handler_sees_the_names_before_and_after_each_step() {
    let text =
        "def f(x):\n    try:\n        x = g()\n        x = h()\n    except E:\n        k(x)\n";
    assert_seen(SourceLanguage::Python, text, "6<3,4,p");
}

#[test]
fn another_graph_or_read_is_refused() {
    let text = "fn f(a: u8) { b(a); } fn g(a: u8) { if a { b(a); } }";
    let found = functions(SourceLanguage::Rust, text);
    let work = Work::new(1_000_000, None, FactSet::default());
    let other = flow(&found[1], &work).unwrap();
    let refused = def_use(&other, &found[0], &work);
    assert_eq!(refused.err(), Some(Reason::UnknownForm));
    let (used, _) = used(&found[0]);
    let read = used.definitions_of(used.reads.len(), &work);
    assert_eq!(read.err(), Some(Reason::UnknownForm));
}

#[test]
fn rust_rebinding_in_one_block_keeps_the_initializer_on_the_old_variable() {
    let code = "fn f() -> i32 { let x=1; let x=x+1; x }";
    let function = functions(SourceLanguage::Rust, code).swap_remove(0);
    let (uses, _) = used(&function);
    let first = uses.definitions[0].variable;
    let second = uses.definitions[1].variable;
    assert_ne!(first, second);
    assert_eq!(uses.reads[0].variable, first);
    assert_eq!(uses.reads[1].variable, second);
}

#[test]
fn go_short_declarations_reuse_parameters_only_in_the_outer_body() {
    for (body, reuse) in [
        ("x,y := x,2; send(x,y)", true),
        ("if ok { x,y := x,2; send(x,y) }", false),
        ("if x,y := x,2; y>0 { send(x,y) }", false),
    ] {
        let text = format!("package a\nfunc f(x int) {{ {body} }}");
        let function = functions(SourceLanguage::Go, &text).swap_remove(0);
        let (facts, _) = used(&function);
        let parameter = facts.definitions.iter().find(|d| d.is_parameter).unwrap();
        let write = facts
            .definitions
            .iter()
            .find(|d| !d.is_parameter && function.tokens.text(d.token, &function.text) == b"x")
            .unwrap();
        assert_eq!(write.variable == parameter.variable, reuse, "{body}");
    }
}

#[test]
fn visiting_a_block_does_not_prove_a_skippable_read_ran() {
    for (lang, text) in [
        (
            SourceLanguage::Python,
            "def f(x,y):\n    return x < 0 < y\n",
        ),
        (
            SourceLanguage::TypeScript,
            "function f(a, x) { return a?.use(x); }",
        ),
        (
            SourceLanguage::Python,
            "def f(x,y):\n    assert x, y\n    return x\n",
        ),
    ] {
        let function = functions(lang, text).swap_remove(0);
        let work = Work::new(1_000_000, None, FactSet::default());
        let graph = flow(&function, &work).unwrap();
        assert_eq!(
            graph.recorded_uses(&function, &work),
            Err(Reason::UnclearLink),
            "{text}"
        );
    }
}
