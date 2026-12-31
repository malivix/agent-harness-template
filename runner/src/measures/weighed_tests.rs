//! The five rows that weigh their doubts, in real repositories: a doubt that only looks like the old
//! one is news, and an old one is never clear.

use std::os::unix::fs::symlink;

use crate::checks::ReadingCell;
use crate::checks::measures::judge_rows;
use crate::engine::Limits;
use crate::engine::answer::{Newness, Outcome};
use crate::engine::facts::FactSet;
use crate::fixture::Fixture;
use crate::measures::{Catalog, RunWhen};

const INVENTED: &str = "invented-packages";
const UNDECLARED: &str = "undeclared-dependencies";
const UNUSED: &str = "unused-dependencies";
const CYCLE: &str = "new-dependency-cycle";
const OPEN_TEST: &str = "tests-without-check";

const PYPROJECT: (&str, &str) = (
    "pyproject.toml",
    "[project]\nname = 'demo'\ndependencies = ['PyYAML']\n",
);
const UV: (&str, &str) = (
    "uv.lock",
    "version = 1\n[[package]]\nname = 'pyyaml'\nversion = '6'\nsource = { registry = 'r' }\n",
);
const PACKAGE: (&str, &str) = ("package.json", r#"{"name": "demo"}"#);

/// A text with `->` at its start is a link, and `@FF@` is a byte that no text has.
type Files<'a> = &'a [(&'a str, &'a str)];

fn put(fixture: &Fixture, sets: &[Files<'_>]) {
    for entry in std::fs::read_dir(fixture.root()).unwrap() {
        let path = entry.unwrap().path();
        if path.ends_with(".git") {
            continue;
        }
        if path.is_dir() {
            std::fs::remove_dir_all(path).unwrap();
        } else {
            std::fs::remove_file(path).unwrap();
        }
    }
    fixture.write("notes.txt", "one\n");
    for (path, text) in sets.iter().copied().flatten() {
        let place = fixture.root().join(path);
        if let Some(target) = text.strip_prefix("->") {
            symlink(target, place).unwrap();
            continue;
        }
        fixture.write(path, "");
        let mut bytes = Vec::new();
        for (at, part) in text.split("@FF@").enumerate() {
            bytes.extend((at > 0).then_some(0xff));
            bytes.extend(part.as_bytes());
        }
        std::fs::write(place, bytes).unwrap();
    }
}

/// The outcome of `row` in one word, for one merge base or two. Every side has the files of `both`.
fn word(name: &str, row: &str, both: Files<'_>, bases: &[Files<'_>], head: Files<'_>) -> String {
    let fixture = Fixture::new(&format!("weighed_{name}"));
    fixture.git_init();
    fixture.commit("chore: start");
    put(&fixture, &[both, bases[0]]);
    let left = fixture.commit("feat: left");
    if let Some(other) = bases.get(1) {
        fixture.git(&["checkout", "-q", "-b", "right", "HEAD^"]);
        put(&fixture, &[both, other]);
        fixture.commit("feat: right");
        fixture.git(&["branch", "-q", "feat"]);
        // Each branch takes in the other one, so both commits are merge bases.
        fixture.git(&["checkout", "-q", "main"]);
        fixture.git(&["merge", "-q", "-s", "ours", "-m", "chore: one", "right"]);
        fixture.git(&["checkout", "-q", "feat"]);
        fixture.git(&["merge", "-q", "-s", "ours", "-m", "chore: two", &left]);
    } else {
        fixture.branch("feat");
    }
    put(&fixture, &[both, head]);
    fixture.commit("feat: change");
    let catalog = Catalog::load().unwrap();
    let due = [catalog.find(row).unwrap()];
    let root = fixture.root().to_path_buf();
    let cell = ReadingCell::new(root, Some("main".into()), FactSet::default(), Vec::new());
    let shared = cell.for_rows(&due).unwrap();
    let found = shared.reading.sources.change.bases.as_ref().unwrap();
    assert_eq!(found.len(), bases.len(), "{name}");
    let input = (shared, cell.project(RunWhen::Ci).unwrap());
    let judged = judge_rows(input, &due, &Limits::gate()).unwrap().pop();
    match judged.unwrap().outcome {
        Outcome::Found { rows, .. } => match rows[0].1 {
            Newness::New => "new".to_owned(),
            Newness::Old => "old".to_owned(),
            Newness::NotKnown(_) => "not known".to_owned(),
            Newness::NotAsked => "not asked".to_owned(),
        },
        Outcome::NoneNew { open, .. } if open.is_empty() => "none new, unnamed".to_owned(),
        Outcome::NoneNew { .. } => "none new".to_owned(),
        Outcome::Clear { .. } => "clear".to_owned(),
        Outcome::Unknown { .. } => "unknown".to_owned(),
        Outcome::Unchanged { .. } => "unchanged".to_owned(),
        Outcome::NotHere => "not here".to_owned(),
    }
}

const MORE: (&str, &str) = ("more.py", "x = 1\n");

/// Nobody can say what the import means, before and now. That is no news and no pass.
#[test]
fn an_old_doubt_is_named_and_never_clear() {
    let of = |name: &str, row: &str, both: Files<'_>| word(name, row, both, &[&[]], &[MORE]);
    let python = ("a.py", "import evilpkg\n");
    let script = ("a.ts", "import 'evilpkg';\n");
    // Without a lock another package may bring it.
    assert_eq!(of("no_lock_py", INVENTED, &[PYPROJECT, python]), "none new");
    assert_eq!(of("no_lock_ts", INVENTED, &[PACKAGE, script]), "none new");
    let own = ("a.py", "import setuptools\n");
    assert_eq!(of("own_name", INVENTED, &[PYPROJECT, UV, own]), "none new");
    let torn = ("part/package.json", "{\"name\": ");
    assert_eq!(of("torn_manifest", UNUSED, &[torn]), "none new");
    let gone = ("b.ts", "import './gone';\n");
    assert_eq!(of("open_import", CYCLE, &[gone]), "none new");
}

/// A doubt is old only when one and the same merge base has it and gave it the same meaning.
#[test]
fn two_merge_bases_are_not_mixed() {
    let of = |name: &str, row: &str, both: Files<'_>, bases: [Files<'_>; 2], head: Files<'_>| {
        let own = format!("bases_{name}");
        let one = word(&format!("{own}_one"), row, both, &bases[..1], head);
        let two = word(&format!("{own}_two"), row, both, &bases[1..], head);
        assert_eq!([&*one, &*two], ["unknown"; 2], "{name}, each alone");
        word(&own, row, both, &bases, head)
    };
    // The left one has the open import, the right one has the import that joins.
    let open = ("b.ts", "import './gone';\n");
    let joins = ("deep/gone.ts", "import '../b';\n");
    let plain = [("b.ts", ""), ("deep/gone.ts", "")];
    let cycle = of(
        "cycle",
        CYCLE,
        &[],
        [&[open, plain[1]], &[plain[0], joins]],
        &[open, joins],
    );
    assert_eq!(cycle, "unknown");
    // The left one has the import, and the right one the lock without the name that is gone.
    let import = ("a.py", "import tools.deep\n");
    let folder = ("sub/tools/other.py", "x = 1\n");
    let more = (
        "uv.lock",
        "version = 1\n[[package]]\nname = 'tools-x'\nversion = '6'\nsource = { registry = 'r' }\n",
    );
    let invented = of(
        "invented",
        INVENTED,
        &[PYPROJECT, folder],
        [&[import, more], &[UV]],
        &[import, UV],
    );
    assert_eq!(invented, "unknown");
    // The left one has the unread test, the right one the helper without a check.
    let torn = ("tests/test_a.py", "x = = is_fine (\n");
    let checks = ("tests/help.py", "def is_fine(value):\n    assert value\n");
    let bare = ("tests/help.py", "def is_fine(value):\n    return value\n");
    let test = of(
        "test",
        OPEN_TEST,
        &[],
        [&[torn, checks], &[bare]],
        &[torn, bare],
    );
    assert_eq!(test, "unknown");
}

