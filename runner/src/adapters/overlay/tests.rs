//! The adapter on small projects, with the real `cargo`.

use std::collections::BTreeMap;

use super::*;
use crate::fixture::Fixture;

const MANIFEST: &str =
    "[package]\nname = \"fee\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n";
const LOCK: &str = "version = 3\n\n[[package]]\nname = \"fee\"\nversion = \"0.1.0\"\n";

/// The code of a function with this result.
fn code(result: &str) -> String {
    format!("pub fn fee(sum: i64) -> i64 {{\n    {result}\n}}\n")
}

/// A test of that function.
fn test(name: &str, sum: i64, wanted: i64) -> String {
    format!("#[test]\nfn {name}() {{\n    assert_eq!(fee::fee({sum}), {wanted});\n}}\n")
}

/// The same inside of the file with the code.
fn inside(sum: i64, wanted: i64) -> String {
    let test = test("own", sum, wanted).replace("fee::fee", "super::fee");
    format!(
        "\n#[cfg(test)]\nmod tests {{\n    {}\n}}\n",
        test.trim_end().replace('\n', "\n    ")
    )
}

/// Code and tests of one side.
type Files = [String; 2];

/// What both rows say about a change with the title `title`.
fn said(name: &str, title: &str, base: &Files, head: &Files) -> [String; 2] {
    let files = |[code, test]: &Files| {
        let mut files = vec![("src/lib.rs", code.clone())];
        // Only a change of the text makes a change of the data.
        if test.contains("data.txt") {
            files.push(("tests/data.txt", test.clone()));
        }
        files.push(("tests/fee_test.rs", test.clone()));
        files
    };
    said_of(name, title, &files(base), &files(head))
}

/// The same for any files.
fn said_of(
    name: &str,
    title: &str,
    base: &[(&str, String)],
    head: &[(&str, String)],
) -> [String; 2] {
    let fixture = Fixture::new(&format!("overlay_{name}"));
    fixture.git_init();
    fixture.write(".gitignore", ".artifacts/\n");
    fixture.write("Cargo.toml", MANIFEST);
    fixture.write("Cargo.lock", LOCK);
    let write = |files: &[(&str, String)]| {
        for (path, text) in files {
            fixture.write(path, text);
        }
    };
    write(base);
    fixture.commit("feat: a fee");
    let commit = fixture.git(&["rev-parse", "HEAD"]).trim().to_owned();
    write(head);
    fixture.commit(title);
    let before = fixture.git(&["status", "--porcelain", "--ignored"]);
    let rooms = fixture.root().join(".artifacts/adapters");
    let room = Room::open(&rooms).unwrap();
    let request = Request {
        format: 1,
        id: String::new(),
        adapter: "overlay".to_owned(),
        tree: String::new(),
        bases: vec![commit],
        changed: Vec::new(),
        rows: vec![FIX.to_owned(), OLD.to_owned()],
        items: BTreeMap::new(),
        probes: Vec::new(),
        seed: 1,
        deadline_s: 600,
        folder: room.folder().display().to_string(),
        label: String::new(),
    };
    let evidence = ADAPTER.run(&request, &room).unwrap().checked(&request, &[]);
    assert_eq!(std::fs::read_dir(room.folder()).unwrap().count(), 0);
    drop(room);
    std::fs::remove_dir_all(fixture.root().join(".artifacts")).unwrap();
    assert_eq!(fixture.git(&["status", "--porcelain", "--ignored"]), before);
    assert_eq!(fixture.git(&["worktree", "list"]).lines().count(), 1);
    [FIX, OLD].map(|row| {
        let left = evidence
            .left_out_of(row)
            .map(|own| format!("unknown: {}", own.why));
        let found = evidence.facts_of(row).filter_map(|own| own.text.clone());
        let all: Vec<String> = found.chain(left).collect();
        if all.is_empty() {
            "clear".to_owned()
        } else {
            all.join(" | ")
        }
    })
}

