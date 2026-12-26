use std::path::Path;

use super::proofs::{Kind, read};
use super::*;
use crate::config::project::Project;
use crate::fixture::Fixture;
use crate::verify::plan::Place;

/// The findings for a file `path` that a branch changes from `base` to `head`, with `more` as a
/// second file that the branch adds and Git does not track.
fn changed(name: &str, path: &str, base: &str, head: &str, more: Option<&str>) -> Vec<String> {
    let fixture = Fixture::new(name);
    fixture.write(path, base);
    fixture.git_init();
    let rev = fixture.commit("base");
    fixture.write(path, head);
    let extension = Path::new(path).extension().unwrap().to_str().unwrap();
    let added = format!("more_test.{extension}");
    if let Some(text) = more {
        fixture.write(&added, text);
    }
    let files = [PathBuf::from(path), PathBuf::from(&added)];
    let count = if more.is_some() { 2 } else { 1 };
    let output = check(&fixture, &rev, &files[..count]);
    assert_eq!(output.examined, count as u64);
    let lines = output.findings.iter().map(|found| {
        assert_eq!((found.qm.as_str(), found.fix.as_str()), (QM, FIX));
        found.message.clone()
    });
    lines.collect()
}

fn check(fixture: &Fixture, base: &str, files: &[PathBuf]) -> CheckOutput {
    let project = Project::default();
    run(&CheckContext {
        reading: None,
        root: fixture.root(),
        merge_base: Some(base),
        staged: false,
        ci: false,
        changed_files: files,
        packages: &[],
        approval: None,
        place: Place::Local,
        project: &project,
        policy: &project,
    })
    .unwrap()
}

/// A new test file with a byte that is not UTF-8 is read as Git's diff reads a tracked one. A
/// listed file that is gone is no finding.
#[test]
fn a_new_file_that_is_not_utf8_is_read() {
    let fixture = Fixture::new("integrity_not_utf8");
    fixture.write("a.md", "a\n");
    fixture.git_init();
    let rev = fixture.commit("base");
    let test = b"// \xff\n#[test]\n#[ignore = \"slow\"]\nfn a() {\n    assert!(x());\n}\n";
    std::fs::write(fixture.root().join("a_test.rs"), test).unwrap();
    let files = ["a_test.rs", "gone_test.rs"].map(PathBuf::from);
    let output = check(&fixture, &rev, &files);
    assert_eq!(output.examined, 1);
    assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
}

/// The edits that weaken a test, in each language that a pack serves.
#[test]
fn a_weakened_test_is_named_in_each_language() {
    let rust =
        "#[test]\nfn adds() {\n    assert_eq!(add(1, 2), 3, \"sum\");\n    assert!(ok());\n}\n";
    let python = "def test_adds():\n    assert add(1, 2) == 3, \"sum\"\n    assert ok()\n";
    let script =
        "it(\"adds\", () => {\n  expect(add(1, 2)).toBe(3);\n  expect(ok()).toBe(true);\n});\n";
    let go = "func TestAdds(t *testing.T) {\n\tif add(1, 2) != 3 {\n\t\tt.Errorf(\"sum\")\n\t}\n\trequire.True(t, ok())\n}\n";
    let wanted = [
        (
            "a_test.rs",
            rust,
            "adds",
            "assert_eq!(add(1,2),3)",
            "    assert!(ok());\n",
            "assert!(ok())",
        ),
        (
            "a_test.py",
            python,
            "test_adds",
            "assert add(1,2)==3",
            "    assert ok()\n",
            "assert ok()",
        ),
        (
            "a_test.ts",
            script,
            "adds",
            "expect(add(1,2)).toBe(3)",
            "  expect(ok()).toBe(true);\n",
            "expect(ok()).toBe(true)",
        ),
        (
            "a_test.go",
            go,
            "TestAdds",
            "if add(1,2)!=3",
            "\trequire.True(t, ok())\n",
            "require.True(t,ok())",
        ),
    ];
    for (path, base, test, first, line, second) in wanted {
        let name = format!("integrity_{}", path.replace('.', "_"));
        let value = base.replace("(1, 2)", "(2, 2)");
        assert_eq!(
            changed(&name, path, base, &value, None),
            [format!("{test} no longer has `{first}`")]
        );
        assert_eq!(
            changed(&name, path, base, &base.replace(line, ""), None),
            [format!("{test} no longer has `{second}`")]
        );
        assert_eq!(
            changed(&name, path, base, "\n", None),
            [format!("test {test} was removed")]
        );
        // A new message, other white space and a move change nothing that the test proves.
        let same = base
            .replace("\"sum\"", "\"total\"")
            .replace("(1, 2)", "(1,2)");
        assert_eq!(
            changed(&name, path, base, &same, None),
            Vec::<String>::new()
        );
        assert_eq!(
            changed(&name, path, base, "\n", Some(base)),
            Vec::<String>::new()
        );
    }
}

