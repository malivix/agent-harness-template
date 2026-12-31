//! Only temporary flags still controlling product behavior need removal.
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::shape::tests::judged;
const ROW: &str = "stale-flags";
const FILE: &str = "harness/declared.toml";
const BRANCH: (&str, &str) = (
    "app.py",
    "def route():\n    if flags.enabled('wide_page'):\n        return 2\n    return 1",
);
const EXPIRED: &str = "owner='test-owner'\nuntil='2000-01-02'";
fn declared(fields: &str) -> String {
    format!("[[option]]\nname='wide_page'\nvalues=['on','off']\n{fields}\n")
}
fn run(branch: (&str, &str), fields: &str) -> Outcome {
    judged(ROW, &[branch, (FILE, &declared(fields))], Some(&[])).outcome
}
fn quiet(out: &Outcome) {
    assert!(matches!(out, Outcome::Clear { .. }), "{out:?}");
}
fn problem(out: Outcome, file: &str, line: u32, what: &str, count: u64) {
    let Outcome::Found { open, rows, .. } = out else {
        panic!("{out:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let [(hit, Newness::New)] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(hit.place.path.as_deref(), Some(std::path::Path::new(file)));
    assert_eq!(hit.place.lines.unwrap().first, line);
    assert_eq!(
        hit.sides.head.amount,
        crate::engine::answer::Amount::Count(count)
    );
    assert!(
        hit.text.contains("wide_page") && hit.text.contains(what),
        "{hit:?}"
    );
    assert!(!hit.text.contains("test-owner"), "{hit:?}");
    assert!(hit.text.contains("age unknown"), "{hit:?}");
}
#[test]
fn an_expired_option_in_a_live_branch() {
    problem(run(BRANCH, EXPIRED), "app.py", 2, "2000-01-02", 1);
}
#[test]
fn rust_counts_both_uses_once_each() {
    let body = "fn read()->u8{\n if flags.enabled(\"wide_page\"){return 2;}\n if !flags.enabled(\"wide_page\"){return 1;}\n 0\n}";
    problem(run(("lib.rs", body), EXPIRED), "lib.rs", 2, "2000-01-02", 2);
}
#[test]
fn go_flag_missing_its_owner() {
    let body = "package service\nfunc page() int {\n if flags.Enabled(\"wide_page\") {return 2}\n return 1\n}";
    problem(
        run(("page.go", body), "owner='  '\nuntil='2099-01-01'"),
        "page.go",
        3,
        "owner",
        1,
    );
}
#[test]
fn typescript_flag_missing_its_end() {
    let body = "export function width(){\n return flags.wide_page ? 2 : 1;\n}";
    problem(
        run(("page.ts", body), "owner='test-owner'"),
        "page.ts",
        2,
        "date",
        1,
    );
}
#[test]
fn named_switch_in_python() {
    problem(
        run(
            (
                "app.py",
                "def read():\n    if flags.wide_page: return 2\n    return 1",
            ),
            EXPIRED,
        ),
        "app.py",
        2,
        "2000-01-02",
        1,
    );
}
#[test]
fn permanent_switches_are_exempt() {
    quiet(&run(BRANCH, "permanent=true"));
}
#[test]
fn not_due_yet() {
    quiet(&run(BRANCH, "owner='test-owner'\nuntil='2099-01-01'"));
}
#[test]
fn a_string_or_comment_is_not_a_branch() {
    quiet(&run(
        (
            "app.py",
            "def read():\n    # if flags.enabled('wide_page'):\n    if name == 'wide_page': return 2\n    return 1",
        ),
        EXPIRED,
    ));
}
#[test]
fn ignore_test_code() {
    quiet(&run(("test_app.py", BRANCH.1), EXPIRED));
}
#[test]
fn the_branch_is_gone() {
    let d = declared(EXPIRED);
    let out = judged(
        ROW,
        &[("app.py", "def route():return 2"), (FILE, &d)],
        Some(&[BRANCH, (FILE, &d)]),
    )
    .outcome;
    quiet(&out);
}
#[test]
fn a_new_use_keeps_the_base_expiry_even_if_the_declaration_changes() {
    let old = declared(EXPIRED);
    let permanent = declared("permanent=true");
    let base = [(FILE, old.as_str())];
    for files in [&[BRANCH, (FILE, permanent.as_str())][..], &[BRANCH]] {
        let out = judged(ROW, files, Some(&base)).outcome;
        problem(out, "app.py", 2, "2000-01-02", 1);
    }
}
#[test]
fn already_expired_at_base() {
    let d = declared(EXPIRED);
    let files = [BRANCH, (FILE, &d)];
    let out = judged(ROW, &files, Some(&files)).outcome;
    assert!(
        matches!(&out,Outcome::Found{rows,..} if matches!(rows.as_slice(),[(_,Newness::Old)])),
        "{out:?}"
    );
}
#[test]
fn no_declarations() {
    let out = judged(ROW, &[BRANCH, (FILE, "")], Some(&[])).outcome;
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::NothingDeclared)),
        "{out:?}"
    );
}
#[test]
fn built_flag_name_cannot_be_checked() {
    let out = run(
        (
            "app.py",
            "def read(key):\n    if flags.enabled(key):return 2\n    return 1",
        ),
        EXPIRED,
    );
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::UnknownForm)),
        "{out:?}"
    );
}
#[test]
fn the_last_day_is_inclusive() {
    let d: crate::config::declared::Declared = toml::from_str(&declared(EXPIRED)).unwrap();
    let flag = &d.options[0];
    assert!(super::stale::problem(flag, "2000-01-02").is_none());
    assert!(super::stale::problem(flag, "2000-01-03").is_some());
}
#[test]
fn only_an_unambiguous_line_has_an_age() {
    let mut line = super::stale::Added::default();
    assert_eq!(line.age(172_801), None);
    line.add(1);
    assert_eq!(line.age(172_801), Some(2));
    line.add(2);
    assert_eq!(line.age(172_801), None);
}

