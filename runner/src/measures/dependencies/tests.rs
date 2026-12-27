//! The rows about packages: doubts and damage are never clear, and the numbers of a lock are those
//! of the plain definition.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::LazyLock;

use super::names::{Fit, Names};
use crate::counted::assert_linear;
use crate::engine::Family;
use crate::engine::answer::{Amount, Newness, Outcome};
use crate::fixture::Random;
use crate::measures::{Catalog, UNITS};
use crate::parsers::facts::{Beside, Case};

const PYPROJECT: &str = "[project]\nname = 'demo'\ndependencies = ['PyYAML']\n";
const UV: &str = "version = 1\n[[package]]\nname = 'pyyaml'\nversion = '6'\n\
                  source = { registry = 'r' }\n";
const PACKAGE: &str = r#"{"name": "demo", "dependencies": {"react": "19"}}"#;

type Files<'a> = &'a [(&'a str, &'a str)];

/// The files of `now` on top of `before`.
fn case(before: Files<'_>, now: Files<'_>) -> Case {
    let owned = |files: Files<'_>| -> BTreeMap<String, String> {
        let files = files.iter();
        files
            .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
            .collect()
    };
    let base = owned(before);
    let mut files = base.clone();
    files.extend(owned(now));
    Case {
        files,
        base: Some(base),
        ..Case::default()
    }
}

fn outcome(row: &str, case: &Case) -> Outcome {
    static CATALOG: LazyLock<Catalog> = LazyLock::new(|| Catalog::load().unwrap());
    let row = CATALOG.find(row).unwrap();
    let mut units = UNITS.iter().map(|entry| entry.unit);
    let unit = units.find(|unit| unit.name() == row.unit).unwrap();
    case.judge(row, unit, Beside::NOTHING).unwrap().outcome
}

/// The new findings, or the outcome in one word.
fn words(row: &str, case: &Case) -> Vec<String> {
    match outcome(row, case) {
        Outcome::Found { rows, .. } => {
            let new = rows
                .into_iter()
                .filter(|(_, newness)| *newness == Newness::New);
            new.map(|(finding, _)| finding.text).collect()
        }
        Outcome::Clear { .. } => vec!["clear".to_owned()],
        Outcome::Unknown { .. } => vec!["unknown".to_owned()],
        Outcome::NotHere => vec!["not here".to_owned()],
        Outcome::Unchanged { .. } => vec!["unchanged".to_owned()],
        Outcome::NoneNew { .. } => vec!["none new".to_owned()],
    }
}

const INVENTED: &str = "invented-packages";
const UNDECLARED: &str = "undeclared-dependencies";
const UNUSED: &str = "unused-dependencies";

#[test]
fn a_package_that_nothing_names_is_found_only_where_all_was_read() {
    let python = [("pyproject.toml", PYPROJECT), ("uv.lock", UV), ("a.py", "")];
    let import = ("a.py", "import fastjsonx\n");
    let of = |more: Files<'_>| {
        let now: Vec<_> = more.iter().copied().chain([import]).collect();
        let case = case(&python, &now);
        [words(INVENTED, &case), words(UNDECLARED, &case)].map(|own| own.join("; "))
    };
    let found = "no manifest and no lock file names fastjsonx";
    assert_eq!(of(&[]), [found, "clear"]);
    // The lock ends in the middle: nobody knows what else it holds.
    let declared = "no manifest around this file names fastjsonx";
    assert_eq!(
        of(&[("uv.lock", "version = 1\n[[pack")]),
        ["unknown", declared]
    );
    assert_eq!(of(&[("poetry.lock", "")]), ["unknown", declared]);
    // The manifest is broken, or a second one is code that nobody runs here.
    assert_eq!(
        of(&[("pyproject.toml", "[project\n")]),
        ["unknown", "unknown"]
    );
    let setup = ("setup.py", "from setuptools import setup\nsetup()\n");
    assert_eq!(of(&[setup])[0], "unknown");
    // The names are alike, so the package may bring it.
    let alike = PYPROJECT.replace("PyYAML", "fastjsonx-python");
    assert_eq!(of(&[("pyproject.toml", &alike)]), ["unknown", "unknown"]);
}

#[test]
fn an_old_import_is_not_new_and_each_package_counts_once() {
    let before = [
        ("package.json", PACKAGE),
        (
            "package-lock.json",
            r#"{"lockfileVersion": 3, "packages": {}}"#,
        ),
        ("a.ts", "import \"old-one\";\n"),
    ];
    let now = [
        ("a.ts", "import \"old-one\";\nimport \"new-one/part\";\n"),
        ("b.ts", "import \"old-one\";\nimport \"new-one\";\n"),
    ];
    let expected = ["no manifest and no lock file names new-one"];
    assert_eq!(words(INVENTED, &case(&before, &now)), expected);
}

