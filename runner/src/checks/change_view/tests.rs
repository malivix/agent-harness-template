//! For each measure a planted case that the view names and a harmless look-alike.

use std::path::PathBuf;

use super::*;
use crate::config::project::{DEFAULTS, Project};
use crate::fixture::Fixture;
use crate::git::Changes;
use crate::record::StepState;

type Files<'a> = &'a [(&'a str, &'a str)];

fn write(fixture: &Fixture, files: Files<'_>) {
    for (path, text) in files {
        if text.is_empty() {
            std::fs::remove_file(fixture.root().join(path)).unwrap();
        } else {
            fixture.write(path, text);
        }
    }
}

fn read_view(fixture: &Fixture, base: &str, records: &[StepRecord]) -> Vec<String> {
    with_context(fixture, base, |ctx| {
        let view = View::read(ctx, base, records).unwrap();
        shown(fixture, &view)
    })
}

/// The lines at the end of a run in which no row was judged.
fn shown(fixture: &Fixture, view: &View) -> Vec<String> {
    let folder = fixture.root().join("target");
    std::fs::create_dir_all(&folder).unwrap();
    profile::finish(None, &folder, Some(&view.findings()))
}

fn with_context<T>(fixture: &Fixture, base: &str, act: impl Fn(&CheckContext<'_>) -> T) -> T {
    with_policy(fixture, base, &DEFAULTS, act)
}

fn with_policy<T>(
    fixture: &Fixture,
    base: &str,
    policy: &Project,
    act: impl Fn(&CheckContext<'_>) -> T,
) -> T {
    let root = fixture.root();
    let changed = git::changed_files(root, Some(base), Changes::WorkingTree).unwrap();
    let ctx = CheckContext {
        reading: None,
        project: &DEFAULTS,
        policy,
        root,
        merge_base: Some(base),
        staged: false,
        ci: false,
        changed_files: &changed,
        packages: &[],
        approval: None,
        place: crate::verify::plan::Place::Local,
    };
    act(&ctx)
}

/// The findings of a change from `old` to `new`, which stays open or is one commit, without the
/// place for a reason. An empty text removes a file.
fn view(old: Files<'_>, new: Files<'_>, message: Option<&str>) -> Vec<String> {
    let name = std::thread::current().name().unwrap().replace("::", "_");
    let fixture = Fixture::new(&name);
    fixture.write("README.md", "base\n");
    write(&fixture, old);
    fixture.git_init();
    let base = fixture.commit("chore: start");
    write(&fixture, new);
    if let Some(message) = message {
        fixture.commit(message);
    }
    let lines = read_view(&fixture, &base, &[]);
    lines
        .into_iter()
        .skip(1)
        .map(|line| bare(&line).trim().to_owned())
        .collect()
}

fn bare(line: &str) -> &str {
    line.split_once(" (reason: ").map_or(line, |(text, _)| text)
}

/// Asserts that a new file with `text` gives `wanted`, or nothing for an empty one.
fn added(rows: &[(&str, &str, &str)]) {
    for (path, text, wanted) in rows {
        let found = view(&[], &[(path, text)], None);
        let wanted: Vec<&str> = Some(*wanted)
            .filter(|one| !one.is_empty())
            .into_iter()
            .collect();
        assert_eq!(found, wanted, "{path}: {text}");
    }
}

#[test]
fn a_large_change_is_named_and_a_move_or_a_page_is_not() {
    let code: String = (0..401)
        .map(|at| ["go(", &at.to_string(), ");\n"].concat())
        .collect();
    let found = view(&[], &[("src/a.rs", &code)], None);
    assert_eq!(found, ["weak   changed lines 401 (limit 400)"]);
    let moved = [("src/a.rs", ""), ("src/b.rs", &*code)];
    assert_eq!(view(&[("src/a.rs", &code)], &moved, None), [""; 0]);
    assert_eq!(
        view(&[], &[("a.md", &code), ("tests/a.rs", &code)], None),
        [""; 0]
    );
}

#[test]
fn a_new_type_escape_is_named_in_each_form() {
    let one = "weak   new type escape: a.ts:1 `any`";
    added(&[
        ("a.ts", "const a = b as any;\n", one),
        ("a.ts", "function a(b: any) { c(b); }\n", one),
        ("a.ts", "type A = Array<any>;\n", one),
        ("a.ts", "type A = Record<string, any>;\n", one),
        ("a.ts", "const a = <any>b;\n", one),
        (
            "a.ts",
            "const a = b as unknown as A;\n",
            "weak   new type escape: a.ts:1 `as unknown as`",
        ),
        (
            "a.ts",
            "// @ts-ignore\nb();\n",
            "weak   new type escape: a.ts:1 `@ts-ignore`",
        ),
        ("a.test.ts", "const a = b as any;\n", ""),
        (
            "a.py",
            "a = b()  # type: ignore\n",
            "weak   new type escape: a.py:1 `type: ignore`",
        ),
        // A value or a key with this name, text, and another language.
        ("a.ts", "const any = 1; const a = b ? c : any;\n", ""),
        (
            "a.ts",
            "import { any } from 'a'; const a = { match: any };\n",
            "",
        ),
        ("a.ts", "const a = { any: 1 }; b(a.any);\n", ""),
        ("a.tsx", "const a = <p>any page</p>;\n", ""),
        ("a.ts", "const a = 'b as any'; // as any\n", ""),
        ("a.js", "const a = { match: any };\n", ""),
        (
            "a.ts",
            "import { b, any } from 'a'; const a = { match: any };\n",
            "",
        ),
        ("a.tsx", "const a = <p>Is there: any</p>;\n", ""),
        // A method or a call with this name hides nothing else.
        (
            "a.ts",
            "interface A { any(b: string[]): boolean }\nconst a = b as any;\n",
            "weak   new type escape: a.ts:2 `any`",
        ),
        (
            "a.ts",
            "const a = [any(b)];\nconst c = b as any;\n",
            "weak   new type escape: a.ts:2 `any`",
        ),
        // The braces of an export below do not hold the `any` above them.
        ("a.ts", "f(b as any, c);\nexport { d } from './d';\n", one),
        (
            "a.ts",
            "const a: A<c, any, d> = b;\nexport { d } from './d';\n",
            one,
        ),
        (
            "a.ts",
            "const a: (any)[] = [];\nconst c = b as any;\n",
            "weak   new type escape: a.ts:2 `any`",
        ),
        (
            "a.ts",
            "export { b, any } from 'a'; const a = { match: any };\n",
            "",
        ),
        ("a.py", "a = b()  # type: ignore[attr-defined]\n", ""),
    ]);
}

#[test]
fn a_new_suppression_of_all_rules_is_named() {
    added(&[
        (
            "a.rs",
            "#[allow(warnings)]\nfn a() {}\n",
            "medium blanket suppression: a.rs:1 `allow(warnings)`",
        ),
        (
            "tests/a.rs",
            "#![cfg_attr(test, allow(clippy::all))]\n",
            "medium blanket suppression: tests/a.rs:1 `allow(clippy::all)`",
        ),
        (
            "a.py",
            "import b  # noqa\n",
            "medium blanket suppression: a.py:1 `noqa`",
        ),
        (
            "a.ts",
            "/* eslint-disable */\nb();\n",
            "medium blanket suppression: a.ts:1 `eslint-disable`",
        ),
        (
            "a.go",
            "package a\n\nvar a = b() //nolint\n",
            "medium blanket suppression: a.go:3 `nolint`",
        ),
        (
            "a.rs",
            "#[allow(dead_code)]\nfn a() { warnings(allow); }\n",
            "",
        ),
        ("a.py", "import b  # noqa: F401\n", ""),
        ("a.ts", "// eslint-disable-next-line no-eval\nb();\n", ""),
        ("a.go", "package a\n\nvar a = b() //nolint:gosec\n", ""),
        ("a.py", "a = \"# noqa\"\n", ""),
    ]);
}

#[test]
fn a_reason_is_a_comment_of_three_words() {
    let bare = "weak   new type escape: a.ts:2 `any`";
    added(&[
        (
            "a.ts",
            "// The library has no types.\nconst a = b as any;\n",
            "",
        ),
        (
            "a.ts",
            "\nconst a = b as any; // the library lacks types\n",
            "",
        ),
        (
            "a.ts",
            "\n// @ts-ignore the library lacks types\nb();\n",
            "",
        ),
        (
            "a.ts",
            "// eslint-disable-next-line -- b reads decimals only\nb();\n",
            "",
        ),
        (
            "a.py",
            "a = b()  # type: ignore  # the stubs are wrong\n",
            "",
        ),
        ("a.ts", "// cast\nconst a = b as any;\n", bare),
        ("a.ts", "// needed here\nconst a = b as any;\n", bare),
        (
            "a.ts",
            "/** Reads all the names. */\nconst a = b as any;\n",
            bare,
        ),
        (
            "a.ts",
            "c(); // this is about c\nconst a = b as any;\n",
            bare,
        ),
    ]);
}

#[test]
fn an_escape_that_moved_is_not_new() {
    let text = "const a = b as any;\n";
    let old = [("a.ts", text)];
    assert_eq!(view(&old, &[("a.ts", ""), ("c.ts", text)], None), [""; 0]);
    assert_eq!(
        view(&old, &[("a.ts", &format!("{text}c();\n"))], None),
        [""; 0]
    );
    let twice = view(&old, &[("a.ts", &text.repeat(3))], None);
    assert_eq!(twice, ["weak   new type escape: a.ts:2 `any`, 2 times"]);
}

#[test]
fn a_new_dependency_is_named_in_each_manifest() {
    let cases = [
        (
            "Cargo.toml",
            "[dependencies]\na = \"1\"\n",
            "b = \"1\"\n",
            3,
        ),
        (
            "Cargo.toml",
            "[dependencies]\na = \"1\"\n",
            "[dependencies.b]\nversion = \"1\"\n",
            3,
        ),
        (
            "Cargo.toml",
            "[dependencies]\na = \"1\"\n",
            "b.version = \"1\"\n",
            3,
        ),
        ("requirements.txt", "a==1\n", "b>=2\n", 2),
        (
            "go.mod",
            "module x.y/z\n\nrequire a.b/a v1.0.0\n",
            "require b v1.0.0\n",
            4,
        ),
        (
            "pyproject.toml",
            "[project]\ndependencies = [\"a\"]\n[build-system]\n",
            "requires = [\"b\"]\n",
            4,
        ),
    ];
    for (path, old, more, line) in cases {
        let more = if path == "go.mod" {
            more.replace(" b ", " b.c/b ")
        } else {
            more.to_owned()
        };
        let name = if path == "go.mod" { "b.c/b" } else { "b" };
        let new = format!("{old}{more}");
        let found = view(&[(path, old)], &[(path, &new)], None);
        assert_eq!(
            found,
            [format!("medium new dependency: {path}:{line} {name}")]
        );
        let newer = new.replace('1', "3");
        assert_eq!(
            view(&[(path, &new)], &[(path, &newer)], None),
            [""; 0],
            "{path}"
        );
    }
    let old = "{\"name\": \"x\"}\n";
    for key in ["dependencies", "devDependencies", "peerDependencies"] {
        let new = format!("{{\"{key}\":\n{{\"b\": \"1\", \"c\": \"workspace:*\"}}}}\n");
        let found = view(&[("package.json", old)], &[("package.json", &new)], None);
        assert_eq!(found, ["medium new dependency: package.json:2 b"], "{key}");
        // Another manifest of the project has it, or is it.
        let other = [("package.json", old), ("p/package.json", &*new)];
        assert_eq!(view(&other, &[("package.json", &new)], None), [""; 0]);
        let own = [
            ("package.json", old),
            ("p/package.json", "{\"name\": \"b\"}\n"),
        ];
        assert_eq!(view(&own, &[("package.json", &new)], None), [""; 0]);
    }
}

/// A new major version of a Go module has a new path, but it is the same package.
#[test]
fn a_go_major_version_is_not_a_new_dependency() {
    let file = |name: &str| format!("module x.y/z\n\nrequire {name} v1.0.0\n");
    let check = |old: &str, new: &str| {
        let (old, new) = (file(old), file(new));
        view(&[("go.mod", &old)], &[("go.mod", &new)], None)
    };
    for (old, new) in [
        ("a.b/c/d", "a.b/c/d/v2"),
        ("a.b/c/d/v93", "a.b/c/d/v94"),
        ("gopkg.in/yaml.v2", "gopkg.in/yaml.v3"),
    ] {
        assert_eq!(check(old, new), [""; 0], "{new}");
    }
    assert_eq!(
        check("a.b/c/d", "a.b/c/e/v2"),
        ["medium new dependency: go.mod:3 a.b/c/e/v2"]
    );
}

#[test]
fn a_commit_body_gives_the_reason_for_a_dependency() {
    let old = [("package.json", "{}\n")];
    let new = [(
        "package.json",
        "{\"dependencies\": {\"@a/left-pad\": \"1\"}}\n",
    )];
    let found = ["medium new dependency: package.json:1 @a/left-pad"];
    for (message, wanted) in [
        ("feat: a\n\nThe table needs `@a/left-pad`.\n", &found[..0]),
        ("feat: a\n\nThe table needs\n@a/left-pad.\n", &found[..0]),
        ("feat: the table needs @a/left-pad", &found),
        ("feat: a\n\nAdd @a/left-pad.\n", &found),
        ("feat: a\n\nThe table needs @a/left-pad-two.\n", &found),
    ] {
        assert_eq!(view(&old, &new, Some(message)), wanted, "{message}");
    }
}

/// A chance word clears nothing: only a commit to a manifest gives a reason, and no trailer does.
#[test]
fn a_trailer_or_another_commit_is_no_reason_for_a_dependency() {
    let old = [("requirements.txt", "a==1\n")];
    let new = [("requirements.txt", "a==1\nclaude==1\n")];
    let trailer =
        "feat: a\n\nThe text.\n\nHarness-change: x\nCo-Authored-By: Claude A <a@b.invalid>\n";
    assert_eq!(view(&old, &new, Some(trailer)).len(), 1);

    let fixture = Fixture::new("change_view_other_commit");
    fixture.write("requirements.txt", "a==1\n");
    fixture.git_init();
    let base = fixture.commit("chore: start");
    fixture.write("requirements.txt", "a==1\ndebug==1\n");
    fixture.commit("feat: a");
    fixture.write("README.md", "a\n");
    fixture.commit("docs: a\n\nThe debug output was hard to read.\n");
    assert_eq!(read_view(&fixture, &base, &[]).len(), 2);
}

#[test]
fn the_full_name_or_the_address_of_a_go_module_gives_the_reason() {
    let old = [("go.mod", "module x.y/z\n")];
    let new = [(
        "go.mod",
        "module x.y/z\n\nrequire github.com/spf13/cobra v1.0.0\n",
    )];
    for (body, wanted) in [
        ("The flags need github.com/spf13/cobra.", 0),
        ("See https://github.com/spf13/cobra for the flags.", 0),
        ("Use cobra for the command line flags.", 1),
    ] {
        let message = format!("feat: a\n\n{body}\n");
        assert_eq!(view(&old, &new, Some(&message)).len(), wanted, "{body}");
    }
}

/// A project can give the trailer another name.
#[test]
fn a_hint_names_the_trailer_of_the_project() {
    let fixture = Fixture::new("change_view_own_trailer");
    fixture.write("src/a.py", "a = 1\n");
    fixture.git_init();
    let base = fixture.commit("chore: start");
    fixture.write("src/a.py", "a = 2\n");
    fixture.commit("fix: a");
    let mut own = DEFAULTS.clone();
    own.commits.test_change_trailer = "Proof".to_owned();
    let lines = with_policy(&fixture, &base, &own, |ctx| {
        let view = View::read(ctx, &base, &[]).unwrap();
        shown(&fixture, &view)
    });
    assert!(
        lines[1].ends_with(" (reason: `Proof: <why in 8 words>` in a commit)"),
        "{lines:?}"
    );
}

#[test]
fn a_medium_line_says_where_its_reason_goes() {
    let fixture = Fixture::new("change_view_reasons");
    fixture.write("src/a.py", "a = 1\n");
    fixture.write("requirements.txt", "a==1\n");
    fixture.write(OWN, "\"new copy\" = { level = \"medium\", over = 0 }\n");
    fixture.git_init();
    let base = fixture.commit("chore: start");
    fixture.write("src/a.py", &format!("import {} # noqa\n", "b".repeat(300)));
    fixture.write("requirements.txt", "a==1\nb==1\n");
    fixture.commit(&format!("fix: {}", "long ".repeat(60)));
    let lines = read_view(&fixture, &base, &[record("QM-22", 1)]);
    let wanted = [
        ("fix without", "`Test-change: <why in 8 words>` in a commit"),
        (
            "new dependency",
            "its full name in the body of a commit to a manifest",
        ),
        ("blanket", "three words in a comment on its line"),
        (
            "new copy",
            "`Duplicate-code: <file> <why in 8 words>` in a commit",
        ),
    ];
    assert_eq!(lines.len(), 5, "{lines:#?}");
    for (line, (measure, place)) in lines.iter().skip(1).zip(wanted) {
        assert!(line.starts_with(&format!("  medium {measure}")), "{line}");
        assert!(line.ends_with(&format!(" (reason: {place})")), "{line}");
        assert!(line.chars().count() <= 200, "{line}");
    }
}

#[test]
fn an_error_is_one_clean_line() {
    let error = rules(Some("\"new copy\" = {\n level = \"high\" }\n")).unwrap_err();
    let text = one_line(&error.to_string());
    assert!(!text.contains(char::is_control), "{text}");
    assert!(text.contains("harness/measures.toml"), "{text}");
    assert!(text.contains("unknown variant `high`"), "{text}");
    assert_eq!(one_line("a\u{1b}b\nc"), "a?b");
}

#[test]
fn a_fix_without_a_test_is_named() {
    let old = [
        (
            "src/a.rs",
            "fn a() -> u8 { 1 }\n#[cfg(test)]\nmod tests {}\n",
        ),
        ("tests/a.rs", "fn b() {}\n"),
    ];
    let code = (
        "src/a.rs",
        "fn a() -> u8 { 2 }\n#[cfg(test)]\nmod tests {}\n",
    );
    let fix = Some("fix: count from two");
    let found = view(&old, &[code], fix);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("medium fix without a test: "),
        "{found:?}"
    );
    assert!(found[0].ends_with(" `fix: count from two`"), "{found:?}");
    // A blank line in a test file proves nothing.
    assert_eq!(
        view(&old, &[code, ("tests/a.rs", "\nfn b() {}\n")], fix).len(),
        1
    );
    let own = (
        "src/a.rs",
        "fn a() -> u8 { 2 }\n#[cfg(test)]\nmod tests { fn c() {} }\n",
    );
    let fine: [(Files<'_>, &str); 7] = [
        (&[code, ("tests/a.rs", "fn c() {}\n")], "fix: a"),
        (&[code, ("tests/a.snap", "2\n")], "fix: a"),
        (&[own], "fix: a"),
        (&[code], "feat: a"),
        (&[code], "fix(deps): a"),
        (
            &[code],
            "fix: a\n\nThe text.\n\nTest-change: no test can show this one here at all",
        ),
        (
            &[(
                "src/a.rs",
                "// b\nfn a() -> u8 { 1 }\n#[cfg(test)]\nmod tests {}\n",
            )],
            "fix: a",
        ),
    ];
    for (new, message) in fine {
        assert_eq!(
            view(&old, new, Some(message)),
            [""; 0],
            "{message}: {new:?}"
        );
    }
}

/// A scope is a whole word before the first colon: `builder`, `pricing` and `linter` are products.
#[test]
fn only_a_whole_scope_word_frees_a_fix_from_its_test() {
    let (old, new) = ([("src/a.py", "a = 1\n")], [("src/a.py", "a = 2\n")]);
    for (header, wanted) in [
        ("fix(pricing): a", 1),
        ("fix(decimal): a", 1),
        ("fix(builder): a", 1),
        ("fix(content-type-builder): a", 1),
        ("fix(linter)!: a", 1),
        ("fix: crash at start (seen in ci)", 1),
        ("fix: b (ci): c", 1),
        ("fix(ci): a", 0),
        ("fix(CI)!: a", 0),
        ("fix(web/build): a", 0),
        ("fix(deps-dev): a", 0),
    ] {
        assert_eq!(view(&old, &new, Some(header)).len(), wanted, "{header}");
    }
}

/// The findings after a test commit and then a fix of `product`.
fn test_first(product: &str, test: (&str, &str)) -> usize {
    let name = format!("change_view_first_{product}_{}", test.0).replace(['/', '.'], "_");
    let fixture = Fixture::new(&name);
    fixture.write(product, "a = 1\n");
    fixture.git_init();
    let base = fixture.commit("chore: start");
    fixture.write(test.0, test.1);
    fixture.commit("test: show it");
    fixture.write(product, "a = 2\n");
    fixture.commit("fix: a");
    let lines = read_view(&fixture, &base, &[]);
    lines.iter().filter(|line| line.contains(" fix ")).count()
}

#[test]
fn a_test_before_its_fix_counts_when_it_belongs_to_it() {
    for (product, test) in [
        ("src/user.py", ("tests/test_user.py", "b = 1\n")),
        ("src/user.service.ts", ("test/user.spec.ts", "b();\n")),
        ("src/user/index.ts", ("src/user/user.test.ts", "b();\n")),
        ("src/user/mod.rs", ("src/user/tests.rs", "fn b() {}\n")),
        ("src/user/parse.rs", ("src/user/tests.rs", "fn b() {}\n")),
        ("a/user.go", ("a/all_test.go", "package a\n")),
        (
            "src/user.ts",
            ("e2e/b.test.ts", "import { c } from '../src/user';\n"),
        ),
        (
            "src/user.py",
            ("tests/test_b.py", "from app.user import c\n"),
        ),
        ("src/user.py", ("tests/snapshots/user.snap", "2\n")),
    ] {
        assert_eq!(test_first(product, test), 0, "{product} {test:?}");
    }
    for (product, test) in [
        ("src/user.py", ("tests/test_b.py", "b = 'the user'\n")),
        (
            "src/user.ts",
            ("src/b.test.ts", "import { c } from './users';\n"),
        ),
        ("src/index.ts", ("web/index.test.ts", "b();\n")),
        ("a/user.go", ("b/all_test.go", "package b\n")),
        ("src/user.py", ("tests/snapshots/b.snap", "2\n")),
    ] {
        assert_eq!(test_first(product, test), 1, "{product} {test:?}");
    }
}

/// A pushed fix keeps its message, so a later commit can give the reason.
#[test]
fn a_later_trailer_gives_the_reason_for_a_fix() {
    let fixture = Fixture::new("change_view_later_reason");
    fixture.write("src/a.py", "a = 1\n");
    fixture.git_init();
    let base = fixture.commit("chore: start");
    fixture.write("src/a.py", "a = 2\n");
    fixture.commit("fix: a");
    assert_eq!(read_view(&fixture, &base, &[]).len(), 2);
    fixture.write("README.md", "a\n");
    fixture.commit("docs: a\n\nThe text.\n\nTest-change: only the real device shows the fault");
    assert_eq!(read_view(&fixture, &base, &[]), [""; 0]);
}

/// A test that follows the fix proves it. One before it that names something else does not.
#[test]
fn a_test_after_the_fix_counts() {
    let fixture = Fixture::new("change_view_fix_order");
    fixture.write("src/a.py", "a = 1\n");
    fixture.git_init();
    let base = fixture.commit("chore: start");
    fixture.write("tests/test_b.py", "b = 1\n");
    fixture.commit("test: b");
    fixture.write("src/a.py", "a = 2\n");
    fixture.commit("fix: a");
    assert_eq!(read_view(&fixture, &base, &[]).len(), 2);
    fixture.write("tests/test_a.py", "a = 1\n");
    assert_eq!(read_view(&fixture, &base, &[]), [""; 0]);
    fixture.commit("test: a");
    assert_eq!(read_view(&fixture, &base, &[]), [""; 0]);
}

fn record(qm: &str, count: usize) -> StepRecord {
    let finding = |at: usize| Finding {
        qm: qm.to_owned(),
        path: Some(PathBuf::from("a\nb.rs")),
        line: Some(1),
        value: None,
        limit: None,
        message: format!("number {at}"),
        fix: String::new(),
    };
    StepRecord {
        step: qm.to_owned(),
        examined: 1,
        expected: None,
        unread: Vec::new(),
        state: StepState::Ok,
        findings: (0..count).map(finding).collect(),
    }
}

/// At most ten lines, medium first, and the rest in the log.
#[test]
fn the_view_is_short_and_shows_the_copies() {
    let fixture = Fixture::new("change_view_short");
    fixture.write("target/keep", "");
    fixture.write("README.md", "a\n");
    fixture.git_init();
    let base = fixture.commit("chore: start");
    let escapes: String = ('a'..'f')
        .flat_map(|name| [String::from(name), ": any;\n".to_owned()])
        .collect();
    fixture.write("src/a.ts", &format!("interface A {{\n{escapes}}}\n"));
    assert_eq!(read_view(&fixture, &base, &[record("QM-40", 4)]).len(), 2);
    fixture.write("src/b.ts", "eslint(); // eslint-disable-line\n");
    let lines = read_view(&fixture, &base, &[record("QM-22", 5)]);
    let starts: Vec<&str> = lines.iter().map(|line| line.get(..24).unwrap()).collect();
    assert_eq!(starts[1], "  medium blanket suppres");
    assert!(
        lines[2].starts_with("  weak   new type escape: "),
        "{lines:#?}"
    );
    assert_eq!(starts[3..6], ["  weak   new copy: a?b.r"; 3]);
    assert!(lines[6].starts_with("  and 2 more: "), "{lines:#?}");
    assert_eq!(lines.len(), 7);
    let all = std::fs::read_to_string(fixture.root().join("target/change-view.log")).unwrap();
    assert_eq!(all.lines().count(), 7, "{all}");
}

/// A project without the step `measures` sees as many lines as before the engine.
#[test]
fn the_view_alone_has_at_most_ten_lines() {
    let found = |measure| {
        let text = move |at| (Level::Weak, Found::one(measure, &format!("{at}")));
        (0..4).map(text)
    };
    let view = View {
        rows: found("a").chain(found("b")).chain(found("c")).collect(),
        ..View::default()
    };
    let fixture = Fixture::new("change_view_ten");
    let log = fixture.root().join("target/change-view.log");
    let lines = shown(&fixture, &view);
    assert_eq!(lines.len(), 10, "{lines:#?}");
    assert!(lines[9].starts_with("  and 4 more: "), "{lines:#?}");
    assert_eq!(std::fs::read_to_string(log).unwrap().lines().count(), 12);
}

/// The row of a step gets short only when the view has all that the step found.
#[test]
fn a_finding_that_the_view_leaves_out_stays_in_its_row() {
    let (copies, tests) = (record("QM-22", 2), record("QM-40", 1));
    let shown = |own: Option<&str>| {
        let found = copies.findings.iter().filter_map(copied).collect();
        View::new(&rules(own).unwrap(), found)
    };
    assert!(shown(None).holds(&copies));
    assert!(!shown(None).holds(&tests));
    assert!(!shown(None).holds(&record("QM-22", 3)));
    let off = "\"new copy\" = { level = \"off\", over = 0 }";
    assert!(!shown(Some(off)).holds(&copies));
}

/// The rows at the merge base count, not those that the change writes.
#[test]
fn a_change_cannot_loosen_its_own_measures() {
    let off = "\"new type escape\" = { level = \"off\", over = 0 }\n";
    let escape = ("a.ts", "const a = b as any;\n");
    assert_eq!(view(&[], &[(OWN, off), escape], None).len(), 1);
    assert_eq!(view(&[(OWN, off)], &[escape], None), [""; 0]);
    // A row of the engine stands in the same file.
    let row = rules(Some("[function-length]\nlevel = \"off\"\n")).unwrap();
    assert_eq!(row.len(), rules(None).unwrap().len());
    drop(rules(Some("\"no such\" = { level = \"off\", over = 0 }")).unwrap_err());
    drop(rules(Some("\"changed lines\" = { level = \"strong\", over = 0 }")).unwrap_err());
}