#[test]
fn a_fix_needs_a_test_that_fails_without_it() {
    let base = [code("sum + 1"), test("one", 1, 2)];
    let head = |sum, wanted| {
        [
            code("sum * 2"),
            test("one", 1, 2) + &test("two", sum, wanted),
        ]
    };
    let [good, old] = said("fix_good", "fix: a", &base, &head(5, 10));
    assert_eq!([&*good, &*old], ["clear", "clear"]);
    let [bad, _] = said("fix_bad", "fix: a", &base, &head(1, 2));
    assert_eq!(
        bad,
        "every test in the changed test files also passes without the fix (2)"
    );
    let [other, _] = said("fix_not", "feat: a", &base, &head(1, 2));
    assert_eq!(other, "clear");
}

#[test]
fn tests_beside_the_code_are_parted_from_it() {
    let none = String::new;
    let base = [code("sum + 1") + &inside(1, 2), none()];
    let head = |sum, wanted| [code("sum * 2") + &inside(sum, wanted), none()];
    let [good, old] = said("inside_good", "fix: a", &base, &head(5, 10));
    assert_eq!([&*good, &*old], ["clear", "clear"]);
    let [bad, _] = said(
        "inside_bad",
        "fix: a",
        &base,
        &[code("sum + 1 + 0") + &inside(2, 3), none()],
    );
    assert!(bad.ends_with("also passes without the fix (1)"), "{bad}");
}

#[test]
fn an_old_test_that_fails_now_is_named() {
    let base = [code("sum + 1"), test("one", 1, 2)];
    let head = [code("sum + 2"), test("one", 1, 3)];
    let [_, old] = said("old_bad", "feat: a", &base, &head);
    assert!(
        old.starts_with("old tests that this change edits or deletes fail"),
        "{old}"
    );
    assert!(old.ends_with("one"), "{old}");
}

#[test]
fn a_tree_that_does_not_build_is_neither_red_nor_green() {
    let base = [code("sum + 1"), test("one", 1, 2)];
    let new = "#[test]\nfn two() {\n    assert_eq!(fee::other(), 1);\n}\n";
    let head = [
        code("sum + 1") + "pub fn other() -> i64 {\n    1\n}\n",
        new.to_owned(),
    ];
    let [fix, old] = said("build_base", "fix: a", &base, &head);
    assert_eq!([&*fix, &*old], ["unknown: the tool failed", "clear"]);
    let gone = [
        code("sum + 1").replace("fee", "cost"),
        new.replace("other()", "cost(0)"),
    ];
    let [_, broken] = said("build_head", "fix: a", &base, &gone);
    assert_eq!(broken, "unknown: the tool failed");
}

#[test]
fn a_test_that_says_two_things_proves_nothing() {
    let base = [code("sum + 1"), test("one", 1, 2)];
    let coin = "#[test]\nfn coin() {\n    let path = std::env::temp_dir().join(\"coin\");\n    \
                let is_new = std::fs::create_dir(&path).is_ok();\n    if !is_new {\n        \
                std::fs::remove_dir(&path).unwrap();\n    }\n    assert!(is_new);\n}\n";
    let [fix, _] = said("coin", "fix: a", &base, &[code("sum + 2"), coin.to_owned()]);
    assert_eq!(fix, "unknown: a part was not read");
}

#[test]
fn a_test_file_without_a_test_that_runs_is_unknown() {
    let none = |name: &str| format!("pub fn {name}() {{}}\n");
    let base = [code("sum + 1"), none("one")];
    let head = [code("sum + 2"), none("two")];
    let both = said("no_test", "fix: a", &base, &head);
    assert_eq!(both, ["unknown: a part was not read"; 2]);
}

#[test]
fn changed_data_can_reach_a_test_that_did_not_run() {
    let base = [code("sum + 1"), test("one", 1, 2)];
    let head = [code("sum * 2"), test("one", 1, 2) + "// See data.txt.\n"];
    let both = said("data", "fix: a", &base, &head);
    assert_eq!(both, ["unknown: a part was not read"; 2]);
}

