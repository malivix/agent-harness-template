//! The nodes of each form of the language.

use super::file;

fn check(cases: &[(&str, &str)]) {
    for (text, wanted) in cases {
        assert_eq!(file(text).shape(), *wanted, "{text}");
    }
}

#[test]
fn branches_are_a_chain() {
    check(&[
        ("if a: pass", "If(Condition Block(Statement))"),
        (
            "if a:\n  b\nelif c:\n  d\nelif e:\n  f\nelse:\n  g\n",
            "If(Condition Block(Statement) If!(Condition Block(Statement) \
             If!(Condition Block(Statement) Block!(Statement))))",
        ),
        // An `if` below `else:` is no part of the chain.
        (
            "if a:\n  b\nelse:\n  if c: d\n",
            "If(Condition Block(Statement) Block!(If(Condition Block(Statement))))",
        ),
    ]);
}

#[test]
fn loops_have_a_head_and_a_block() {
    check(&[
        (
            "for a, (b, *c) in f():\n  break\nelse:\n  d",
            "Loop(Condition(Define:a Define:b Define:c Call:f) Block(Break) Block!(Statement))",
        ),
        (
            "while f():\n  continue",
            "Loop(Condition(Call:f) Block(Continue))",
        ),
        (
            "async def f():\n  async for a.b in c: pass",
            "Function:f(Block(Loop(Condition Block(Statement))))",
        ),
    ]);
}

#[test]
fn a_try_keeps_its_parts_in_order() {
    check(&[
        (
            "try:\n  a\nexcept (B, c.D) as e:\n  raise\nexcept* F, G: pass\nexcept:\n  h\n\
             else:\n  i\nfinally:\n  j",
            "Try(Block(Statement) Handler2(Condition(Define:e) Block(Throw)) \
             Handler2(Condition Block(Statement)) Handler(Block(Statement)) \
             Block!(Statement) Finally(Block(Statement)))",
        ),
        (
            "try: a\nexcept f(1, 2): b",
            "Try(Block(Statement) Handler1(Condition(Call2:f) Block(Statement)))",
        ),
    ]);
}

#[test]
fn a_match_counts_arms_and_patterns() {
    check(&[
        (
            "match a, b:\n  case 1 | -2.5 | 1+2j | +3 | +4-5j: c\n  case (d): e\n",
            "Switch2(Condition Arm5(Condition Block(Statement)) \
             DefaultArm1(Condition(Define:d) Block(Statement)))",
        ),
        (
            "match a:\n  case _ if b: c\n  case P(d, x=[e, *_]) as f: pass\n  \
             case {'k': g, **h}: pass\n  case q.R | _: pass\n",
            "Switch4(Condition Arm1(Condition Block(Statement)) \
             Arm1(Condition(Define:d Define:e Define:f) Block(Statement)) \
             Arm1(Condition(Define:g Define:h) Block(Statement)) \
             DefaultArm2(Condition Block(Statement)))",
        ),
        (
            "match a:\n  case x,: pass\n  case [y]: pass\n  case None: pass\n",
            "Switch3(Condition Arm1(Condition(Define:x) Block(Statement)) \
             Arm1(Condition(Define:y) Block(Statement)) Arm1(Condition Block(Statement)))",
        ),
    ]);
}

#[test]
fn soft_words_stay_names_elsewhere() {
    check(&[
        ("match = case(type)", "Statement(Define:match Call1:case)"),
        ("match(a)[b]", "Statement(Call1:match)"),
        ("match[a]: int = 1", "Statement"),
        ("type(a).b = _", "Statement(Call1:type)"),
        (
            "type A[T: (B, C) = B, *D, **E] = f(T)",
            "Statement(Define:T Define:D Define:E Call1:f)",
        ),
        ("print(match, *case, type=type)", "Statement(Call3:print)"),
    ]);
}

