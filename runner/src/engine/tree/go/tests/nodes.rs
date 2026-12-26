//! Which nodes each form leaves.

use super::{body, parse};

fn assert_inside(text: &str, expected: &str) {
    assert_eq!(body(text).inside(), expected, "{text}");
}

#[test]
fn simple_statements() {
    assert_inside("x, y := f(1), 2", "Statement(Define:x Define:y Call*1:f)");
    assert_inside("x, a.b, c[i()] = 1, 2, 3", "Statement(Call:i Assign:x)");
    assert_inside("x += g()", "Statement(Assign+1:x Call:g)");
    assert_inside("x++", "Statement(Assign+1:x)");
    assert_inside("_ = f()", "Statement(Call:f)");
    assert_inside("_, ok := m[k]", "Statement(Define:ok)");
    assert_inside("c <- f()", "Statement(Call:f)");
    assert_inside("<-c", "Statement");
    assert_inside("go f(); defer g()", "Statement(Call:f) Statement(Call:g)");
    assert_inside("return a, f()", "Return(Call:f)");
    assert_inside("return", "Return");
    assert_inside("{ x := 1 }; ;", "Block(Statement(Define:x))");
    assert_inside("goto end\nend:", "Statement");
    assert_inside("end:\n\nother: f()", "Statement(Call:f)");
}

#[test]
fn declarations_inside_of_a_function() {
    assert_inside(
        "var a, b int = f(), 1",
        "Statement(Define:a Define:b Call:f)",
    );
    assert_inside("var a, _ = 1, 2", "Statement(Define:a)");
    assert_inside(
        "const (\n\ta = iota\n\tb\n)",
        "Statement(Define:a) Statement(Define:b)",
    );
    assert_inside("type t struct{ a int }", "Statement");
    assert_inside("type t interface{ m(a int) }", "Statement(Function*1:m)");
}

#[test]
fn an_if_and_its_chain() {
    assert_inside("if a { f() }", "If(Condition Block(Statement(Call:f)))");
    assert_inside(
        "if x := f(); x > 0 { } else if b { } else if c { } else { return }",
        "If(Condition(Define:x Call:f) Block If+1(Condition Block If+1(Condition Block \
         Block+1(Return))))",
    );
    assert_inside(
        "if a { } else { if b { } }",
        "If(Condition Block Block+1(If(Condition Block)))",
    );
}

#[test]
fn loops_of_each_form() {
    assert_inside("for { break }", "Loop+2(Block(Break))");
    assert_inside("for ;; { continue }", "Loop+2(Block(Continue))");
    assert_inside("for f() { }", "Loop(Condition(Call:f) Block)");
    assert_inside(
        "for i := 0; i < n(); i++ { }",
        "Loop(Statement(Define:i) Condition(Call:n) Statement+1(Assign+1:i) Block)",
    );
    assert_inside("for i = 0; ; { }", "Loop+2(Statement(Assign:i) Block)");
    assert_inside("for ; a; { }", "Loop(Condition Block)");
    assert_inside("for ; ; i++ { }", "Loop+2(Statement+1(Assign+1:i) Block)");
    assert_inside("for range c { }", "Loop(Condition Block)");
    assert_inside(
        "for k, v := range f() { }",
        "Loop(Condition(Define:k Define:v Call:f) Block)",
    );
    assert_inside("for k = range 10 { }", "Loop(Condition(Assign:k) Block)");
    assert_inside(
        "outer:\n\tfor a { for { break outer; continue outer } }",
        "Loop(Condition Block(Loop+2(Block(Break+1 Continue+1))))",
    );
}

