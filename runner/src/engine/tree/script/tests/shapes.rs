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
        "Statement(Call(Closure(Condition(Statement(Call) Call))))"
    );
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
