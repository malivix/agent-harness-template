//! Evidence for a missing setting consists of names and locations only.
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::shape::tests::judged;

const ROW: &str = "undeclared-config-keys";
type File<'a> = (&'a str, &'a str);
const READ: File<'static> = ("app.py", "import os\nsize = os.environ['PAGE_SIZE']");
fn run(files: &[File<'_>]) -> Outcome {
    judged(ROW, files, Some(&[])).outcome
}
fn missing(out: Outcome, path: &str, line: u32, required: u64) {
    let Outcome::Found { rows, open, .. } = out else {
        panic!("{out:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let [(hit, Newness::New)] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(hit.place.path.as_deref(), Some(std::path::Path::new(path)));
    assert_eq!(hit.place.lines.unwrap().first, line);
    assert!(hit.text.contains("PAGE_SIZE"), "{hit:?}");
    assert!(!hit.text.contains("example-value"), "{hit:?}");
    assert_eq!(hit.text.contains("has a default"), required == 0, "{hit:?}");
    assert_eq!(
        hit.sides.head.amount,
        crate::engine::answer::Amount::Count(required)
    );
}
fn clear(out: &Outcome) {
    assert!(matches!(out, Outcome::Clear { .. }), "{out:?}");
}
#[test]
fn first_unexplained_use() {
    missing(run(&[READ]), "app.py", 2, 1);
}
#[test]
fn default_lowers_the_count_of_required_reads() {
    for file in [
        (
            "app.py",
            "import os\nsize = os.getenv('PAGE_SIZE', 'example-value')",
        ),
        (
            "src/lib.rs",
            "pub fn read(){\ndrop(std::env::var(\"PAGE_SIZE\").unwrap_or_default());}",
        ),
        (
            "api.ts",
            "export function read(){\nreturn process.env.PAGE_SIZE ?? 'example-value';}",
        ),
    ] {
        missing(run(&[file]), file.0, 2, 0);
    }
}
#[test]
fn deferred_read_keeps_its_default() {
    missing(
        run(&[(
            "api.ts",
            "export const x = () => process.env.PAGE_SIZE || 'example-value'",
        )]),
        "api.ts",
        1,
        0,
    );
}
#[test]
fn a_default_at_one_site_cannot_cover_another() {
    missing(
        run(&[(
            "app.py",
            "import os\nsize = os.getenv('PAGE_SIZE', 'example-value')\nother = os.environ['PAGE_SIZE']\nlast = os.environ['PAGE_SIZE']",
        )]),
        "app.py",
        2,
        2,
    );
}
#[test]
fn records_a_go_lookup() {
    missing(
        run(&[(
            "config.go",
            "package app\nimport \"os\"\nfunc size(){_,_=os.LookupEnv(\"PAGE_SIZE\")} ",
        )]),
        "config.go",
        3,
        1,
    );
}
#[test]
fn system_and_test_keys_do_not_count() {
    let answer = run(&[
        (
            "app.py",
            "import os\nprint(os.getenv('PATH'),os.getenv('CI'),os.environ['HOME'])",
        ),
        ("test_app.py", "import os\nprint(os.environ['PAGE_SIZE'])"),
    ]);
    assert!(
        matches!(answer, Outcome::NotHere | Outcome::Clear { .. }),
        "{answer:?}"
    );
}
#[test]
fn example_keys_are_declarations() {
    for file in [
        (".env.example", "PAGE_SIZE=1"),
        ("config/.env.template", "export PAGE_SIZE=2"),
        ("options.sample.json", r#"{"PAGE_SIZE":1}"#),
        ("app.example.toml", "PAGE_SIZE = 3"),
    ] {
        clear(&run(&[READ, file]));
    }
}
#[test]
fn nested_config_paths_must_match() {
    clear(&run(&[
        ("app.py", "size = config.get('app.page.size')"),
        ("settings.example.json", r#"{"app":{"page":{"size":1}}}"#),
    ]));
}
#[test]
fn mention_in_current_documentation() {
    clear(&run(&[
        READ,
        ("docs/options.md", "Set PAGE_SIZE. Defaults to ten."),
    ]));
}
#[test]
fn deployment_examples_and_manifests() {
    for file in [
        (
            ".github/workflows/test.yml",
            "jobs:\n  check:\n    env:\n      PAGE_SIZE: '1'",
        ),
        (
            "deploy.yaml",
            "spec:\n  containers:\n    - env:\n        - name: PAGE_SIZE\n          value: '1'",
        ),
        (
            "compose.yml",
            "services:\n  app:\n    environment:\n      - PAGE_SIZE=2",
        ),
        ("Dockerfile", "FROM scratch\nENV PAGE_SIZE=10"),
        (
            "package.json",
            r#"{"scripts":{"test":"PAGE_SIZE=10 node test.js"}}"#,
        ),
    ] {
        clear(&run(&[READ, file]));
    }
}
#[test]
fn a_similar_name_a_value_or_a_comment_does_not_count() {
    for other in [
        ("README.md", "MAX_PAGE_SIZE and PAGE_SIZE_2."),
        (".env.sample", "# PAGE_SIZE=3\nOTHER=PAGE_SIZE"),
        ("app.example.json", r#"{"OTHER":"PAGE_SIZE"}"#),
        (
            "compose.yaml",
            "environment:\n  OTHER: PAGE_SIZE # PAGE_SIZE: 2",
        ),
        ("Dockerfile", "# ENV PAGE_SIZE=12"),
    ] {
        missing(run(&[READ, other]), "app.py", 2, 1);
    }
}
#[test]
fn removing_the_last_declaration_is_new() {
    missing(
        judged(ROW, &[READ], Some(&[READ, (".env.sample", "PAGE_SIZE=1")])).outcome,
        "app.py",
        2,
        1,
    );
}
#[test]
fn an_old_missing_key_is_not_new() {
    let out = judged(ROW, &[READ], Some(&[READ])).outcome;
    assert!(
        matches!(&out, Outcome::Clear { .. })
            || matches!(&out,Outcome::Found{rows,..} if matches!(rows.as_slice(),[(_,Newness::Old)])),
        "{out:?}"
    );
}
#[test]
fn no_base_leaves_a_gap() {
    let out = judged(ROW, &[READ], None).outcome;
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::NoMergeBase)),
        "{out:?}"
    );
}
#[test]
fn a_computed_key_is_unknown() {
    let out = run(&[("app.py", "import os\ndef read(key):return os.getenv(key)")]);
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::UnknownForm)),
        "{out:?}"
    );
}