#[test]
fn switches_and_their_arms() {
    assert_inside("switch { }", "Switch");
    assert_inside(
        "switch x := f(); x { case 1, g(): h(); fallthrough\ncase 2:\ndefault: return }",
        "Switch*3(Condition(Define:x Call:f) \
         Arm+1*2(Condition(Call:g) Block(Statement(Call:h) Statement)) \
         Arm*1(Condition Block) DefaultArm(Block(Return)))",
    );
    assert_inside(
        "switch y := x.(type) { case int, []p.T, func(int) error, *T, nil: }",
        "Switch*1(Condition(Define:y) Arm*5(Condition Block))",
    );
    assert_inside(
        "select { case v, ok := <-c: f()\ncase c <- g():\ncase <-d:\ndefault: }",
        "Switch*4(Arm*1(Condition(Define:v Define:ok) Block(Statement(Call:f))) \
         Arm*1(Condition(Call:g) Block) Arm*1(Condition Block) DefaultArm(Block))",
    );
    assert_inside(
        "switch x := y; { case x > 1: a: for { } }",
        "Switch*1(Condition(Define:x) Arm*1(Condition Block(Loop+2(Block))))",
    );
}

#[test]
fn an_equal_operator_continues_a_run() {
    assert_inside(
        "x = a && b == 1 && c || d && !(e && f)",
        "Statement(Assign:x And+1 And Or+1 And+1 And+1)",
    );
    assert_inside("f(a || b, c || d)", "Statement(Call*2:f(Or+1 Or+1))");
}

#[test]
fn a_brace_after_a_condition_opens_the_body() {
    for head in [
        "if x == y {",
        "if x == (T{a: 1}) {",
        "if x == [2]int{1, 2} {",
        "if f(T{}) {",
        "if a[T{}] {",
        "for range []T{{a: 1}, {}} {",
        "for _, x := range map[string]T{\"a\": {}} {",
        "if (struct{ a int }{1}).a == 1 {",
        "if a[i] {",
        "if x.(T) {",
    ] {
        let parsed = body(&format!("{head}\ng()\n}}"));
        let inside = parsed.inside();
        assert!(inside.ends_with(" Block(Statement(Call:g)))"), "{head}");
    }
    assert_inside(
        "if func() bool { return a }() { }",
        "If(Condition(Closure(Block(Return)) Call:}) Block)",
    );
}

#[test]
fn a_closure_makes_its_parameters() {
    assert_inside(
        "g := func(a, _ int, b ...T) (err error) { return a }",
        "Statement(Define:g Closure*3(Block(Statement(Define:a Define:b Define:err) Return)))",
    );
    assert_inside("f(func(int) { })", "Statement(Call*1:f(Closure*1(Block)))");
    assert_inside("var g func(a int) (b int)", "Statement(Define:g)");
    assert_inside(
        "x := []func(){func() { }}",
        "Statement(Define:x Closure(Block))",
    );
}

#[test]
fn a_function_has_its_name_and_makes_its_results() {
    let text = "func (t *T[K]) M(a, b int) (n int, _ error) { n = 1; return }";
    assert_eq!(
        parse(text).shape(),
        "Function*3:M(Block(Statement(Define:n) Statement(Assign:n) Return))"
    );
    assert_eq!(parse("func f(a int) int").shape(), "Function*1:f");
    assert_eq!(
        parse("func f() {}\nfunc g() {}").shape(),
        "Function:f(Block) Function:g(Block)"
    );
}

#[test]
fn names_at_the_top_are_items_and_not_made_here() {
    assert_eq!(
        parse("var a = f()\nvar g = func(x int) { y := 1 }").shape(),
        "Statement(Call:f) Statement(Closure*1(Block(Statement(Define:x) Statement(Define:y))))"
    );
}

#[test]
fn calls_stand_where_they_run() {
    assert_inside(
        "a.b(c()).d(e())",
        "Statement(Call*1:b(Call:c) Call*1:d(Call:e))",
    );
    assert_inside("f()()", "Statement(Call:f Call:))");
    assert_inside("x := []byte(s)", "Statement(Define:x Call*1:byte)");
    assert_inside(
        "x := T{a: f(), b: {g()}}",
        "Statement(Define:x Call:f Call:g)",
    );
    assert_inside("f(xs...)", "Statement(Call*1:f)");
    assert_inside("f(\n\ta,\n\tb,\n)", "Statement(Call*2:f)");
    assert_inside("x := a[f():g()]", "Statement(Define:x Call:f Call:g)");
}