#[test]
fn a_new_skip_is_named_and_an_old_one_is_not() {
    let rust = "#[test]\nfn a() {\n    assert!(x());\n}\n";
    let python = "def test_a():\n    assert x()\n";
    let script = "it(\"a\", () => {\n  expect(x()).toBe(1);\n});\n";
    let go = "func TestA(t *testing.T) {\n\trequire.True(t, x())\n}\n";
    for (path, base, head, wanted) in [
        (
            "a_test.rs",
            rust,
            rust.replace("]\n", "]\n#[ignore = \"slow\"]\n"),
            "a has the new skip `#[ignore=\"slow\"]`",
        ),
        (
            "a_test.py",
            python,
            format!("@pytest.mark.skip\n{python}"),
            "test_a has the new skip `skip`",
        ),
        (
            "a_test.py",
            python,
            python.replace(":\n", ":\n    pytest.skip(\"slow\")\n"),
            "test_a has the new skip `skip`",
        ),
        (
            "a_test.ts",
            script,
            script.replace("it(", "it.skip("),
            "a has the new skip `it.skip`",
        ),
        (
            "a_test.ts",
            script,
            script.replace("it(", "xit("),
            "a has the new skip `xit`",
        ),
        (
            "a_test.go",
            go,
            go.replace("{\n", "{\n\tt.Skip(\"slow\")\n"),
            "TestA has the new skip `t.Skip`",
        ),
    ] {
        assert_eq!(changed("integrity_skip", path, base, &head, None), [wanted]);
        assert_eq!(
            changed("integrity_skip", path, &head, base, None),
            Vec::<String>::new()
        );
        let more = format!("{head}\n");
        assert_eq!(
            changed("integrity_skip", path, &head, &more, None),
            Vec::<String>::new()
        );
    }
}

fn texts(path: &str, source: &str) -> Vec<String> {
    let found = read(Path::new(path), source).unwrap().into_iter();
    found
        .filter(|proof| proof.kind == Kind::Assertion)
        .map(|proof| proof.text)
        .collect()
}

/// Forms that a reader without a grammar can get wrong.
#[test]
fn assertions_are_read_whole() {
    for (source, wanted) in [
        (
            "assert_eq!(rows::<HashMap<_, _>>(), one(), \"x\");",
            vec!["assert_eq!(rows::<HashMap<_,_>>(),one())"],
        ),
        (
            "assert_eq!(\n    f(\n        a,\n        b,\n    ),\n    1,\n);",
            vec!["assert_eq!(f(a,b),1)"],
        ),
        (
            "assert!(a < b, \"x\"); assert!(c);",
            vec!["assert!(a<b)", "assert!(c)"],
        ),
        (
            "assert!(matches!(a, B | C));",
            vec!["assert!(matches!(a,B|C))"],
        ),
        (
            "assert_matches!(a, Ok(1), \"x\");",
            vec!["assert_matches!(a,Ok(1))"],
        ),
        ("// assert!(a);\nlet x = \"assert!(b)\";", vec![]),
        ("macro_rules! assert_ok { () => {} }", vec![]),
        (
            "assert_eq!(x, &mut y as &mut dyn Z);",
            vec!["assert_eq!(x,&mut y as&mut dyn Z)"],
        ),
    ] {
        assert_eq!(texts("a_test.rs", source), wanted, "{source}");
    }
    for (source, wanted) in [
        (
            "assert a == (\n    1,\n    2,\n), \"x\"\nb()\n",
            vec!["assert a==(1,2)"],
        ),
        (
            "self.assertEqual(a, b)\nself.assertTrue(c)\n",
            vec!["assertEqual(a,b)", "assertTrue(c)"],
        ),
        (
            "with pytest.raises(ValueError, match='no') as error:\n    f()\n",
            vec!["raises(ValueError,match=\"no\")"],
        ),
        (
            "assert a in b\nassert not c\n",
            vec!["assert a in b", "assert not c"],
        ),
    ] {
        assert_eq!(texts("a_test.py", source), wanted, "{source}");
    }
    for (source, wanted) in [
        (
            "expect(a)\n  .not.toBe(b)\nc()",
            vec!["expect(a).not.toBe(b)"],
        ),
        (
            "await expect(async () => {\n  f();\n}).rejects.toThrow();",
            vec!["expect(async()=>{f();}).rejects.toThrow()"],
        ),
        ("import { expect } from \"vitest\";", vec![]),
    ] {
        assert_eq!(texts("a_test.ts", source), wanted, "{source}");
    }
}

