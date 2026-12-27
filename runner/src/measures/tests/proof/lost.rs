//! What a changed test surely lost, and what only looks like a loss: a stricter check, other words
//! for the same one, and a test that was split, renamed or rewritten.

use super::{WEAKENED, all_found};

/// One changed file in each language, with what is said about it.
fn assert_lost(name: &str, path: &str, old: &str, new: &str, wanted: &[&str]) {
    assert_eq!(
        all_found(name, WEAKENED, &[(path, old, new)]),
        wanted,
        "{name}"
    );
}

/// A test in Python, Rust, Go and TypeScript around one check.
fn around(path: &str, check: &str) -> String {
    match path.rsplit('.').next().unwrap() {
        "py" => format!("def test_a():\n    x = f()\n    {check}\n"),
        "rs" => format!("#[test]\nfn a() {{\n    let x = f();\n    {check}\n}}\n"),
        "go" => {
            format!("package a\n\nfunc TestA(t *testing.T) {{\n\tx, err := f()\n\t{check}\n}}\n")
        }
        _ => format!("it('a', () => {{\n  const x = f();\n  {check}\n}});\n"),
    }
}

/// Each pair is a check before and after. The files stand in one change.
fn pairs(name: &str, all: &[(&str, &str, &str)]) -> Vec<String> {
    let files: Vec<(String, String, String)> = (0..)
        .zip(all)
        .map(|(at, (path, old, new))| {
            let own = format!("tests/{at:02}/{path}");
            (own, around(path, old), around(path, new))
        })
        .collect();
    let files: Vec<_> = files
        .iter()
        .map(|(path, old, new)| (&**path, &**old, &**new))
        .collect();
    all_found(name, WEAKENED, &files)
}

#[test]
fn an_equal_or_stricter_check_is_no_loss() {
    let all = [
        (
            "a.test.ts",
            "expect(x).toBeTruthy();",
            "expect(x).toEqual({ from: 5 });",
        ),
        (
            "a.test.ts",
            "expect(x).not.toBeNull();",
            "expect(x.a).toBe(1);",
        ),
        (
            "a.test.ts",
            "expect(x).toContain('a');",
            "expect(x).toMatchInlineSnapshot(`a`);",
        ),
        (
            "test_a.py",
            "assert x.size == 1024",
            "assert x.size == 4096",
        ),
        ("test_a.py", "assert x is not None", "assert x == 3"),
        ("test_a.py", "assert x > 2", "assert x in (3, 4)"),
        (
            "test_a.py",
            "self.assertTrue(x == 3)",
            "self.assertEqual(x, 3)",
        ),
        ("test_a.py", "assert x == 3", "assert_same(x, 3)"),
        (
            "a.rs",
            "assert_eq!(btos(x), 3);",
            "assert_eq!(x.text(), 3);",
        ),
        (
            "a.rs",
            "assert!(x % 64 == 0);",
            "assert!(x.is_multiple_of(64));",
        ),
        ("a.rs", "assert!(x.is_some());", "assert_eq!(x, Some(3));"),
        (
            "a_test.go",
            "if err != nil { t.Fatal(err) }",
            "if x.name == \"\" { t.Fatal(x) }",
        ),
        (
            "a_test.go",
            "if len(x) != own.count { t.Fatal(x) }",
            "assertCount(t, x, 1)",
        ),
        (
            "a_test.go",
            "require.NotNil(t, x)",
            "require.Equal(t, 3, x)",
        ),
    ];
    assert_eq!(pairs("stricter", &all), ["clear"]);
}