#[test]
fn a_package_is_unused_only_when_no_text_names_it() {
    let before = [("package.json", PACKAGE), ("a.ts", "import \"react\";\n")];
    let more = "{\"name\": \"demo\", \"dependencies\": {\"react\": \"19\",\n\"left-pad\": \"1\"}}";
    let manifest = ("package.json", more);
    let of = |others: Files<'_>| {
        let now: Vec<_> = others.iter().copied().chain([manifest]).collect();
        words(UNUSED, &case(&before, &now)).join("; ")
    };
    let found = "nothing uses left-pad";
    assert_eq!(of(&[]), found);
    assert_eq!(of(&[("README.md", "It has left-pad.\n")]), found);
    assert_eq!(of(&[("b.yaml", "plugin: left-padding\n")]), found);
    assert_eq!(of(&[("b.yaml", "plugin: left-pad\n")]), "unknown");
    assert_eq!(of(&[("b.ts", "load(\"left-pad\");\n")]), "unknown");
    assert_eq!(of(&[("b.ts", "import \"left-pad/x\";\n")]), "clear");
    // An import of a file that is gone is no use of a package.
    assert_eq!(of(&[("b.ts", "import \"./gone\";\n")]), found);
    // A text that nobody can read names it.
    assert_eq!(of(&[("b.ts", "let a = = left-pad (;\n")]), "unknown");
    // Its last import went away, and the manifest stayed.
    let used = [
        manifest,
        ("a.ts", "import \"react\";\nimport \"left-pad\";\n"),
    ];
    assert_eq!(words(UNUSED, &case(&used, &before[1..])), [found]);
    let peer = more.replace(
        "\n\"left-pad\": \"1\"}",
        "\n\"x\": \"1\"},\n\"peerDependencies\": {\n\"left-pad\": \"1\"}",
    );
    let peer = peer.replace("\"x\": \"1\"", "\"react-dom\": \"1\"");
    let got = words(UNUSED, &case(&before, &[("package.json", &peer)]));
    assert_eq!(got, ["nothing uses react-dom"]);
}

/// The two rows about imports, for `now` on top of a project in Python with a manifest and a lock.
fn imports(now: Files<'_>) -> [String; 2] {
    let base = [("pyproject.toml", PYPROJECT), ("uv.lock", UV), ("b.py", "")];
    let case = case(&base, now);
    [INVENTED, UNDECLARED].map(|row| words(row, &case).join("; "))
}

#[test]
fn imports_that_the_program_can_miss_are_no_finding() {
    let nowhere = "no manifest and no lock file names fastjsonx";
    let clear = ["clear", "clear"];
    let import = "import fastjsonx\n";
    assert_eq!(imports(&[("a.py", import)]), [nowhere, "clear"]);
    // In a function it can be for an extra, and a test replaces what it makes up.
    let late = "def load():\n    import fastjsonx\n";
    assert_eq!(imports(&[("a.py", late)]), clear);
    assert_eq!(imports(&[("tests/test_a.py", import)]), clear);
    let both = [("tests/test_a.py", import), ("z.py", import)];
    assert_eq!(imports(&both), [nowhere, "clear"]);
    // Text that a test reads, and a script that lists its own packages.
    let nothing = ["not here", "not here"];
    assert_eq!(imports(&[("tests/data/a.py", import)]), nothing);
    let script = "# /// script\n# dependencies = ['fastjsonx']\n# ///\nimport fastjsonx\n";
    assert_eq!(imports(&[("a.py", script)]), clear);
}

#[test]
fn what_another_file_could_name_stays_unknown() {
    let late = "def load():\n    import fastjsonx\n";
    let pipfile = ("Pipfile", "[packages]\nfastjsonx = '*'\n");
    for import in ["import fastjsonx\n", late] {
        let got = imports(&[pipfile, ("a.py", import)]);
        assert_eq!(got, ["unknown", "unknown"], "{import}");
    }
    // The lock of another folder says nothing about this file.
    let other = UV.replace("pyyaml", "fastjsonx");
    let apart = [
        ("other/uv.lock", other.as_str()),
        ("a.py", "import fastjsonx\n"),
    ];
    let nowhere = "no manifest and no lock file names fastjsonx";
    assert_eq!(imports(&apart), [nowhere, "clear"]);
    let locked = [("uv.lock", other.as_str()), ("a.py", late)];
    let only = "fastjsonx is only there because another package needs it";
    assert_eq!(imports(&locked), ["clear", only]);
}