#[test]
fn a_name_is_made_once_in_each_scope() {
    check(&[
        (
            "a = b = 1\na = 2",
            "Statement(Define:a Define:b) Statement(Assign:a)",
        ),
        ("a += 1", "Statement(Assign!:a)"),
        ("a: int\na = 1", "Statement Statement(Define:a)"),
        ("a: f(b) = c", "Statement(Define:a Call1:f)"),
        (
            "def f(a):\n  global b\n  a = b = c = 1\n  def g(): c = 2\n  c = 3\nc = 4",
            "Function1:f(Block(Statement Statement(Assign:a Assign:b Define:c) \
             Function:g(Block(Statement(Define:c))) Statement(Assign:c))) Statement(Define:c)",
        ),
        (
            "with f() as a, g(): pass",
            "Statement(Call:f Define:a Call:g) Block(Statement)",
        ),
        (
            "with (f() as a, b as (c, d.e),): pass",
            "Statement(Call:f Define:a Define:c) Block(Statement)",
        ),
        ("with (yield a): pass", "Statement Block(Statement)"),
        ("with (): pass", "Statement Block(Statement)"),
        (
            "(a.b), [c, *d], e[f()].g = 1",
            "Statement(Define:c Define:d Call:f)",
        ),
        ("del a, b.c, (d, e[0])", "Statement"),
        (
            "if (a := f()) and a: pass",
            "If(Condition(Define:a Call:f And!) Block(Statement))",
        ),
    ]);
}

#[test]
fn a_ternary_has_three_parts() {
    check(&[
        (
            "f(a) if g(b) else h(c)",
            "Statement(Ternary(Condition(Call1:f) Condition!(Call1:g) Condition(Call1:h)))",
        ),
        (
            "a if b else c if d else lambda: e",
            "Statement(Ternary(Condition Condition! \
             Condition(Ternary(Condition Condition! Condition(Closure(Condition))))))",
        ),
        (
            "((lambda: a) if b else c)()",
            "Statement(Ternary(Condition(Closure(Condition)) Condition! Condition) Call:))",
        ),
    ]);
}

#[test]
fn equal_operators_in_a_row_are_one_run() {
    check(&[
        ("a and b and c or d or not e", "Statement(And! And Or! Or)"),
        (
            "a and b == c and (d and e) and f",
            "Statement(And! And And! And)",
        ),
        ("a or b and c or d", "Statement(Or! And! Or!)"),
        ("a not in b is not c in -d ** ~e @ f", "Statement"),
    ]);
}

#[test]
fn comprehensions_leave_their_clauses() {
    check(&[
        (
            "[f(a) for a, b in g() if a if h(b) for c in b]",
            "Statement(Call1:f ListLoop Define:a Define:b Call:g ListFilter ListFilter Call1:h \
             ListLoop Define:c)",
        ),
        ("{a: b for a in c}", "Statement(ListLoop Define:a)"),
        (
            "f(a async for a in b)",
            "Statement(Call1:f(ListLoop Define:a))",
        ),
        (
            "{*a, *b, c}; {**a, 'b': 1}; a[1:2, ::3, *b, c:]",
            "Statement Statement Statement",
        ),
    ]);
}

#[test]
fn a_function_holds_what_its_head_computes() {
    check(&[
        ("def f(): ...", "Function:f(Block(Statement))"),
        (
            "def f(a, /, b: g(1) = 2, *c, d=h(), **e) -> i(3): return",
            "Function5:f(Block(Statement(Call1:g) Statement(Call:h) Statement(Call1:i) Return))",
        ),
        (
            "def f[T](a: T, *, b): yield",
            "Function2:f(Block(Statement(Define:T) Statement))",
        ),
        (
            "@a.b(1)\n@c\nasync def f():\n  return await g(await h())",
            "Statement(Call1:b) Statement Function:f(Block(Return(Await Call1:g(Await Call:h))))",
        ),
        (
            "lambda a, *b, c=f(), **d: a or b",
            "Statement(Closure4(Condition(Statement(Define:a Define:b Define:c Call:f Define:d) Or!)))",
        ),
        (
            "class A[T](f(B), metaclass=C):\n  a = 1\n  def g(self): pass",
            "Statement(Define:T Call1:f) Block(Statement(Define:a) Function1:g(Block(Statement)))",
        ),
    ]);
}

#[test]
fn simple_statements_leave_one_node_each() {
    check(&[
        ("a; b;\nc", "Statement Statement Statement"),
        ("assert a, f(b)", "Statement(Call1:f)"),
        ("raise A(b) from c", "Throw(Call1:A)"),
        ("import a, b.c as d", "Statement"),
        ("from . import (a, b as c,)", "Statement"),
        (
            "a = yield b, c\nx = yield from d",
            "Statement(Define:a) Statement(Define:x)",
        ),
        ("return *a, b", "Return"),
        (
            "f'{a if b else c!r:>{d()}}' 'e' \"f\"",
            "Statement(Ternary(Condition Condition! Condition) Call:d)",
        ),
        ("...", "Statement"),
        ("a[0]()(1).b(2)", "Statement(Call:] Call1:) Call1:b)"),
    ]);
}