/// The circle stood there already, or nobody can say so.
#[test]
fn a_circle_through_a_file_that_was_not_read_before_is_not_called_new() {
    let of = |name: &str, both: Files<'_>, old: (&str, &str), now: (&str, &str)| {
        let name = format!("unread_{name}");
        word(&name, CYCLE, both, &[&[old]], &[now])
    };
    let python = of(
        "py",
        &[("a.py", "import u\n")],
        ("u.py", "import a\n# @FF@\n"),
        ("u.py", "import a\n"),
    );
    assert_eq!(python, "not known");
    let go = of(
        "go",
        &[
            ("go.mod", "module ex.com/m\n"),
            ("f/f.go", "package f\n\nimport _ \"ex.com/m/g\"\n"),
        ],
        (
            "g/g.go",
            "package g\n\nimport _ \"ex.com/m/f\"\n\n// @FF@\n",
        ),
        ("g/g.go", "package g\n\nimport _ \"ex.com/m/f\"\n"),
    );
    assert_eq!(go, "not known");
    let rust = of(
        "rs",
        &[
            ("Cargo.toml", "[package]\nname = \"m\"\n"),
            ("src/lib.rs", "mod a;\nmod u;\n"),
            ("src/a.rs", "use crate::u::U;\npub struct A;\n"),
        ],
        ("src/u.rs", "use crate::a::A;\npub struct U;\n// @FF@\n"),
        ("src/u.rs", "use crate::a::A;\npub struct U;\n"),
    );
    // No circle inside of a crate is a finding, so there is nothing to doubt.
    assert_eq!(rust, "not here");
    let long = "A = 1\n".repeat(20);
    let (old, now) = (
        format!("import a\n{long}# @FF@\n"),
        format!("import a\n{long}"),
    );
    let both = [("a.py", "import v.u\nimport u\n")];
    let moved = word(
        "unread_moved",
        CYCLE,
        &both,
        &[&[("u.py", &old)]],
        &[("v/u.py", &now)],
    );
    assert_eq!(moved, "not known");
}