/// Go compares with `if`, or with a method of testify or Gomega behind any name.
#[test]
fn go_assertions_are_read_whole() {
    for (source, wanted) in [
        (
            "if err != nil {\n\treturn err\n}\nif a := f(); a != b {\n\tt.Log(a)\n\tt.Fatalf(\"x\")\n}\n",
            vec!["if a:=f();a!=b"],
        ),
        (
            "is := assert.New(t)\nis.Equal(2, f(1))\ns.Require().NoError(err)\nt.Error(\"x\")\n",
            vec!["is.Equal(2,f(1))", "s.Require().NoError(err)"],
        ),
        (
            "g.Expect(f(1)).To(Equal(2))\nok := bytes.Equal(a, b)\n",
            vec!["g.Expect(f(1)).To(Equal(2))"],
        ),
    ] {
        assert_eq!(texts("a_test.go", source), wanted, "{source}");
    }
}

/// The words of a test prove nothing in the code of a product.
#[test]
fn only_test_code_is_read() {
    let go = "func main() {\n\tif err != nil {\n\t\tlog.Fatal(err)\n\t}\n}\n";
    for (path, source) in [
        ("main.go", go),
        ("app/a.py", "def f(x):\n    assert x\n    q.skip(1)\n"),
        ("src/a.ts", "assert(x);\n"),
        (
            "src/lib.rs",
            "fn f() {\n    assert!(x);\n}\n#[cfg(unix)]\nfn g() {}\n",
        ),
    ] {
        assert_eq!(read(Path::new(path), source).unwrap(), [], "{path}");
    }
    assert!(read(Path::new("tests/a.md"), "assert x").is_none());
    let rust = "fn f() {\n    assert!(a);\n}\n#[cfg(test)]\nmod tests {\n    \
                #[cfg(test)]\n    fn helper() -> [u8; 2] {\n        assert!(b);\n    }\n    \
                #[tokio::test]\n    async fn t() {\n        assert!(c);\n    }\n}\n\
                fn g() {\n    assert!(d);\n}\n#[test]\nfn u() {\n    assert!(e);\n}\n";
    let found = read(Path::new("src/lib.rs"), rust).unwrap();
    let rows: Vec<(&str, &str, u32)> = found
        .iter()
        .map(|proof| (proof.test.as_str(), proof.text.as_str(), proof.line))
        .collect();
    let wanted = [
        ("helper", "assert!(b)", 8),
        ("t", "t", 11),
        ("t", "assert!(c)", 12),
        ("u", "u", 19),
        ("u", "assert!(e)", 20),
    ];
    assert_eq!(rows, wanted);
}