/// Each lookup against the plain comparison of all pairs, from both sides.
#[test]
fn a_lookup_finds_what_the_comparison_of_all_pairs_finds() {
    let rank = |fit: Fit| match fit {
        Fit::No => 0,
        Fit::Maybe => 1,
        Fit::Yes => 2,
    };
    for seed in 0..2_000 {
        let mut random = Random::new(seed);
        let mut word = |signs: &[char], length: u32| -> String {
            let count = 1 + random.below(length);
            let mut signs = (0..count).map(|_| signs[random.below(4) as usize]);
            format!("a{}b", signs.by_ref().collect::<String>())
        };
        let modules: Vec<_> = (0..3).map(|_| word(&['a', 'b', '.', '_'], 5)).collect();
        let packages: Vec<_> = (0..3).map(|_| word(&['a', 'B', '-', '_'], 5)).collect();
        let pair = |module: &str, package: &str| {
            let plain = |name: &str| {
                let mut plain = name.to_lowercase().replace(['_', '.'], "-");
                while plain.contains("--") {
                    plain = plain.replace("--", "-");
                }
                plain
            };
            let parts: Vec<_> = module.split('.').collect();
            let starts = (1..=parts.len()).map(|count| plain(&parts[..count].join(".")));
            if starts.into_iter().any(|start| start == plain(package)) {
                return 2;
            }
            let (first, name) = (plain(parts[0]), plain(package));
            let (first, name) = (first.replace('-', ""), name.replace('-', ""));
            let is_long = first.len() > 2 && name.len() > 2;
            u32::from(is_long && (first.contains(&name) || name.contains(&first)))
        };
        let of_packages = Names::of_packages(Family::Python, packages.iter().map(String::as_str));
        for module in &modules {
            let expected = packages.iter().map(|package| pair(module, package)).max();
            let got = rank(of_packages.fit_import(module));
            assert_eq!(Some(got), expected, "{module} in {packages:?}");
        }
        let of_imports = Names::of_imports(Family::Python, modules.iter().map(String::as_str));
        for package in &packages {
            let expected = modules.iter().map(|module| pair(module, package)).max();
            let got = rank(of_imports.fit_package(package));
            assert_eq!(Some(got), expected, "{package} in {modules:?}");
        }
    }
}

/// A lock with up to 8 packages against the longest way without a package twice, when each circle is
/// one step.
#[test]
fn the_numbers_of_a_lock_are_those_of_the_plain_definition() {
    for seed in 0..300 {
        let mut random = Random::new(seed);
        let count = 1 + random.below(8);
        let mut needs: BTreeSet<(u32, u32)> = BTreeSet::new();
        for _ in 0..random.below(count * 2) {
            needs.insert((random.below(count), random.below(count)));
        }
        // Two neighbours can share a name, and then they differ in the version.
        let name = |package: u32| format!("p{}", package / 2);
        let mut lock = "version = 4\n".to_owned();
        for own in 0..count {
            let targets = needs.iter().filter(|(from, _)| *from == own);
            let targets = targets.map(|(_, to)| format!("'{} {to}.0.0'", name(*to)));
            let targets = targets.collect::<Vec<_>>().join(", ");
            write!(
                lock,
                "[[package]]\nname = '{}'\nversion = '{own}.0.0'\nsource = 'registry+x'\n\
                 dependencies = [{targets}]\n",
                name(own)
            )
            .unwrap();
        }
        let case = case(&[("src/lib.rs", "")], &[("Cargo.lock", &lock)]);
        let Outcome::Found { rows, .. } = outcome("dependency-graph-counts", &case) else {
            panic!("seed {seed}: {lock}");
        };
        let got: Vec<u64> = rows
            .iter()
            .map(|(own, _)| match own.sides.head.amount {
                Amount::Count(value) => value,
                other @ (Amount::Share { .. } | Amount::Number(_) | Amount::Yes(_)) => {
                    panic!("{other:?}")
                }
            })
            .collect();
        let expected = [count.into(), (count / 2).into(), longest(count, &needs)];
        assert_eq!(got, expected, "seed {seed}: {lock}");
    }
}

fn longest(count: u32, needs: &BTreeSet<(u32, u32)>) -> u64 {
    let mut ways = needs.clone();
    for middle in 0..count {
        for from in 0..count {
            for to in 0..count {
                if ways.contains(&(from, middle)) && ways.contains(&(middle, to)) {
                    ways.insert((from, to));
                }
            }
        }
    }
    let is_below = |from: u32, to: u32| ways.contains(&(from, to)) && !ways.contains(&(to, from));
    let mut length = vec![1_u64; count as usize];
    for _ in 0..count {
        for from in 0..count {
            let below = (0..count).filter(|&to| is_below(from, to));
            let below = below.map(|to| length[to as usize] + 1).max();
            length[from as usize] = length[from as usize].max(below.unwrap_or(1));
        }
    }
    length.into_iter().max().unwrap_or(0)
}

const NOWHERE: &str = "no manifest and no lock file names";

/// The package has another name than its module, and no list has all such pairs.
#[test]
fn a_package_that_no_import_fits_may_bring_an_unknown_module() {
    for (package, module) in [
        ("google-api-python-client", "googleapiclient.discovery"),
        ("peewee", "playhouse.shortcuts"),
        ("toolz", "tlz"),
    ] {
        let manifest = PYPROJECT.replace("PyYAML", package);
        let import = format!("import {module}\n");
        let got = imports(&[("pyproject.toml", &manifest), ("a.py", &import)]);
        assert_eq!(got, ["clear", "clear"], "{package}");
    }
    let manifest = PYPROJECT.replace("['PyYAML']", "[\n'PyYAML',\n'odd-name']");
    let files = [
        ("pyproject.toml", manifest.as_str()),
        ("b.py", "import yaml\n"),
        ("a.py", "import other\n"),
    ];
    assert_eq!(imports(&files), ["unknown", "unknown"]);
    let before = [("pyproject.toml", PYPROJECT), ("b.py", "import yaml\n")];
    assert_eq!(words(UNUSED, &case(&before, &files)), ["unknown"]);
    let of = words(UNUSED, &case(&before, &files[..2]));
    assert_eq!(of, ["nothing uses odd-name"]);
}