#[test]
fn a_weaker_check_is_named_with_the_old_one() {
    let all = [
        (
            "a.test.ts",
            "expect(x).toEqual({ a: 1 });",
            "expect(x).toBeDefined();",
        ),
        ("a.test.ts", "expect(x).toBe(3);", "expect(x).not.toBe(4);"),
        ("test_a.py", "assert x == 3", "assert x"),
        ("test_a.py", "assert x == 3", "assert x == 3 or x == 4"),
        ("test_a.py", "self.assertEqual(x, 3)", "self.assertIn(3, x)"),
        ("a.rs", "assert_eq!(x, Ok(3));", "assert!(x.is_ok());"),
        ("a.rs", "assert_eq!(x, 3);", "assert!(true);"),
        (
            "a_test.go",
            "if x != 3 { t.Fatal(x) }",
            "if x < 3 { t.Fatal(x) }",
        ),
        (
            "a_test.go",
            "require.Equal(t, 3, x)",
            "require.NotNil(t, x)",
        ),
    ];
    let wanted = [
        "tests/00/a.test.ts:1 a: `expect(x).toEqual({a:1})` became `expect(x).toBeDefined()`",
        "tests/01/a.test.ts:1 a: `expect(x).toBe(3)` became `expect(x).not.toBe(4)`",
        "tests/02/test_a.py:1 test_a: `assert x==3` became `assert x`",
        "tests/03/test_a.py:1 test_a: `assert x==3` became `assert x==3 or x==4`",
        "tests/04/test_a.py:1 test_a: `assertEqual(x,3)` became `assertIn(3,x)`",
        "tests/05/a.rs:2 a: `assert_eq!(x,Ok(3))` became `assert!(x.is_ok())`",
        "tests/06/a.rs:2 a: `assert_eq!(x,3)` became `assert!(true)`",
        "tests/07/a_test.go:3 TestA: `if x!=3` became `if x<3`",
        "tests/08/a_test.go:3 TestA: `require.Equal(t,3,x)` became `require.NotNil(t,x)`",
    ];
    assert_eq!(pairs("weaker", &all), wanted);
}

#[test]
fn a_throw_that_is_asked_of_a_value_checks_nothing() {
    let all = [
        (
            "a.test.ts",
            "expect(() => own.parse(x)).toThrow();",
            "expect(own.safeParse(x)).toThrow();",
        ),
        (
            "a.test.ts",
            "expect(() => f(x)).toThrow();",
            "expect(f.bind(null, x)).toThrow();",
        ),
        (
            "a.test.ts",
            "expect(() => f(x)).toThrow();",
            "await expect(f(x)).rejects.toThrow();",
        ),
    ];
    let wanted = [
        "tests/00/a.test.ts:1 a: `expect(()=>own.parse(x)).toThrow()` became \
                   `expect(own.safeParse(x)).toThrow()`",
    ];
    assert_eq!(pairs("throws", &all), wanted);
}

#[test]
fn a_throw_that_checks_nothing_does_not_hide_behind_other_checks() {
    let old = "it('a', () => {\n  own.parse(1);\n  expect(() => own.parse(x)).toThrow();\n});\n";
    let new = "it('a', () => {\n  expect(own.safeParse(1)).toEqual({ ok: 1 });\n  \
               expect(own.safeParse(x)).toThrow();\n});\n";
    let wanted = [
        "a.test.ts:1 a: `expect(()=>own.parse(x)).toThrow()` became \
                   `expect(own.safeParse(x)).toThrow()`",
    ];
    assert_lost("throws_beside", "a.test.ts", old, new, &wanted);
}

#[test]
fn a_check_beside_the_tests_is_compared_with_itself() {
    let old = "const _: () = assert!(TASKS % 64 == 0);\n\nfn holds(x: u8) {\n    \
               assert_eq!(x, 3);\n}\n\n#[test]\nfn a() {\n    holds(f());\n}\n";
    let new = old
        .replace("TASKS % 64 == 0", "TASKS.is_multiple_of(64)")
        .replace("(x, 3)", "(&x, &3)");
    assert_lost("beside", "tests/a.rs", old, &new, &["clear"]);
    let weaker = old.replace("assert_eq!(x, 3)", "assert!(x > 0)");
    let wanted = ["tests/a.rs:0 holds: `assert_eq!(x,3)` became `assert!(x>0)`"];
    assert_lost("beside_weaker", "tests/a.rs", old, &weaker, &wanted);
}

#[test]
fn a_guard_that_goes_while_other_checks_stay_is_no_loss() {
    let old = "def test_a():\n    x = f()\n    assert x is not None\n    assert x.a == 1\n";
    let new = "def test_a():\n    x = f()\n    assert x.a == 1\n";
    assert_lost("guard", "test_a.py", old, new, &["clear"]);
    let alone = "def test_a():\n    x = f()\n    assert x is not None\n";
    let wanted = ["test_a.py:1 test_a: it no longer has `assert x is not None`"];
    assert_lost(
        "guard_alone",
        "test_a.py",
        alone,
        "def test_a():\n    x = f()\n",
        &wanted,
    );
}