/// Code reads its rate from a file that is in no language.
#[test]
fn a_fix_in_a_file_without_a_language_is_judged_as_well() {
    let code = "pub fn fee(sum: i64) -> i64 {\n    sum + \
                include_str!(\"rate.sql\").trim().parse::<i64>().unwrap()\n}\n";
    let files = |rate: &str, test: String| {
        [
            ("src/lib.rs", code.to_owned()),
            ("src/rate.sql", rate.to_owned()),
            ("tests/fee_test.rs", test),
        ]
    };
    let base = files("1", test("one", 1, 2));
    let head = files("3", test("one", 1, 4));
    let [good, old] = said_of("sql", "fix: a", &base, &head);
    assert_eq!(good, "clear");
    assert!(old.starts_with("old tests"), "{old}");
    let [bad, _] = said_of(
        "sql_bad",
        "fix: a",
        &base,
        &files(
            "3",
            "\n".to_owned() + &test("zero", 0, 0).replace("fee::fee(0)", "0"),
        ),
    );
    assert!(bad.ends_with("passes without the fix (1)"), "{bad}");
    // Nothing that runs has changed.
    let text = |own: &str| [("README.md", own.to_owned()), ("ci.yml", own.to_owned())];
    assert_eq!(
        said_of("no_code", "fix: a", &text("a"), &text("b")),
        ["clear"; 2]
    );
}

#[test]
fn a_doubt_stays_beside_a_finding() {
    let ignored = "#[test]\n#[ignore]\nfn slow() {}\n";
    let base = [code("sum + 1"), test("one", 1, 2) + ignored];
    let head = [code("sum + 2"), test("one", 1, 3) + ignored];
    let [_, old] = said("doubt", "feat: a", &base, &head);
    assert!(old.starts_with("old tests"), "{old}");
    assert!(old.ends_with("one | unknown: a part was not read"), "{old}");
}

/// Only one of the tests in the file is built.
#[test]
fn a_test_that_was_not_built_is_a_doubt() {
    let gated = "#[test]\n#[cfg(windows)]\nfn gated() {}\n";
    let base = [code("sum + 1"), test("one", 1, 2)];
    let head = [code("sum * 2"), test("one", 1, 2) + gated];
    let [fix, _] = said("gated", "fix: a", &base, &head);
    assert_eq!(fix, "unknown: a part was not read");
}