#[test]
fn an_import_that_the_program_decides_about_is_no_finding() {
    for text in [
        "try:\n    from typing import X\nexcept ImportError:\n    from fastjsonx import X\n",
        "import sys\nif sys.version_info[0] < 3:\n    import fastjsonx\n",
        "try:\n    import json\nexcept ImportError:\n    pass\nelse:\n    import fastjsonx\n",
    ] {
        assert_eq!(imports(&[("a.py", text)]), ["clear", "clear"], "{text}");
    }
    let found = [format!("{NOWHERE} fastjsonx"), "clear".to_owned()];
    for text in [
        "try:\n    import fastjsonx\nfinally:\n    pass\n",
        "if True:\n    pass\nimport fastjsonx\n",
        "try:\n    import json\nexcept ImportError:\n    pass\nimport fastjsonx\n",
    ] {
        assert_eq!(imports(&[("a.py", text)]), found, "{text}");
    }
}

const LOCK: &str = r#"{"lockfileVersion": 3, "packages": {"node_modules/lodash": {"version": "1.0.0", "resolved": "x"}}}"#;

#[test]
fn a_name_that_only_a_tool_knows_is_unknown() {
    let before = [("package.json", PACKAGE), ("package-lock.json", LOCK)];
    let of = |import: &str| {
        let text = format!("import \"{import}\";\n");
        words(INVENTED, &case(&before, &[("a.ts", &text)])).join("; ")
    };
    for import in ["@theme/Layout", "@site/src/a", "vscode", "server-only"] {
        assert_eq!(of(import), "unknown", "{import}");
    }
    assert_eq!(of("@acme/part"), format!("{NOWHERE} @acme/part"));
    let script = "if (process.env.A) { require(\"nix\"); }\nrequire(\"react\");\n";
    assert_eq!(
        words(INVENTED, &case(&before, &[("a.js", script)])),
        ["clear"]
    );
    let plain = "if (process.env.A) { f(); }\nrequire(\"nix\");\n";
    let found = [format!("{NOWHERE} nix")];
    assert_eq!(words(INVENTED, &case(&before, &[("a.js", plain)])), found);
    for name in ["setuptools", "pip", "pkg_resources"] {
        let got = imports(&[("a.py", &format!("import {name}\n"))]);
        assert_eq!(got, ["unknown", "unknown"], "{name}");
    }
}

/// A folder that moved and a lock that came bring nothing new.
#[test]
fn what_was_there_under_another_path_or_without_a_lock_is_old() {
    let manifest = "{\"dependencies\": {\"react\": \"19\",\n\"left-pad\": \"1\"}}";
    let code = "import \"lodash\";\nimport \"nix\";\nimport \"react\";\n";
    let before = [
        ("p/package.json", manifest),
        ("p/package-lock.json", LOCK),
        ("p/a.ts", code),
    ];
    let mut moved = case(&before, &[]);
    let files = std::mem::take(&mut moved.files).into_iter();
    moved.files = files
        .map(|(path, text)| (path.replace("p/", "q/"), text))
        .collect();
    for row in [INVENTED, UNDECLARED] {
        assert_eq!(words(row, &moved), Vec::<String>::new(), "{row}");
    }
    assert_eq!(words(UNUSED, &moved), ["clear"]);
    let locked = case(&[before[0], before[2]], &[before[1]]);
    for row in [INVENTED, UNDECLARED] {
        assert_eq!(words(row, &locked), Vec::<String>::new(), "{row}");
    }
    // Only a test had it before.
    let test = [("p/a_test.ts", "import \"nix\";\n"), before[0], before[1]];
    let now = case(&test, &[("p/a.ts", "import \"nix\";\n")]);
    assert_eq!(words(INVENTED, &now), [format!("{NOWHERE} nix")]);
}

/// The answer for a file does not depend on which file came first.
#[test]
fn an_unread_list_counts_for_its_own_folder_and_side() {
    let pipfile = ("z/Pipfile", "[packages]\nfastjsonx = '*'\n");
    let (above, below) = (
        ("a.py", "import fastjsonx\n"),
        ("z/a.py", "import fastjsonx\n"),
    );
    let base = [("pyproject.toml", PYPROJECT), ("uv.lock", UV)];
    let of = |now: Files<'_>| outcome(INVENTED, &case(&base, now));
    let Outcome::Found { rows, open, .. } = of(&[pipfile, above, below]) else {
        panic!("the import above is in no manifest");
    };
    assert_eq!((rows.len(), open.len()), (1, 1));
    // The list is gone at the head.
    let mut gone = case(&[base[0], base[1], ("Pipfile", "")], &[above]);
    gone.files.remove("Pipfile");
    assert!(matches!(outcome(INVENTED, &gone), Outcome::Found { .. }));
}