/// The other forms that switch a test off, or that let more pass.
#[test]
fn each_form_of_a_skip_is_named() {
    let rust = "#[test]\n#[should_panic(expected = \"no\")]\nfn a() {\n    f();\n}\n";
    let script = "it(\"a\", () => {\n  expect(x()).toBe(1);\n});\n";
    let rows = "it.each([1, 2])(\"a\", (x) => {\n  expect(x).toBe(1);\n});\n";
    for (path, base, from, to, wanted) in [
        (
            "a.rs",
            rust,
            "#[test]",
            "#[test]\n#[cfg(feature = \"slow\")]",
            "a has the new skip `#[cfg(feature=\"slow\")]`",
        ),
        (
            "a.rs",
            rust,
            "(expected = \"no\")",
            "",
            "a no longer has `#[should_panic(expected=\"no\")]`",
        ),
        (
            "a.test.ts",
            rows,
            "it.each",
            "it.skip.each",
            "a has the new skip `it.skip.each`",
        ),
        (
            "a.test.ts",
            script,
            "it(",
            "it.skipIf(ci)(",
            "a has the new skip `it.skipIf(ci)`",
        ),
        (
            "a.test.ts",
            script,
            "\"a\", ",
            "\"a\", { skip: true }, ",
            "a has the new skip `it{skip:true}`",
        ),
        (
            "a.test.ts",
            script,
            "  expect",
            "  test.fixme(slow);\n  expect",
            "a has the new skip `test.fixme(slow)`",
        ),
    ] {
        let head = base.replace(from, to);
        assert_ne!(base, head);
        assert_eq!(changed("integrity_form", path, base, &head, None), [wanted]);
    }
    // A new test for one platform weakens nothing.
    let more = format!("{rust}#[cfg(unix)]\n#[test]\nfn b() {{\n    f();\n}}\n");
    assert_eq!(
        changed("integrity_form", "a.rs", rust, &more, None),
        Vec::<String>::new()
    );
}

/// What a formatter or a better name changes is no finding.
#[test]
fn a_new_name_or_other_quotes_change_nothing() {
    let python = "def test_a():\n    assert x() == 'one'\n    assert y()\n";
    let renamed = python.replace("test_a", "test_x_is_one");
    for (head, wanted) in [
        (python.replace('\'', "\""), vec![]),
        (renamed.clone(), vec![]),
        // A new name hides nothing that the test lost, and another new test with the same
        // assertion takes no place of one that is gone.
        (
            renamed.replace("    assert y()\n", ""),
            vec!["test test_a was removed"],
        ),
        (
            python.replace("test_a():\n", "test_b():\n    export()\n"),
            vec!["test test_a was removed"],
        ),
    ] {
        assert_eq!(
            changed("integrity_rename", "a_test.py", python, &head, None),
            wanted,
            "{head}"
        );
    }
}

/// A test that did not change gets no blame for its neighbor.
#[test]
fn the_test_that_lost_the_assertion_is_named() {
    let one = "def test_a():\n    assert f(1) == 200\n\n";
    let two = "def test_b():\n    g()\n    assert f(1) == 200\n";
    let base = format!("{one}{two}");
    assert_eq!(
        changed("integrity_blame", "a_test.py", &base, two, None),
        ["test test_a was removed"]
    );
    let less = base.replacen("    assert f(1) == 200\n", "    f(1)\n", 1);
    assert_eq!(
        changed("integrity_blame", "a_test.py", &base, &less, None),
        ["test_a no longer has `assert f(1)==200`"]
    );
}

/// Two files can each have a test with the same name.
#[test]
fn a_test_of_another_file_does_not_hide_a_removed_one() {
    let test = |url: &str| {
        format!(
            "it(\"returns 404\", () => {{\n  const res = get(\"{url}\");\n  \
             expect(res.status).toBe(404);\n}});\n"
        )
    };
    let name = "integrity_same_name";
    let gone = |more: &str| changed(name, "a_test.ts", &test("/user"), "", Some(more));
    assert_eq!(gone(&test("/order")), ["test returns 404 was removed"]);
    assert_eq!(gone(&test("/user")), Vec::<String>::new());
}

/// A function without a name belongs to the test around it.
#[test]
fn a_go_closure_keeps_the_name_of_its_test() {
    let base = "func TestAdd(t *testing.T) {\n\tfor _, tt := range rows {\n\t\t\
                t.Run(\"x\", func(t *testing.T) {\n\t\t\tif got := Add(tt.in); got != tt.want {\n\
                \t\t\t\tt.Errorf(\"x\")\n\t\t\t}\n\t\t})\n\t}\n}\n\n\
                func (s *Suite) TestB() {\n\ts.Equal(1, f())\n}\n";
    let head = base
        .replace("got != tt.want", "got == 0")
        .replace("s.Equal(1, f())", "f()");
    assert_eq!(
        changed("integrity_closure", "a_test.go", base, &head, None),
        [
            "TestAdd no longer has `if got:=Add(tt.in);got!=tt.want`",
            "TestB no longer has `s.Equal(1,f())`"
        ]
    );
}