#[test]
fn a_test_that_no_longer_has_to_panic_is_no_loss() {
    let old = "#[test]\n#[should_panic]\nfn a() {\n    number(1);\n}\n";
    let new = "#[test]\nfn a() {\n    number(1);\n}\n";
    assert_lost("panics", "tests/a.rs", old, new, &["clear"]);
}

#[test]
fn a_split_test_loses_only_what_no_part_checks() {
    let old = "def test_parse():\n    assert f('a').cents == 1\n    assert f('a').name == 'x'\n    \
               assert f('b').cents == 7\n";
    let first = "def test_parse_with_cents():\n    assert f('a').cents == 1\n    \
                 assert f('a').name == 'x'\n\n\n";
    let second = "def test_parse_without_cents():\n    assert f('b').cents == 7\n";
    let both = format!("{first}{second}");
    assert_lost("split", "test_a.py", old, &both, &["clear"]);
    let weaker = both.replace(" == ", " != ");
    let wanted = ["test_a.py:0 test_parse: the test is gone"];
    assert_lost("split_weaker", "test_a.py", old, &weaker, &wanted);
}

#[test]
fn a_renamed_test_is_compared_with_the_old_one() {
    let old = "it('creates an injector for routes with useInjector', () => {\n  \
               expect(run({ useInjector: true })).toBe(1);\n});\nit('b', () => { expect(g()).toBe(2) });\n";
    let new = old
        .replace("with useInjector", "with resources")
        .replace("useInjector: true", "resources: 1");
    assert_lost("renamed", "a.test.ts", old, &new, &["clear"]);
    let weaker = new.replace(".toBe(1)", ".toBeDefined()");
    let wanted = [
        "a.test.ts:1 creates an injector for routes with resources: \
                   `expect(run({useInjector:true})).toBe(1)` became `expect(run({resources:1})).toBeDefined()`",
    ];
    assert_lost("renamed_weaker", "a.test.ts", old, &weaker, &wanted);
}

#[test]
fn many_tests_that_become_one_table_are_no_loss() {
    let old = "def test_one():\n    assert parse('1') == 1\n\n\ndef test_none():\n    \
               assert parse('') == 0\n";
    let new = "@pytest.mark.parametrize('text, want', [('1', 1), ('', 0)])\n\
               def test_all_forms(text, want):\n    assert parse(text) == want\n";
    assert_lost("table", "test_a.py", old, new, &["clear"]);
}

#[test]
fn a_test_that_goes_with_the_code_that_it_tests_is_no_loss() {
    let code = "def keep():\n    return 1\n\n\ndef order_chats():\n    return 2\n";
    let tests = "def test_keep():\n    assert keep() == 1\n\n\ndef test_order():\n    \
                 assert order_chats() == 2\n";
    let less = "def keep():\n    return 1\n";
    let less_tests = "def test_keep():\n    assert keep() == 1\n";
    let files = [
        ("src/a.py", code, less),
        ("tests/test_a.py", tests, less_tests),
    ];
    assert_eq!(all_found("with_code", WEAKENED, &files), ["clear"]);
    // The code stays, so the test is missed.
    let stays = [
        ("src/a.py", code, code),
        ("tests/test_a.py", tests, less_tests),
    ];
    let wanted = ["tests/test_a.py:0 test_order: the test is gone"];
    assert_eq!(all_found("without_code", WEAKENED, &stays), wanted);
}

#[test]
fn a_check_that_moves_into_a_helper_is_no_loss() {
    let old = "def test_a():\n    x = f()\n    assert x.a == 1\n    assert x.b == 2\n";
    let new = "def holds(x, a, b):\n    assert x.a == a\n    assert x.b == b\n\n\n\
               def test_a():\n    holds(f(), 1, 2)\n";
    assert_lost("helper", "test_a.py", old, new, &["clear"]);
    let empty = new.replace("assert x", "_ = x");
    let wanted = ["test_a.py:6 test_a: it no longer has `assert x.a==1` and 1 more"];
    assert_lost("helper_empty", "test_a.py", old, &empty, &wanted);
}