#[test]
fn a_package_is_used_under_each_of_its_names() {
    let unused = |before: Files<'_>, now: Files<'_>| words(UNUSED, &case(before, now)).join("; ");
    let cargo = "[package]\nname = 'demo'\n[dependencies]\n";
    let more = format!("{cargo}foo = {{ package = 'bar-baz', version = '1' }}\n");
    let rust = [("Cargo.toml", cargo), ("src/lib.rs", "")];
    let used = [
        ("Cargo.toml", more.as_str()),
        ("src/lib.rs", "use foo::X;\n"),
    ];
    assert_eq!(unused(&rust, &used), "clear");
    assert_eq!(unused(&rust, &used[..1]), "nothing uses bar-baz");
    let script = [("package.json", PACKAGE), ("a.ts", "import \"react\";\n")];
    let alias = "{\"dependencies\": {\"react\": \"19\",\n\"foo\": \"npm:bar@1\"}}";
    let renamed = [("package.json", alias), ("b.ts", "import \"foo\";\n")];
    assert_eq!(unused(&script, &renamed), "clear");
    // All on one line: the name stands there a second time.
    let line = r#"{"scripts": {"x": "pad run"}, "dependencies": {"react": "19", "pad": "1"}}"#;
    assert_eq!(unused(&script, &[("package.json", line)]), "unknown");
    let peer = r#"{"dependencies": {"react": "19"}, "peerDependencies": {"vue": "1"}}"#;
    assert_eq!(unused(&script, &[("package.json", peer)]), "clear");
    let python = [("pyproject.toml", PYPROJECT), ("a.py", "import yaml\n")];
    for (package, file, text) in [
        ("Flask-Cors", "app.ini", "plugin = flask_cors\n"),
        ("Celery", "Procfile", "worker: celery -A app\n"),
        (
            "psycopg2-binary",
            "app.ini",
            "url = postgresql+psycopg2://x\n",
        ),
    ] {
        let manifest = PYPROJECT.replace("['PyYAML']", &format!("[\n'PyYAML',\n'{package}']"));
        let now = [("pyproject.toml", manifest.as_str()), (file, text)];
        assert_eq!(unused(&python, &now), "unknown", "{package}");
        assert_eq!(
            unused(&python, &now[..1]),
            format!("nothing uses {package}")
        );
    }
}

/// A search for each part of a name takes the square of its length.
#[test]
fn a_name_that_is_too_long_for_a_package_is_a_doubt() {
    let import = format!("import {}\n", "ab".repeat(100_000));
    assert_eq!(imports(&[("a.py", &import)]), ["unknown", "unknown"]);
}

/// Go takes only the nearest `go.mod`.
#[test]
fn a_module_of_go_inside_another_one_names_its_own_packages() {
    let before = [
        ("go.mod", "module a.b/c\n\nrequire d.e/f v1.0.0\n"),
        ("part/go.mod", "module a.b/c/part\n"),
    ];
    let import = "package part\n\nimport _ \"d.e/f\"\n";
    let of = |path: &str| words(INVENTED, &case(&before, &[(path, import)])).join("; ");
    assert_eq!(
        of("part/a.go"),
        "the go.mod around this file does not name d.e/f"
    );
    assert_eq!(of("a.go"), "clear");
}

/// A module that a folder of the project and a package could both mean.
const UNCLEAR: (&str, &str) = ("old.py", "import tools.deep\n");

fn with_unclear(more: Files<'_>) -> Vec<(&str, &str)> {
    let own = [
        ("pyproject.toml", PYPROJECT),
        ("uv.lock", UV),
        ("sub/tools/other.py", "x = 1\n"),
        ("a.py", "import yaml\n"),
        UNCLEAR,
    ];
    own.into_iter().chain(more.iter().copied()).collect()
}

#[test]
fn an_import_that_was_unclear_before_too_is_no_news() {
    let before = with_unclear(&[]);
    let of = |now: Files<'_>| {
        [INVENTED, UNDECLARED].map(|row| words(row, &case(&before, now)).join("; "))
    };
    assert_eq!(of(&[("a.py", "import yaml\nx = 1\n")]), ["none new"; 2]);
    // The same words at another line of the file.
    assert_eq!(
        of(&[("old.py", "x = 1\nimport tools.deep\n")]),
        ["none new"; 2]
    );
    // One more of them.
    assert_eq!(of(&[("b.py", "import tools.deep\n")]), ["unknown"; 2]);
    // The lock lost a name, and that may have been the package.
    let less = UV.replace("pyyaml", "other");
    assert_eq!(of(&[("uv.lock", &less)]), ["unknown"; 2]);
    let invented = "no manifest and no lock file names fastjsonx";
    let import = ("a.py", "import yaml\nimport fastjsonx\n");
    assert_eq!(of(&[import]), [invented, "none new"]);
}

#[test]
fn an_unclear_import_of_the_same_name_can_be_the_old_one() {
    let before = with_unclear(&[]);
    // `tools` was perhaps a package already, and now the folder of the project is gone.
    let mut now = case(&before, &[("b.py", "import tools.deep\n")]);
    now.files.remove("sub/tools/other.py");
    let Outcome::Found { rows, .. } = outcome(INVENTED, &now) else {
        panic!("not found");
    };
    assert!(matches!(rows[0].1, Newness::NotKnown(_)), "{rows:?}");
}