#[test]
fn a_module_of_helpers_beside_a_module_with_tests_is_a_doubt() {
    let lib = |result: &str, sum: i64| {
        code(result) + "#[cfg(test)]\nmod testing;\n" + &inside(sum, sum + 1)
    };
    let helper = |own: &str| format!("pub fn {own}() {{}}\n");
    let base = [
        ("src/lib.rs", lib("sum + 1", 1)),
        ("src/tests/testing.rs", helper("a")),
    ];
    let head = [
        ("src/lib.rs", lib("sum + 1 + 0", 2)),
        ("src/tests/testing.rs", helper("b")),
    ];
    let place = |files: [(&'static str, String); 2]| {
        files.map(|(path, text)| {
            (
                path,
                text.replace(
                    "mod testing;",
                    "#[path = \"tests/testing.rs\"]\nmod testing;",
                ),
            )
        })
    };
    let [fix, _] = said_of("helpers", "fix: a", &place(base), &place(head));
    assert_eq!(fix, "unknown: a part was not read");
}

/// Tests of other makers have other marks. Here they stand before the code.
#[test]
fn tests_with_any_mark_between_the_code_are_a_doubt() {
    for (at, mark) in ["#[tokio::test]", "#[test_case(1)]", "#[rstest]"]
        .iter()
        .enumerate()
    {
        let code = |wanted: i64| {
            let test = format!(
                "    {mark}\n    async fn a() {{ assert_eq!(super::fee(1), {wanted}); }}\n"
            );
            format!("#[cfg(test)]\nmod early {{\n{test}}}\n") + &code(&format!("sum + {wanted}"))
        };
        let files = |wanted| [("src/lib.rs", code(wanted))];
        let [_, old] = said_of(&format!("mark_{at}"), "feat: a", &files(1), &files(2));
        assert_eq!(old, "unknown: a part was not read", "{mark}");
    }
}

/// The first tests of a file break no old one.
#[test]
fn a_file_that_gets_its_first_tests_had_no_old_ones() {
    let base = [("src/lib.rs", code("sum + 1"))];
    let head = [("src/lib.rs", code("sum + 2") + &inside(1, 3))];
    let both = said_of("first_tests", "fix: a", &base, &head);
    assert_eq!(both, ["clear"; 2]);
}

/// The base has a link where the head has a folder. What is written there must not leave the copy.
#[cfg(unix)]
#[test]
fn a_link_in_the_copy_leads_nothing_out_of_it() {
    use std::os::unix::fs::symlink;
    let outside = Fixture::new("overlay_link_outside");
    outside.write("fee_test.rs", "mine");
    outside.write("part.rs", "mine");
    let fixture = Fixture::new("overlay_link");
    fixture.git_init();
    fixture.write("src/lib.rs", &code("sum + 1"));
    std::fs::create_dir(fixture.root().join("tests")).unwrap();
    symlink(outside.root(), fixture.root().join("tests/inner")).unwrap();
    symlink(
        outside.root().join("part.rs"),
        fixture.root().join("src/part.rs"),
    )
    .unwrap();
    fixture.commit("feat: a fee");
    let base = fixture.git(&["rev-parse", "HEAD"]).trim().to_owned();
    std::fs::remove_file(fixture.root().join("tests/inner")).unwrap();
    std::fs::remove_file(fixture.root().join("src/part.rs")).unwrap();
    fixture.write("src/lib.rs", &code("sum * 2"));
    fixture.write("src/part.rs", &(code("sum") + &inside(1, 1)));
    fixture.write("tests/inner/fee_test.rs", &test("one", 1, 2));
    fixture.commit("fix: a");
    let room = Room::open(fixture.root()).unwrap();
    let until = Instant::now() + Duration::from_secs(600);
    let set = crate::engine::sources(fixture.root(), Some(&base), &Limits::report(until)).unwrap();
    let mut tree = Tree::new(&set, room.folder()).unwrap();
    assert!(tree.is_mixed, "nobody parts the tests of a link");
    let mixed = tree.switch(Side::Base, Side::Head);
    assert_eq!(mixed, Err(Reason::UnknownForm));
    for name in ["fee_test.rs", "part.rs"] {
        let text = std::fs::read_to_string(outside.root().join(name)).unwrap();
        assert_eq!(text, "mine", "{name}");
    }
}

/// People keep the files of all builds in one folder. Cargo names a crate by its place in the
/// workspace, so there the sides of the change and other projects would pass for each other.
#[test]
fn a_build_folder_for_all_projects_is_not_used() {
    let shared = Fixture::new("overlay_shared_builds");
    let settings = format!(
        "[build]\nbuild-dir = '{0}/build'\ntarget-dir = '{0}/target'\n",
        shared.root().display()
    );
    let files = |result: &str, wanted: i64| {
        [
            (".cargo/config.toml", settings.clone()),
            ("src/lib.rs", code(result)),
            ("tests/fee_test.rs", test("one", 1, wanted)),
        ]
    };
    let base = files("sum + 1", 2);
    let both = said_of("shared", "fix: a", &base, &files("sum + 2", 3));
    assert_eq!(both[0], "clear");
    let left = std::fs::read_dir(shared.root()).unwrap().count();
    assert_eq!(left, 0, "a build wrote outside of its room");
}