/// Files with the same test for each form of a program become one file with a parameter.
#[test]
fn a_test_that_stands_in_another_changed_file_too_is_no_loss() {
    let twin = "def test_a(client):\n    assert client.get() == 3\n";
    let one = format!("def client():\n    return one\n\n\n{twin}");
    let both = format!("def client(form):\n    return form\n\n\n{twin}");
    let two = format!("def client():\n    return two\n\n\n{twin}");
    let files = [("test_one.py", &*one, &*both), ("test_two.py", &*two, "")];
    assert_eq!(all_found("twin", WEAKENED, &files), ["clear"]);
    // Nobody touched the other one, so it did not take anything over.
    let alone = [("test_one.py", &*one, &*one), ("test_two.py", &*two, "")];
    let wanted = ["test_two.py:0 test_a: the test is gone"];
    assert_eq!(all_found("twin_alone", WEAKENED, &alone), wanted);
}

/// Both sides are the same words, so nothing can make it fail.
#[test]
fn a_check_that_always_holds_takes_nothing_over() {
    let all = [
        ("test_a.py", "assert x == 3", "assert 1 == 1"),
        (
            "test_a.py",
            "self.assertEqual(x, 3)",
            "self.assertEqual(3, 3)",
        ),
        ("a.rs", "assert_eq!(x, 3);", "assert_eq!(1, 1);"),
        ("a.test.ts", "expect(x).toBe(3);", "expect(1).toBe(1);"),
        (
            "a.test.ts",
            "expect(x).toBeTruthy();",
            "expect(true).toBeTruthy();",
        ),
        (
            "a_test.go",
            "require.Equal(t, 3, x)",
            "require.Equal(t, 3, 3)",
        ),
        (
            "a_test.go",
            "if x != 3 { t.Fatal(x) }",
            "if false { t.Fatal(x) }",
        ),
        // The second call can give another answer, and `x` can be no number.
        ("a.rs", "assert_eq!(x, 3);", "assert_eq!(f(1), f(1));"),
    ];
    let wanted = [
        "tests/00/test_a.py:1 test_a: `assert x==3` became `assert 1==1`",
        "tests/01/test_a.py:1 test_a: `assertEqual(x,3)` became `assertEqual(3,3)`",
        "tests/02/a.rs:2 a: `assert_eq!(x,3)` became `assert_eq!(1,1)`",
        "tests/03/a.test.ts:1 a: `expect(x).toBe(3)` became `expect(1).toBe(1)`",
        "tests/04/a.test.ts:1 a: `expect(x).toBeTruthy()` became `expect(true).toBeTruthy()`",
        "tests/05/a_test.go:3 TestA: `require.Equal(t,3,x)` became `require.Equal(t,3,3)`",
        "tests/06/a_test.go:3 TestA: `if x!=3` became `if false`",
    ];
    assert_eq!(pairs("always", &all), wanted);
}

/// `validate(x)` of the product gives an answer, and nobody looks at it.
#[test]
fn a_call_of_the_product_with_the_name_of_a_check_takes_nothing_over() {
    let code = "def validate(x):\n    return x > 0\n";
    let old = "from a import validate\n\n\ndef test_a():\n    x = f()\n    assert x == 3\n";
    let new = old.replace("assert x == 3", "validate(x)");
    let files = [("src/a.py", code, code), ("tests/test_a.py", old, &*new)];
    let wanted = ["tests/test_a.py:4 test_a: it no longer has `assert x==3`"];
    assert_eq!(all_found("product_name", WEAKENED, &files), wanted);
    // Nobody knows where this one comes from, so it can be a check.
    let foreign = old.replace("assert x == 3", "validate_all(x)");
    let others = [
        ("src/a.py", code, code),
        ("tests/test_a.py", old, &*foreign),
    ];
    assert_eq!(all_found("foreign_name", WEAKENED, &others), ["clear"]);
}

#[test]
fn a_text_that_is_not_empty_is_the_same_check_in_other_words() {
    let all = [
        (
            "a_test.go",
            "assert.NotEqual(t, \"\", x)",
            "assert.NotEmpty(t, x)",
        ),
        (
            "a_test.go",
            "assert.NotEqual(t, nil, x)",
            "assert.NotNil(t, x)",
        ),
        (
            "a_test.go",
            "assert.NotEqual(t, 3, x)",
            "assert.NotEmpty(t, x)",
        ),
    ];
    let wanted =
        ["tests/02/a_test.go:3 TestA: `assert.NotEqual(t,3,x)` became `assert.NotEmpty(t,x)`"];
    assert_eq!(pairs("not_empty", &all), wanted);
}