#[test]
fn a_part_that_nobody_read_counts_only_for_the_names_in_it() {
    let damaged = ("old.py", "import yaml\nx = = hidden_one (\n");
    let before = [
        ("pyproject.toml", PYPROJECT),
        ("uv.lock", UV),
        ("a.py", ""),
        damaged,
    ];
    let of = |now: Files<'_>| match outcome(INVENTED, &case(&before, now)) {
        Outcome::Found { rows, open, .. } => {
            assert!(!open.is_empty(), "the gap stands beside the finding");
            format!("{:?}", rows[0].1).chars().take(8).collect()
        }
        Outcome::NoneNew { .. } => "none new".to_owned(),
        Outcome::Unknown { .. } => "Unknown".to_owned(),
        Outcome::Clear { .. } | Outcome::Unchanged { .. } | Outcome::NotHere => "else".to_owned(),
    };
    assert_eq!(of(&[("a.py", "import new_one\n")]), "New");
    assert_eq!(of(&[("a.py", "import hidden_one\n")]), "NotKnown");
    assert_eq!(of(&[("a.py", "x = 1\n")]), "none new");
    assert_eq!(of(&[("old.py", "import yaml\nx = = other (\n")]), "Unknown");
}

#[test]
fn a_file_in_another_language_is_no_doubt() {
    let broken = ("src/a.rs", "fn a( {\n");
    let before = [("pyproject.toml", PYPROJECT), ("uv.lock", UV), broken];
    let case = case(&before, &[("a.py", "import yaml\n")]);
    assert_eq!(words(INVENTED, &case), ["clear"]);
}

#[test]
fn a_package_is_unused_beside_an_import_of_something_unclear() {
    let more = PYPROJECT.replace("'PyYAML'", "'PyYAML', 'requests'");
    let before = with_unclear(&[]);
    let of = |now: Files<'_>| words(UNUSED, &case(&before, now)).join("; ");
    assert_eq!(of(&[("pyproject.toml", &more)]), "nothing uses requests");
    // A text that nobody can read as code still names it.
    let broken = ("b.py", "x = = requests (\n");
    assert_eq!(of(&[("pyproject.toml", &more), broken]), "unknown");
    assert_eq!(of(&[("b.py", "x = 1\n")]), "none new");
}

#[test]
fn a_manifest_that_nobody_read_counts_only_when_a_use_can_be_gone() {
    let open = "[project]\nname = 'open'\ndynamic = ['dependencies']\n";
    let before = [
        ("pyproject.toml", PYPROJECT),
        ("uv.lock", UV),
        ("part/pyproject.toml", open),
        ("part/a.py", "import yaml\nimport hidden_one\n"),
        ("part/b.py", "import yaml\n"),
    ];
    let of = |now: Files<'_>| words(UNUSED, &case(&before, now)).join("; ");
    assert_eq!(of(&[("part/b.py", "x = 1\n")]), "none new");
    assert_eq!(of(&[("part/a.py", "import yaml\n")]), "unknown");
    let more = format!("{open}version = '1'\n");
    assert_eq!(of(&[("part/pyproject.toml", &more)]), "unknown");
    // A use can go away in a text that nobody read.
    let torn = [
        ("pyproject.toml", PYPROJECT),
        ("part/pyproject.toml", open),
        ("part/a.py", "x = = hidden_one (\n"),
    ];
    let case = case(&torn, &[("part/a.py", "x = 1\n")]);
    assert_eq!(words(UNUSED, &case), ["unknown"]);
}

/// Each unclear import of one package is compared with those of the base at once.
#[test]
fn many_unclear_imports_take_linear_work() {
    assert_linear(1_000, |count| {
        let mut text = String::new();
        for at in 0..count {
            writeln!(text, "import tools.deep{at}").unwrap();
        }
        let many = [("many.py", text.as_str())];
        let before = with_unclear(&many);
        let case = case(&before, &[("a.py", "import yaml\nx = 1\n")]);
        assert_eq!(words(INVENTED, &case), ["none new"]);
    });
}

/// The old text that nobody read is asked for each package at once.
#[test]
fn many_packages_beside_a_long_unread_text_take_linear_work() {
    assert_linear(500, |count| {
        let torn = format!("x = = ( {}\n", "word another ".repeat(count * 50));
        let before = [
            ("pyproject.toml", PYPROJECT),
            ("uv.lock", UV),
            ("t.py", &torn),
        ];
        let mut text = String::new();
        for at in 0..count {
            writeln!(text, "import new_one{at}").unwrap();
        }
        let now = format!("{torn}# x\n");
        let case = case(&before, &[("a.py", &text), ("t.py", &now)]);
        assert_eq!(words(INVENTED, &case).len(), count);
    });
}

/// Every package could have been used in an old text that nobody has, so none is searched for.
#[test]
fn an_old_text_that_nobody_has_is_one_doubt_for_all_packages() {
    let more = PYPROJECT.replace("'PyYAML'", "'PyYAML', 'requests', 'click'");
    let before = [("pyproject.toml", &*more), ("uv.lock", UV), ("a.py", "\0")];
    let Outcome::Unknown { open, .. } = outcome(UNUSED, &case(&before, &[("a.py", "")])) else {
        panic!("nobody knows whether they are unused since this change");
    };
    let paths: Vec<_> = open.iter().map(|gap| gap.path.to_str().unwrap()).collect();
    assert_eq!(paths, ["a.py"]);
    // One that is new in the manifest has no old use.
    let newest = more.replace("'click'", "'click', 'flask'");
    let now = case(&before, &[("a.py", ""), ("pyproject.toml", &newest)]);
    assert_eq!(words(UNUSED, &now), ["nothing uses flask"]);
}