#[test]
fn the_age_requires_this_files_branch_line() {
    use crate::measures::Catalog;
    use crate::parsers::facts::{Beside, Case};
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(ROW).unwrap();
    let text = BRANCH.1.lines().nth(1).unwrap();
    for (path, added, unknown) in [
        ("app.py", text, false),
        ("elsewhere.py", text, true),
        ("app.py", "    return 2", true),
    ] {
        let mut case: Case = toml::from_str("past=[{title='first'}]\n[base]").unwrap();
        case.files.insert(BRANCH.0.into(), BRANCH.1.into());
        case.files.insert(FILE.into(), declared(EXPIRED));
        case.patches = vec![vec![(path.into(), String::new(), added.into())]];
        let answer = case
            .judge(row, &super::UNIT, Beside::NOTHING)
            .unwrap()
            .outcome;
        let Outcome::Found { rows, .. } = answer else {
            panic!("{answer:?}")
        };
        assert_eq!(rows[0].0.text.contains("age unknown"), unknown);
    }
}

#[test]
fn a_named_boolean_can_be_the_switch() {
    for (file, line, src) in [
        (
            "lib.rs",
            2,
            "pub fn read(wide_page: bool)->i32{\n if !wide_page {return 1;} 2}",
        ),
        (
            "app.py",
            2,
            "def size(wide_page: bool):\n    if wide_page and ready: return 2\n    return 1",
        ),
        (
            "page.go",
            2,
            "package app\nfunc size(wide_page bool) int {if wide_page {return 2};return 1}",
        ),
        (
            "app.ts",
            1,
            "export function size(wide_page: boolean){return wide_page ? 2 : 1;}",
        ),
    ] {
        problem(run((file, src), EXPIRED), file, line, "2000-01-02", 1);
    }
}
#[test]
fn a_name_used_as_an_argument_or_field_is_not_a_flag() {
    for body in [
        "lookup(wide_page)",
        "job.wide_page",
        "wide_page > 0",
        "queue.enabled('wide_page')",
    ] {
        let src = format!("def size():\n    if {body}: return 2\n    return 1");
        quiet(&run(("app.py", &src), EXPIRED));
    }
}
#[test]
fn an_option_with_scalar_values_is_not_a_named_switch() {
    let options = "[[option]]\nname='width'\nvalues=['large','small']";
    quiet(
        &judged(
            ROW,
            &[
                (
                    "app.py",
                    "def row(width):\n    if width:return 2\n    return 1",
                ),
                (FILE, options),
            ],
            Some(&[]),
        )
        .outcome,
    );
}
#[test]
fn a_flag_can_ask_for_its_year_of_history_alone() {
    assert!(crate::measures::history::OF_YEAR.contains(&ROW));
}