/// Helpers that compare for the tests count too, and a name with these letters alone does not.
#[test]
fn the_name_of_a_test_file_has_a_word_for_it() {
    let source = "assert(x);\n";
    for (path, count) in [
        ("src/test-utils.ts", 1),
        ("src/a.e2e-spec.ts", 1),
        ("specs/a.ts", 1),
        ("internal/testutil/assert.go", 1),
        ("crates/test-support/src/b.go", 1),
        ("A.Tests/UserService_Create.cs", 1),
        ("src/TestA.java", 1),
        ("src/integrationTest/A.java", 1),
        ("src/JSONTest.java", 1),
        ("src/latest.ts", 0),
        ("src/contest/attestation.ts", 0),
        ("src/Testimonials.tsx", 0),
        ("src/special.ts", 0),
        ("src/UserSpec.ts", 1),
        ("internal/spec/load.go", 0),
        ("app/job_spec.py", 0),
        ("src/JobSpec.java", 0),
    ] {
        assert_eq!(
            read(Path::new(path), source).unwrap().len(),
            count,
            "{path}"
        );
    }
}

/// `#[cfg(test)]` can stand on something with no body. The code after it is no test code.
#[test]
fn a_rust_attribute_covers_its_own_item_only() {
    for item in [
        "struct A {\n    #[cfg(test)]\n    seen: Vec<u8>,\n    b: u8,\n}\n",
        "enum A {\n    #[cfg(test)]\n    B\n}\n",
        "fn a(#[cfg(test)] b: u8) {}\n",
        "#[cfg(test)]\nmod tests {}\n",
        "#[cfg(test)]\nmod tests;\n",
        "#[cfg(not(test))]\n",
        "#[cfg(not(any(test, feature = \"mock\")))]\n",
    ] {
        let source = format!("{item}fn f() {{\n    assert!(a);\n}}\n");
        assert_eq!(texts("src/lib.rs", &source), Vec::<String>::new(), "{item}");
    }
    for item in [
        "#[cfg(test)]\nfn f<A, B>(a: A) {\n",
        "#[cfg(all(test, not(miri)))]\nmod tests {\n",
        "#[cfg(test)]\nimpl<A, B> C<A, B> for D {\n",
        "#[proptest]\nfn f(a: u8) {\n",
    ] {
        let source = format!("{item}    assert!(a);\n}}\n");
        assert_eq!(texts("src/lib.rs", &source), ["assert!(a)"], "{item}");
    }
}

/// Two tests that share an assertion each count.
#[test]
fn one_of_two_equal_assertions_is_missed_when_it_goes() {
    let test = |name: &str, body: &str| format!("#[test]\nfn {name}() {{\n    {body}\n}}\n");
    let base = test("a", "assert!(x());") + &test("b", "assert!(x()); assert!(y());");
    let head = test("a", "assert!(x());") + &test("b", "assert!(y());");
    assert_eq!(
        changed("integrity_equal", "a_test.rs", &base, &head, None).len(),
        1
    );
}

/// The trailer explains the findings of the branch. They stay in the record.
#[test]
fn a_test_change_trailer_moves_the_findings() {
    let fixture = Fixture::new("integrity_trailer");
    fixture.write("a_test.py", "def test_a():\n    assert x() == 1\n");
    fixture.git_init();
    let base = fixture.commit("base");
    fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
    fixture.write("a_test.py", "def test_a():\n    assert x() == 2\n");
    let files = [PathBuf::from("a_test.py")];
    for (message, wanted) in [
        ("fix: x", QM),
        ("fix: x\n\nTest-change: fix", QM),
        (
            "fix: x\n\nTest-change: the new rule rounds up, so the expected value is now two",
            QM_DISCLOSED,
        ),
    ] {
        fixture.git(&["commit", "--quiet", "--allow-empty", "-am", message]);
        let output = check(&fixture, &base, &files);
        assert_eq!(output.findings.len(), 1);
        assert_eq!(output.findings[0].qm, wanted, "{message}");
    }
}

#[test]
fn a_change_without_code_skips() {
    let fixture = Fixture::new("integrity_no_code");
    fixture.write("a.md", "a\n");
    fixture.git_init();
    let base = fixture.commit("base");
    fixture.write("a.md", "b\n");
    let output = check(&fixture, &base, &[PathBuf::from("a.md")]);
    assert_eq!(output.skipped.as_deref(), Some("no compared code changed"));
}