/// The three rows about a change of `now` beside a list that an unread manifest points to.
fn behind(before: Files<'_>, now: Files<'_>) -> [String; 3] {
    let code = [
        ("a.py", "import requests\n"),
        ("b.py", "x = 1\n"),
        ("uv.lock", UV),
    ];
    let before: Vec<_> = code.iter().chain(before).copied().collect();
    let case = case(&before, now);
    [INVENTED, UNDECLARED, UNUSED].map(|row| words(row, &case).join("; "))
}

const NONE_NEW: [&str; 3] = ["none new"; 3];
const UNKNOWN: [&str; 3] = ["unknown"; 3];

/// Each way to keep the packages in another file: the manifest, that file, and its text.
const POINTERS: [(&str, &str, &str); 6] = [
    ("requirements.txt", "-r base.txt\n", "base.txt"),
    (
        "requirements.txt",
        "--requirement=deps/prod.txt\n",
        "deps/prod.txt",
    ),
    (
        "pyproject.toml",
        "[project]\nname = 'demo'\ndynamic = ['dependencies']\n\
         [tool.setuptools.dynamic]\ndependencies = { file = ['deps.txt'] }\n",
        "deps.txt",
    ),
    (
        "setup.cfg",
        "[metadata]\nname = demo\n[options]\ninstall_requires = file: deps.txt\n",
        "deps.txt",
    ),
    (
        "setup.py",
        "from setuptools import setup\nsetup(install_requires=open('deps.txt').readlines())\n",
        "deps.txt",
    ),
    (
        "environment.yml",
        "dependencies:\n  - pip\n  - pip:\n    - -r deps.txt\n",
        "deps.txt",
    ),
];

#[test]
fn a_list_behind_an_unread_manifest_is_a_new_doubt_when_it_names_something_else() {
    for (manifest, text, list) in POINTERS {
        let before = [(manifest, text), (list, "requests==2.1\n")];
        let of = |now: &str| behind(&before, &[(list, now)]);
        assert_eq!(of("flask\n"), UNKNOWN, "{manifest}");
        // The package of an import is still named, and nobody knows whether the new one is used.
        let [invented, undeclared, unused] = of("requests==2.1\nflask\n");
        assert_eq!([&*invented, &*undeclared], ["none new"; 2], "{manifest}");
        assert_eq!(unused, "unknown", "{manifest}");
        // Another version of the same package is no news, and neither is a change elsewhere.
        assert_eq!(of("requests==2.2  # flask\n"), NONE_NEW, "{manifest}");
        let elsewhere = behind(&before, &[("b.py", "x = 2\n")]);
        assert_eq!(elsewhere, NONE_NEW, "{manifest}");
        let mut gone = case(&before, &[]);
        gone.files.remove(list);
        assert_eq!(words(UNUSED, &gone), ["unknown"], "{manifest}");
    }
}

#[test]
fn a_list_behind_another_list_counts_too() {
    let before = [
        ("requirements.txt", "-r deps/one.txt\n"),
        ("deps/one.txt", "-c two.txt\n"),
        ("deps/two.txt", "requests\n"),
    ];
    assert_eq!(behind(&before, &[("deps/two.txt", "flask\n")]), UNKNOWN);
    // A file with the name of a list in another folder is another file.
    let other = [("docs/two.txt", "flask\n")];
    assert_eq!(behind(&before, &other), NONE_NEW);
}

#[test]
fn what_a_setup_program_reads_or_imports_is_behind_it() {
    let imports = "from setuptools import setup\nfrom deps import NEEDS\n\
                   setup(install_requires=NEEDS)\n";
    let deps = ("deps.py", "NEEDS = ['requests']\n");
    let before = [("setup.py", imports), deps];
    let of = |now: &str| behind(&before, &[("deps.py", now)]);
    assert_eq!(of("NEEDS = ['flask']\n"), UNKNOWN);
    assert_eq!(of("NEEDS = ['requests']  # as before\n"), NONE_NEW);
    // The same names say something else in another order.
    let both = |needs, old| format!("NEEDS = ['{needs}']\nOLD = ['{old}']\n");
    let (first, turned) = (both("requests", "flask"), both("flask", "requests"));
    let start = [("setup.py", imports), ("deps.py", first.as_str())];
    assert_eq!(behind(&start, &[("deps.py", &turned)]), UNKNOWN);
    // The path is put together while it runs.
    let built = "import os\nfrom setuptools import setup\nneeds = open(os.path.join('reqs', KIND))\n\
                 setup(install_requires=needs.readlines(), long_description=open('README.txt'))\n";
    let program = [
        ("setup.py", built),
        ("reqs/prod.txt", "requests\n"),
        ("README.txt", "Hello.\n"),
        ("pkg/core.py", "x = 1\n"),
    ];
    let below = |path, text| behind(&program, &[(path, text)]);
    assert_eq!(below("reqs/prod.txt", "flask\n"), UNKNOWN);
    assert_eq!(below("README.txt", "Hello, flask.\n"), NONE_NEW);
    assert_eq!(below("pkg/core.py", "y = 2\n"), NONE_NEW);
}

