//! The nodes of statements and expressions.

use super::{read, shape};

#[test]
fn each_statement_has_its_shape() {
    for (text, wanted) in [
        (
            "if (a) b(); else if (c) {} else {}",
            "If(Condition Block(Statement(Call)) If+1(Condition Block Block+1))",
        ),
        ("while (a) b;", "Loop(Condition Block(Statement))"),
        ("do a; while (b)", "Loop+1(Block(Statement) Condition)"),
        (
            "for (let i = 0; i < 9; i++) {}",
            "Loop(Statement(Define) Condition Statement+1(Assign+1) Block)",
        ),
        ("for (;;) break", "Loop+2(Block(Break))"),
        (
            "for (const [a, b] of c) {}",
            "Loop(Condition(Define Define) Block)",
        ),
        (
            "for (a in b) continue x;",
            "Loop(Condition(Assign) Block(Continue+1))",
        ),
        (
            "for await (const a of b) {}",
            "Loop(Condition(Await Define) Block)",
        ),
        (
            "try { a } catch (e) { b } finally { c }",
            "Try(Block(Statement) Handler(Condition(Define) Block(Statement)) Finally(Block(Statement)))",
        ),
        ("try {} catch {}", "Try(Block Handler(Block))"),
        (
            "switch (a) { case 1: b(); case 2: break; default: }",
            "Switch(Condition Arm+1(Condition Block(Statement(Call))) Arm(Condition Block(Break)) DefaultArm(Block))",
        ),
        ("x: for (;;) { break x }", "Loop+2(Block(Break+1))"),
        ("throw new A(1)", "Throw(Call+2)"),
        ("a\nb", "Statement Statement"),
        ("{ a; }", "Block(Statement)"),
        (";;", ""),
    ] {
        assert_eq!(shape(text), wanted, "{text}");
    }
}

#[test]
fn each_expression_has_its_shape() {
    for (text, wanted) in [
        ("a && b && c || d", "Statement(And+1 And Or+1)"),
        ("a && (b && c)", "Statement(And+1 And+1)"),
        ("a ??= b", "Statement(Assign+1 Coalesce+1)"),
        ("a += b; c = d", "Statement(Assign+1) Statement(Assign)"),
        (
            "a ? b : c ? d : e",
            "Statement(Ternary(Condition+1 Condition Condition(Ternary(Condition+1 Condition Condition))))",
        ),
        (
            "a() ? b : c",
            "Statement(Ternary(Condition+1(Call) Condition Condition))",
        ),
        ("({ a, b: [c] } = d)", "Statement(Assign Assign)"),
        ("[a.b, c] = [c, a.b]", "Statement(Assign)"),
        ("f(g(1), await h())", "Statement(Call(Call Await Call))"),
        ("new A; new a.B(1)", "Statement(Call+2) Statement(Call+2)"),
        ("a`b${c()}d`", "Statement(Call(Call))"),
        ("a = <T>b<T>(c)", "Statement(Assign Call)"),
        ("a < b > c", "Statement"),
        ("a?.b?.(c)?.[d]!", "Statement(Call)"),
        ("a = b as C && d satisfies E", "Statement(Assign And+1)"),
        ("yield_ / 2 / x", "Statement"),
    ] {
        assert_eq!(shape(text), wanted, "{text}");
    }
}

#[test]
fn parameters_run_first_in_the_body() {
    assert_eq!(
        shape("function f(a = b(), { c }) { d }"),
        "Function(Block(Statement(Call Define) Statement))"
    );
    assert_eq!(
        shape("g((a = b()) => c())"),
        "Statement(Call(Closure(Condition(Statement(Define Call) Call))))"
    );
    // The names of a closure have no rows, so its body makes each of them.
    assert_eq!(
        shape("f(a => a, () => 1, function (this: A, b, { c }, ...d) { })"),
        "Statement(Call(Closure(Condition(Statement(Define))) Closure(Condition) \
         Closure(Block(Statement(Define Define Define)))))"
    );
    assert_eq!(read("f((a, b) => a)").tree.parameters, []);
}

#[test]
fn an_arm_goes_on_only_when_control_can_pass() {
    let falls = |body: &str| {
        let text = format!("switch (a) {{ case 1: {body} case 2: }}");
        shape(&text).contains("Arm+1(")
    };
    for body in [
        "b();",
        "",
        "if (b) return;",
        "for (;;) { break }",
        "while (b) { return }",
        "switch (b) { case 1: return }",
        "switch (b) { default: break }",
        "try { return } catch { }",
    ] {
        assert!(falls(body), "{body}");
    }
    for body in [
        "return;",
        "{ throw b }",
        "continue;",
        "if (b) return; else throw c;",
        "for (;;) {}",
        "while (true) { b(() => { for (;;) break }) }",
        "switch (b) { case 1: return; default: return }",
        "try { return } finally { }",
        "try { b } finally { return }",
    ] {
        let text = format!("function f() {{ switch (a) {{ case 1: {body} case 2: }} }}");
        assert!(!shape(&text).contains("Arm+1("), "{body}");
    }
}

/// The lexer joins the end of a list of types with the `=` behind it.
#[test]
fn a_list_of_types_can_end_right_before_an_equal_or_an_arrow() {
    for list in ["A<T>", "A<A<T>>", "A<A<A<T>>>"] {
        for text in [
            "const f = (x): LIST=>{ if (x) y() };",
            "x ? (b): LIST=>c : d",
            "class B { f = (): LIST=>x }",
            "type B<U extends LIST>=C;",
            "type B<U = LIST>={ a: U };",
            "type B<U = 1>=C",
            "let a: LIST=b",
            "function f(a: LIST=b) {}",
        ] {
            let joined = text.replace("LIST", list);
            let apart = joined.replace(">=", "> =");
            assert_eq!(shape(&joined), shape(&apart), "{joined}");
        }
    }
    assert_eq!(shape("a >= b"), "Statement");
    assert!(read("a: b >=> c").gaps() > 0);
}

#[test]
fn rare_forms_are_read() {
    for text in [
        "x ? (y) : z => w\nx: for (;;) {}",
        "1e5.x",
        "1n.x",
        "x ? (b): c =>\n  d : e",
    ] {
        shape(text);
    }
}

#[test]
fn a_form_that_does_not_fit_leaves_a_gap() {
    for text in [
        "a b",
        "if a) {}",
        "f(a",
        "f(a b)",
        "}",
        "class { a b c }",
        "class A { a b }",
        "try {}",
        "a ? b",
        "const",
        "let a: = 1",
        "export a",
        "import a frm 'b'",
        "import 'a' 'b'",
        "switch (a) { b }",
        "for (a) {}",
        "x = { a: 1 b: 2 }",
        "x = { 'a' }",
        "function f() { return 1",
        "a = )",
        "1abc",
        "'open",
        "`open",
        "`open ${a",
        "/* open",
        "a = 'b\rc'",
        "a\rb",
        "a \u{2028} b",
        "a = b \u{1f600}",
    ] {
        assert!(read(text).gaps() > 0, "{text:?}");
    }
}