/// The set-up of a test is no check of it: the library has the same helper now.
#[test]
fn a_helper_that_goes_with_only_guards_is_no_loss() {
    let helper = |check: &str| {
        format!("func testDir(t *testing.T) {{\n\terr := os.Chdir(a)\n\t{check}\n}}\n\n")
    };
    let test =
        "func TestA(t *testing.T) {\n\ttestDir(t)\n\tif f() != 3 {\n\t\tt.Fatal(1)\n\t}\n}\n";
    let new = format!("package a\n\n{}", test.replace("testDir(t)", "t.Chdir(a)"));
    let guard = "if err != nil {\n\t\tt.Fatal(err)\n\t}";
    let old = format!("package a\n\n{}{test}", helper(guard));
    assert_lost("set_up", "a_test.go", &old, &new, &["clear"]);
    let exact = "if err != own {\n\t\tt.Fatal(err)\n\t}";
    let asks = format!("package a\n\n{}{test}", helper(exact));
    let wanted = ["a_test.go:0 testDir: it no longer has `if err!=own`"];
    assert_lost("set_up_exact", "a_test.go", &asks, &new, &wanted);
}

/// Each check stands in one of the new tests, whose names say nothing about the old one.
#[test]
fn a_test_whose_checks_all_moved_is_not_gone() {
    let old = "def test_more():\n    assert one() == 1\n    assert two() == 2\n    \
               assert three() == 3\n";
    let new = "def test_first():\n    assert one() == 1\n\n\ndef test_second():\n    \
               assert two() == 2\n\n\ndef test_third():\n    assert three() == 3\n";
    assert_lost("all_moved", "test_a.py", old, new, &["clear"]);
    let wanted = ["test_a.py:0 test_more: the test is gone"];
    let less = new.replace("assert two() == 2", "two()");
    assert_lost("not_all_moved", "test_a.py", old, &less, &wanted);
    // One check that many tests have is no trace of this one.
    let single = "def test_more():\n    x = one()\n    assert x.status == 200\n";
    let other = "def test_other():\n    x = far()\n    assert x.status == 200\n";
    assert_lost("one_moved", "test_a.py", single, other, &wanted);
}

/// A skip that was there and only has another condition or reason took the test out before.
#[test]
fn a_skip_with_another_condition_is_old_and_one_without_is_new() {
    let test = |skip: &str| format!("{skip}\nfn a() {{\n    assert_eq!(f(), 3);\n}}\n");
    let old = test("#[test]\n#[cfg_attr(target_os = \"wasi\", ignore = \"see 1\")]");
    let new = test("#[test]\n#[cfg_attr(target_os = \"wasi\", ignore = \"see 2\")]");
    assert_lost("skip_reason", "tests/a.rs", &old, &new, &["clear"]);
    let group = |skip: &str| {
        format!("describe{skip}('g', () => {{\n  it('a', () => {{ expect(f()).toBe(3) }});\n}});\n")
    };
    let (some, both) = (group(".runIf(isA)"), group(".runIf(isA && isB)"));
    assert_lost("skip_condition", "a.test.ts", &some, &both, &["clear"]);
    for (name, skip) in [("skip_always", ".skip"), ("skip_never", ".runIf(false)")] {
        let wanted = format!("a.test.ts:1 g: it has the new skip `describe{skip}`");
        assert_lost(name, "a.test.ts", &some, &group(skip), &[&wanted]);
    }
    // A second condition beside the old one is new.
    let two = test(
        "#[test]\n#[cfg_attr(target_os = \"wasi\", ignore = \"see 1\")]\n\
         #[cfg_attr(windows, ignore = \"see 3\")]",
    );
    let wanted = ["tests/a.rs:3 a: it has the new skip `#[cfg_attr(windows,ignore=\"see 3\")]`"];
    assert_lost("skip_second", "tests/a.rs", &old, &two, &wanted);
}