/// Each form of an import leads to the file that it names.
#[test]
fn each_form_of_an_import_in_a_setup_program_is_followed() {
    let deps = ("deps.py", "NEEDS = ['requests']\n");
    let asks = |import: &str| {
        let program =
            format!("from setuptools import setup\n{import}\nsetup(install_requires=N)\n");
        behind(
            &[("setup.py", &program), deps],
            &[("deps.py", "NEEDS = ['flask']\n")],
        )
    };
    for import in [
        "from deps import (VERSION,\n    NEEDS)",
        "from deps import (\n    VERSION,  # its own\n    NEEDS,\n)",
        "from deps import VERSION, \\\n    NEEDS",
        "from deps \\\n    import NEEDS",
        "import os; from deps import NEEDS",
        "try: from deps import NEEDS\nexcept ImportError: pass",
        "from deps import(NEEDS)",
        "from  deps\timport  NEEDS",
        "from . import deps",
        "from .deps import NEEDS",
        "import os, \\\n    deps",
        "from importlib import import_module\nN = import_module('deps').NEEDS",
        "import importlib\nN = importlib.import_module( \"deps\" ).NEEDS",
        "N = __import__('deps').NEEDS",
        // The name only has the letters of `version` in it.
        "from deps import conversions",
        "import deps\nN = deps.conversions",
    ] {
        assert_eq!(asks(import), UNKNOWN, "{import}");
    }
    for import in [
        "from deps import (VERSION,\n    get_version)",
        "from deps import __version__",
        "import deps\nV = deps.version",
        "fromdeps = 1\nimporter = 2",
    ] {
        assert_eq!(asks(import), NONE_NEW, "{import}");
    }
}

/// A name can start with a digit, as a version does.
#[test]
fn a_package_whose_name_starts_with_a_digit_is_a_name() {
    let of = |old: &str, now: &str| {
        let before = [("requirements.txt", "-r base.txt\n"), ("base.txt", old)];
        behind(&before, &[("base.txt", now)])
    };
    for name in ["2captcha-python", "3to2", "4suite-xml", "7zip"] {
        assert_eq!(of("requests\n", &format!("{name}\n")), UNKNOWN, "{name}");
    }
    for version in [
        "2.1",
        "2.0rc1",
        "2.0.0-beta.1",
        "1.0.post1.dev3",
        "3.x",
        "2024.1",
    ] {
        let now = format!("requests=={version}\n");
        assert_eq!(of("requests==1.0\n", &now), NONE_NEW, "{version}");
    }
}

/// `go.sum` has a line for each version that somebody once asked for.
#[test]
fn the_hashes_of_go_are_not_counted_as_packages() {
    let line = |version| format!("example.com/a v{version} h1:AAAA=\n");
    let (old, now) = (line("1.0.0"), line("1.0.0") + &line("1.1.0"));
    let case = case(&[("go.sum", &old)], &[("go.sum", &now)]);
    assert_eq!(words("dependency-graph-counts", &case), ["not here"]);
}

/// Each text is read once, and each changed list is looked at once for a program.
#[test]
fn many_files_behind_a_setup_program_take_linear_work() {
    crate::counted::assert_linear(200, |count| {
        let lists: Vec<_> = (0..count).map(|at| format!("reqs/{at}.txt")).collect();
        let mut program =
            String::from("from setuptools import setup\nsetup(install_requires=NEEDS)\n");
        for (at, path) in lists.iter().enumerate() {
            writeln!(program, "import m{at}\nopen('{path}')").unwrap();
        }
        let mut before = vec![("setup.py", program.as_str())];
        before.extend(lists.iter().map(|path| (path.as_str(), "requests\n")));
        let now: Vec<_> = lists
            .iter()
            .map(|path| (path.as_str(), "flask\n"))
            .collect();
        assert_eq!(behind(&before, &now), UNKNOWN);
    });
}

/// "Nothing new beside what was unclear before" names what was unclear.
#[test]
fn an_import_that_stays_inside_the_project_leaves_no_doubt_about_packages() {
    let before = [
        ("pyproject.toml", PYPROJECT),
        ("uv.lock", UV),
        ("pkg/__init__.py", ""),
        ("pkg/a.py", "import yaml\n"),
    ];
    let inside = ("pkg/a.py", "import yaml\nfrom ._version import v\n");
    for row in [INVENTED, UNDECLARED, UNUSED] {
        assert_eq!(words(row, &case(&before, &[inside])), ["clear"], "{row}");
        let unclear = with_unclear(&[]);
        let now = case(&unclear, &[("b.py", "x = 1\n")]);
        let Outcome::NoneNew { open, .. } = outcome(row, &now) else {
            panic!("{row}: the import of `tools.deep` was unclear before too");
        };
        let paths: Vec<_> = open.iter().map(|gap| gap.path.to_str().unwrap()).collect();
        assert_eq!(paths, ["old.py"], "{row}");
    }
}