#[test]
fn a_sample_folder_does_not_make_environment_files_examples() {
    for name in [
        "examples/.env",
        "examples/.env.local",
        "samples/example/prod.env",
    ] {
        missing(run(&[READ, (name, "PAGE_SIZE=1")]), "app.py", 2, 1);
    }
}
#[test]
fn a_change_log_is_historical() {
    missing(
        run(&[READ, ("CHANGELOG.md", "Removed PAGE_SIZE")]),
        "app.py",
        2,
        1,
    );
}
#[test]
fn workflow_supplies_a_key_from_its_environment() {
    clear(&run(&[
        READ,
        (
            ".github/workflows/test.yml",
            "steps:\n  - run: echo \"${PAGE_SIZE}\"",
        ),
    ]));
}
#[test]
fn yaml_example_uses_a_full_config_path() {
    clear(&run(&[
        ("app.py", "size=config.get('app.page.size')"),
        ("config.example.yml", "app:\n  page:\n    size: 2"),
    ]));
    missing(
        run(&[READ, ("config.example.yml", "other:\n  PAGE_SIZE: 2")]),
        "app.py",
        2,
        1,
    );
}

#[test]
fn a_system_read_alone_is_checked() {
    clear(&run(&[("read.py", "import os\nprint(os.environ['HOME'])")]));
}
#[test]
fn an_environment_key_can_be_listed_in_a_named_section() {
    let example = ("app.example.toml", "[layout]\nPAGE_SIZE = 2");
    clear(&run(&[READ, example]));
    missing(
        judged(ROW, &[READ], Some(&[READ, example])).outcome,
        "app.py",
        2,
        1,
    );
}
#[test]
fn a_group_is_part_of_a_config_path() {
    missing(
        run(&[
            ("app.py", "size=config.get('PAGE_SIZE')"),
            ("app.example.toml", "[layout]\nPAGE_SIZE = 2"),
        ]),
        "app.py",
        1,
        1,
    );
}
#[test]
fn a_literal_dot_in_a_field_name_is_not_a_section() {
    missing(
        run(&[READ, ("settings.example.toml", "'other.PAGE_SIZE' = 1")]),
        "app.py",
        2,
        1,
    );
}

#[test]
fn an_assignment_in_a_multiline_value_does_not_declare_a_key() {
    missing(
        run(&[
            READ,
            (
                "settings.example.toml",
                "[layout]\nmessage = '''\nPAGE_SIZE=1\n'''\n",
            ),
        ]),
        "app.py",
        2,
        1,
    );
}