/// A link that the change made can lead to a text that nobody read.
#[test]
fn a_new_link_is_a_new_doubt() {
    let both = [PYPROJECT, UV, ("a.py", "import b\n"), ("tests/x.py", "")];
    let link = [("b.py", "->/nowhere/b.py")];
    let other = [("b.py", "->/nowhere/c.py")];
    for row in [INVENTED, UNDECLARED, CYCLE, OPEN_TEST] {
        let of = |name: &str, bases: &[Files<'_>], head: Files<'_>| {
            word(&format!("link_{row}_{name}"), row, &both, bases, head)
        };
        assert_eq!(of("new", &[&[]], &link), "unknown", "{row}");
        assert_eq!(of("other", &[&other], &link), "unknown", "{row}");
        // Its target stands in the list itself or outside of the project.
        let same = of("same", &[&link], &[link[0], MORE]);
        assert!(matches!(&*same, "clear" | "not here"), "{row}: {same}");
    }
}

/// The words of the import are the same, and what they mean is not.
#[test]
fn an_old_import_with_another_meaning_is_news() {
    let of = |name: &str, row: &str, both: Files<'_>, base: Files<'_>, head: Files<'_>| {
        word(&format!("meaning_{name}"), row, both, &[base], head)
    };
    let paths = r#"{"compilerOptions": {"paths": {"@x/*": ["./gen/*"]}}}"#;
    let broken = r#"{"extends": "./gone.json"}"#;
    let both = [
        PACKAGE,
        ("a.ts", "import '@x/b';\n"),
        ("deep/b.ts", "import '../a';\n"),
    ];
    let alias = |text: &'static str| [("tsconfig.json", text)];
    let dropped = of("alias", CYCLE, &both, &alias(paths), &alias(broken));
    assert_eq!(dropped, "unknown");
    // The change is in a file with another name.
    let lock = (
        "package-lock.json",
        r#"{"lockfileVersion": 3, "packages": {}}"#,
    );
    let settings = [
        PACKAGE,
        lock,
        ("tsconfig.json", r#"{"extends": "./tsconfig.base.json"}"#),
        ("a.ts", "import '@x/b';\n"),
    ];
    let base = |text: &'static str| [("tsconfig.base.json", text)];
    let extended = of("extends", INVENTED, &settings, &base(paths), &base("{}"));
    assert_eq!(
        extended, "not known",
        "it may have been this package before"
    );
    // A file moved to the name that an open import has.
    let long = "const A = 1;\n".repeat(20);
    let whole = format!("import '../a';\n{long}");
    let open = [
        PACKAGE,
        ("a.ts", "import '@x/b';\n"),
        ("tsconfig.json", broken),
    ];
    let moved = of(
        "moved",
        CYCLE,
        &open,
        &[("lib/x.ts", &whole)],
        &[("lib/b.ts", &whole)],
    );
    assert_eq!(moved, "unknown");
    let far = of(
        "far",
        CYCLE,
        &open,
        &[("lib/x.ts", &whole)],
        &[("lib/y.ts", &whole)],
    );
    assert_eq!(far, "none new");
    // The manifest of a folder says where it starts, and nobody can read it.
    let folder = [
        PACKAGE,
        ("a.ts", "import './lib';\n"),
        ("lib/package.json", "{\"main\": "),
    ];
    let start = |text: &'static str| [("lib/start.ts", text)];
    let entry = of(
        "folder",
        CYCLE,
        &folder,
        &start(""),
        &start("import '../a';\n"),
    );
    assert_eq!(entry, "unknown");
}

/// A test that nobody can read calls `outer`, which calls `inner`, which has the check.
#[test]
fn a_check_can_go_away_behind_two_helpers() {
    let of = |name: &str, both: Files<'_>, base: Files<'_>, head: Files<'_>| {
        word(&format!("chain_{name}"), OPEN_TEST, both, &[base], head)
    };
    let inner = |body: &str| format!("def inner(v):\n    {body} v\n");
    let (checks, bare) = (inner("assert"), inner("return"));
    let outer = ("tests/outer.py", "def outer(v):\n    inner(v)\n");
    let torn = ("tests/test_a.py", "x = = outer (\n");
    let python = of(
        "py",
        &[outer, torn],
        &[("tests/inner.py", &checks)],
        &[("tests/inner.py", &bare)],
    );
    assert_eq!(python, "unknown");
    let gone = of(
        "far",
        &[("tests/test_a.py", "x = = inner (\n")],
        &[("tests/inner.py", &checks)],
        &[("other/tests/inner.py", &checks)],
    );
    assert_eq!(gone, "unknown");
    let typed = |body: &str| format!("export function inner(v) {{ {body}; }}\n");
    let (sure, empty) = (typed("expect(v).toBe(1)"), typed("return v"));
    let script = of(
        "ts",
        &[
            ("tests/outer.ts", "export function outer(v) { inner(v); }\n"),
            ("tests/a.test.ts", "const = = outer(;\n"),
        ],
        &[("tests/inner.ts", &sure)],
        &[("tests/inner.ts", &empty)],
    );
    assert_eq!(script, "unknown");
}

/// Two packages of the project have the name of one from outside, so nobody knows which it is.
#[test]
fn a_name_that_two_packages_have_is_a_doubt() {
    let both = [
        PACKAGE,
        (
            "package-lock.json",
            r#"{"lockfileVersion": 3, "packages": {}}"#,
        ),
        ("t/one/package.json", r#"{"name": "evil"}"#),
        ("t/two/package.json", r#"{"name": "evil"}"#),
    ];
    let head = [("b.ts", "import 'evil';\n")];
    assert_eq!(word("twice", INVENTED, &both, &[&[]], &head), "unknown");
}

#[test]
fn an_image_reference_in_either_merge_base_is_old() {
    let a = [("Dockerfile", "FROM other:1\n")];
    let b = [("Dockerfile", "FROM common:1\n")];
    let head = [("Dockerfile", "# heading\nFROM common:1\n")];
    assert_eq!(
        word("pins", "pinned-actions-images", &[], &[&a, &b], &head),
        "old"
    );
}
