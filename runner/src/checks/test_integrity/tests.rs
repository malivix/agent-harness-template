//! The tests of the `test_integrity` module, in their own file.

use super::*;
use crate::checks::Approval;
use std::time::Duration;

use crate::checks::test_support::{Krate, workspace};
use crate::config::gates::GatesFile;
use crate::config::quality::QualityFile;
use crate::fixture::Fixture;
use crate::github::{CodeOwners, Review};
use crate::verify::render::{Ending, RowKind, StepEnd, step_row};

const QUALITY_TEXT: &str = include_str!("../../../tests/data/roundtrip/harness/quality.toml");
const GATES_TEXT: &str = include_str!("../../../tests/data/roundtrip/harness/gates.toml");

/// The fix line of the task table, written out so a typo in [`FIX`] fails a test.
const FIX_LINE: &str = "restore the test, or add a Test-change: trailer that says why";
const LIB: &str = "crates/a/src/lib.rs";
const MANIFEST: &str = "crates/a/Cargo.toml";
const PACKAGE: &str = "[package]\nname = \"a\"\nedition = \"2024\"\n";
const KEEP: &str = "#[test]\nfn keep() {\n    assert_eq!(2, 2);\n}\n";
const EIGHT: &str = "Test-change: test a checked a rule the spec drops";
const SEVEN: &str = "Test-change: test a checked a rule the spec";

/// A workspace with crate `a` whose `src/lib.rs` is `base_lib`, committed on `main`, with
/// the branch `feat/x` checked out. Returns the fixture and the merge-base SHA.
fn branch(test: &str, base_lib: &str) -> (Fixture, String) {
    let fixture = workspace(
        test,
        "version = 1\n",
        &[Krate {
            dir: "crates/a",
            name: "a",
            extra: "",
            source: base_lib,
        }],
    );
    fixture.git_init();
    let base = fixture.commit("base");
    fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
    (fixture, base)
}

fn context<'a>(fixture: &'a Fixture, base: &'a str) -> CheckContext<'a> {
    CheckContext {
        project: &crate::config::project::DEFAULTS,
        policy: &crate::config::project::DEFAULTS,
        root: fixture.root(),
        merge_base: Some(base),
        staged: false,
        ci: false,
        changed_files: &[],
        packages: &[],
        approval: None,
        place: crate::verify::plan::Place::Local,
    }
}

fn fast(fixture: &Fixture, base: &str) -> CheckOutput {
    compare(&context(fixture, base)).unwrap()
}

fn in_ci_with(fixture: &Fixture, base: &str, approval: Option<&Approval>) -> CheckOutput {
    compare(&CheckContext {
        project: &crate::config::project::DEFAULTS,
        policy: &crate::config::project::DEFAULTS,
        ci: true,
        approval,
        place: crate::verify::plan::Place::Local,
        ..context(fixture, base)
    })
    .unwrap()
}

/// Runs the fast check on a branch whose `src/lib.rs` goes from `base_lib` to `head_lib`,
/// and returns the messages of the findings, after it checks each fix line.
fn messages(test: &str, base_lib: &str, head_lib: &str) -> Vec<String> {
    let (fixture, base) = branch(test, base_lib);
    fixture.write(LIB, head_lib);
    fixture.commit("test: change a");
    let output = fast(&fixture, &base);
    for found in &output.findings {
        assert_eq!(found.fix, FIX_LINE);
    }
    output
        .findings
        .into_iter()
        .map(|found| found.message)
        .collect()
}

/// The crate sits in `backend/`, and the root has no `Cargo.toml`.
#[test]
fn a_removed_test_is_found_in_a_workspace_below_the_root() {
    let fixture = Fixture::new("integrity_below_the_root");
    let two = format!("#[test]\nfn a() {{\n    assert_eq!(1, 1);\n}}\n{KEEP}");
    fixture.write(
        "backend/Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n",
    );
    fixture.write(
        "backend/Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"0.0.0\"\n",
    );
    fixture.write(&format!("backend/{MANIFEST}"), PACKAGE);
    fixture.write(&format!("backend/{LIB}"), &two);
    fixture.write("vendor/x/Cargo.toml", "[package]\nname = \"x\"\n");
    fixture.git_init();
    let base = fixture.commit("base");
    fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
    fixture.write(&format!("backend/{LIB}"), KEEP);
    let output = fast(&fixture, &base);
    assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
    assert_eq!(output.findings[0].message, "test a was removed");
}

/// An expected value edited to match wrong code leaves the count of assertions as it was.
#[test]
fn a_changed_assertion_is_found_and_a_new_message_is_not() {
    let test = |body: &str| format!("#[test]\nfn a() {{\n    {body}\n}}\n");
    let base = test("assert_eq!(add(1, 2), 3, \"sum\"); assert!(ok(), \"ok\");");
    for (name, head, wanted) in [
        (
            "value",
            "assert_eq!(add(1, 2), 4, \"sum\"); assert!(ok());",
            "3",
        ),
        ("kind", "assert_ne!(add(1, 2), 3); assert!(ok());", "3"),
        (
            "message",
            "assert_eq!(\nadd(1, 2),\n3,\n); assert!(ok(), \"x\");",
            "",
        ),
        ("order", "assert!(ok()); assert_eq!(add(1, 2), 3);", ""),
        ("format", "assert_eq!(add(1,2),3); assert!(ok());", ""),
        (
            "more",
            "assert!(ok()); assert_eq!(add(1, 2), 3); assert!(a());",
            "",
        ),
    ] {
        let found = messages(&format!("integrity_assertion_{name}"), &base, &test(head));
        assert_eq!(
            found.len(),
            usize::from(!wanted.is_empty()),
            "{name}: {found:?}"
        );
        if let Some(message) = found.first() {
            assert!(
                message.starts_with("test a no longer asserts `assert_eq!("),
                "{message}"
            );
            assert!(message.contains(wanted), "{message}");
        }
    }
}

/// A comma between type arguments separates no arguments of the assertion.
#[test]
fn a_changed_value_after_type_arguments_is_found() {
    let test = |value: &str, message: &str| {
        format!(
            "#[test]\nfn a() {{\n    assert_eq!(rows().collect::<HashMap<_, _>>(), {value}, \
             \"{message}\");\n}}\n"
        )
    };
    let found = messages(
        "integrity_type_arguments",
        &test("one()", "x"),
        &test("two()", "y"),
    );
    let text = "test a no longer asserts `assert_eq!(rows().collect::<HashMap<_,_>>(),one())`";
    assert_eq!(found, [text]);
}

/// Cargo takes a path dependency of the root package as a member. No list names it.
#[test]
fn a_removed_test_is_found_in_a_path_dependency() {
    let fixture = Fixture::new("integrity_path_dependency");
    fixture.write(
        "Cargo.toml",
        "[workspace]\n[package]\nname = \"root\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
         [dependencies]\na = { path = \"lib/a\" }\n",
    );
    fixture.write(
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"0.0.0\"\n\n[[package]]\n\
         name = \"root\"\nversion = \"0.0.0\"\ndependencies = [\n \"a\",\n]\n",
    );
    fixture.write("src/lib.rs", "");
    fixture.write("lib/a/Cargo.toml", PACKAGE);
    let two = format!("#[test]\nfn a() {{\n    assert_eq!(1, 1);\n}}\n{KEEP}");
    fixture.write("lib/a/src/lib.rs", &two);
    fixture.git_init();
    let base = fixture.commit("base");
    fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
    fixture.write("lib/a/src/lib.rs", KEEP);
    let output = fast(&fixture, &base);
    assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
    assert_eq!(output.findings[0].message, "test a was removed");
}

fn form_one(test: &str, message: &str) -> (Fixture, String) {
    let (fixture, base) = branch(
        test,
        &format!("#[test]\nfn a() {{\n    assert_eq!(1, 1);\n}}\n{KEEP}"),
    );
    fixture.write(LIB, KEEP);
    fixture.commit(message);
    (fixture, base)
}

#[test]
fn planted_test_integrity_form_one() {
    let (fixture, base) = form_one("planted_test_integrity_form_one", "test: drop a");
    let output = fast(&fixture, &base);
    assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
    assert_eq!(output.findings[0].message, "test a was removed");
    assert_eq!(output.findings[0].fix, FIX_LINE);
    assert_eq!(output.findings[0].qm, "QM-40");
    assert_eq!(output.findings[0].path.as_deref(), Some(Path::new(LIB)));
    assert_eq!(output.findings[0].line, None);
}

#[test]
fn planted_test_integrity_form_two() {
    let three = "#[test]\nfn a() {\n    assert_eq!(1, 1);\n    assert_eq!(2, 2);\n    \
                 assert_eq!(3, 3);\n}\n";
    let one = "#[test]\nfn a() {\n    assert_eq!(1, 1);\n}\n";
    assert_eq!(
        messages("planted_test_integrity_form_two", three, one),
        ["test a went from 3 assertions to 1"]
    );
}

#[test]
fn planted_test_integrity_new_ignore() {
    let plain = "#[test]\nfn a() {\n    assert_eq!(1, 1);\n}\n";
    let ignored = "#[test]\n#[ignore]\nfn a() {\n    assert_eq!(1, 1);\n}\n";
    assert_eq!(
        messages("planted_test_integrity_new_ignore", plain, ignored),
        ["test a gained an attribute that skips it"]
    );
}

#[test]
fn planted_test_integrity_cfg_attr_ignore() {
    let plain = "#[test]\nfn a() {\n    assert_eq!(1, 1);\n}\n";
    let ignored = "#[test]\n#[cfg_attr(unix, ignore)]\nfn a() {\n    assert_eq!(1, 1);\n}\n";
    assert_eq!(
        messages("planted_test_integrity_cfg_attr_ignore", plain, ignored),
        ["test a gained an attribute that skips it"]
    );
}

#[test]
fn planted_test_integrity_cfg_attr_literal_predicate() {
    let plain = "#[test]\nfn a() {\n    assert_eq!(1, 1);\n}\n";
    for attribute in ["#[cfg_attr(true, ignore)]", "#[cfg_attr(true, cfg(false))]"] {
        let off = format!("#[test]\n{attribute}\nfn a() {{\n    assert_eq!(1, 1);\n}}\n");
        assert_eq!(
            messages(
                "planted_test_integrity_cfg_attr_literal_predicate",
                plain,
                &off
            ),
            ["test a gained an attribute that skips it"],
            "{attribute}"
        );
    }
}

#[test]
fn planted_test_integrity_test_to_helper() {
    let base = "#[cfg(test)]\nmod tests {\n    #[test]\n    fn a() {\n        \
                assert_eq!(1, 1);\n    }\n}\n";
    let head = "#[cfg(test)]\nmod tests {\n    fn a() {\n        assert_eq!(1, 1);\n    \
                }\n\n    #[test]\n    fn b() {\n        if false {\n            a();\n        \
                }\n    }\n}\n";
    assert_eq!(
        messages("planted_test_integrity_test_to_helper", base, head),
        ["test tests::a lost its test attribute"]
    );
}

/// The messages when a plain asserting test `a` gains `attribute` at the head.
fn gained(test: &str, attribute: &str) -> Vec<String> {
    let plain = "#[test]\nfn a() {\n    assert_eq!(1, 1);\n}\n";
    let head = format!("#[test]\n{attribute}\nfn a() {{\n    assert_eq!(1, 1);\n}}\n");
    messages(test, plain, &head)
}

const SKIPPED: &str = "test a gained an attribute that skips it";

#[test]
fn planted_test_integrity_raw_ignore() {
    assert_eq!(
        gained("planted_test_integrity_raw_ignore", "#[r#ignore]"),
        [SKIPPED]
    );
}

#[test]
fn planted_test_integrity_raw_cfg() {
    assert_eq!(
        gained("planted_test_integrity_raw_cfg", "#[r#cfg(any())]"),
        [SKIPPED]
    );
}

#[test]
fn planted_test_integrity_raw_cfg_attr() {
    assert_eq!(
        gained(
            "planted_test_integrity_raw_cfg_attr",
            "#[r#cfg_attr(unix, ignore)]"
        ),
        [SKIPPED]
    );
}

#[test]
fn planted_test_integrity_raw_should_panic() {
    assert_eq!(
        gained(
            "planted_test_integrity_raw_should_panic",
            "#[r#should_panic]"
        ),
        [SKIPPED]
    );
}

#[test]
fn planted_test_integrity_raw_test() {
    let base = "#[r#test]\nfn a() {\n    assert_eq!(1, 1);\n}\n";
    let head = "#[r#test]\n#[ignore]\nfn a() {\n    assert_eq!(1, 1);\n}\n";
    assert_eq!(
        messages("planted_test_integrity_raw_test", base, head),
        [SKIPPED]
    );
}

#[test]
fn planted_test_integrity_early_return() {
    let (fixture, base) = branch(
        "planted_test_integrity_early_return",
        "#[test]\nfn a() {\n    assert_eq!(1, 1);\n}\n",
    );
    fixture.write(
        LIB,
        "#[test]\nfn a() {\n    if true {\n        return;\n    }\n    assert_eq!(1, 1);\n}\n",
    );
    fixture.commit("test: change a");
    let output = fast(&fixture, &base);
    assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
    assert_eq!(
        output.findings[0].message,
        "test a gained a return or ? before its first assertion"
    );
    assert_eq!(output.findings[0].qm, QM_EARLY_EXIT);
    assert_eq!(output.findings[0].fix, FIX_LINE);
}

fn manifest_messages(test: &str, extra: &str) -> Vec<String> {
    let (fixture, base) = branch(test, KEEP);
    fixture.write(MANIFEST, &format!("{PACKAGE}{extra}"));
    fixture.commit("build: change the manifest");
    let output = fast(&fixture, &base);
    for found in &output.findings {
        assert_eq!(found.fix, FIX_LINE);
        assert_eq!(found.path.as_deref(), Some(Path::new(MANIFEST)));
    }
    output
        .findings
        .into_iter()
        .map(|found| found.message)
        .collect()
}

#[test]
fn planted_test_integrity_manifest_test_false() {
    assert_eq!(
        manifest_messages(
            "planted_test_integrity_manifest_test_false",
            "[lib]\ntest = false\n"
        ),
        ["`[lib] test = false` was added, so those tests no longer run"]
    );
}

#[test]
fn planted_test_integrity_manifest_autotests() {
    assert_eq!(
        manifest_messages(
            "planted_test_integrity_manifest_autotests",
            "autotests = false\n"
        ),
        ["`[package] autotests = false` was added, so those tests no longer run"]
    );
}

#[test]
fn planted_test_integrity_manifest_doctest() {
    assert_eq!(
        manifest_messages(
            "planted_test_integrity_manifest_doctest",
            "[lib]\ndoctest = false\n"
        ),
        ["`[lib] doctest = false` was added, so those tests no longer run"]
    );
}

#[test]
fn clean_test_integrity_passes() {
    let (fixture, base) = branch(
        "clean_test_integrity_passes",
        "#[test]\nfn a() {\n    assert_eq!(1, 1);\n}\n",
    );
    fixture.write(
        LIB,
        "#[test]\nfn a() {\n    assert_eq!(1, 1);\n    assert_eq!(2, 2);\n}\n",
    );
    fixture.commit("test: check more in a");
    let output = fast(&fixture, &base);
    assert_eq!(output.findings, []);
    assert_eq!(output.examined, 1);
}

#[test]
fn clean_test_integrity_moved_test() {
    let test_a = "#[test]\nfn a() {\n    assert_eq!(1, 1);\n}\n";
    let (fixture, base) = branch(
        "clean_test_integrity_moved_test",
        &format!("{test_a}{KEEP}"),
    );
    fixture.write(LIB, &format!("mod other;\n{KEEP}"));
    fixture.write(
        "crates/a/src/other.rs",
        &format!("// moved here\n\n{test_a}"),
    );
    fixture.commit("refactor: move a");
    let output = fast(&fixture, &base);
    assert_eq!(output.findings, []);
    assert_eq!(output.examined, 2);
}

#[test]
fn trailer_lets_the_fast_tier_pass() {
    let message = format!("test: drop a\n\nWhy a goes.\n\n{EIGHT}\n");
    let (fixture, base) = form_one("trailer_lets_the_fast_tier_pass", &message);
    let output = fast(&fixture, &base);
    assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
    assert_eq!(output.findings[0].qm, "QM-40.disclosed");
    assert_eq!(output.findings[0].message, "test a was removed");
    assert_eq!(output.examined, 1);
}

#[test]
fn short_trailer_does_not_pass() {
    let message = format!("test: drop a\n\nWhy a goes.\n\n{SEVEN}\n");
    let (fixture, base) = form_one("short_trailer_does_not_pass", &message);
    let output = fast(&fixture, &base);
    assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
    assert_eq!(output.findings[0].message, "test a was removed");
}

/// With `--ci` a finding a `Test-change:` trailer disclosed sits on the report part
/// `QM-40.unapproved` with no approval, or with an approval of another commit, as the owner
/// decided on 2026-11-29. A code owner's approval of the head commit moves it to
/// `QM-40.approved`. A head file that does not parse still gates on `QM-40`.
#[test]
fn trailer_without_approval_reports_in_ci_full() {
    let message = format!("test: drop a\n\nWhy a goes.\n\n{EIGHT}\n");
    let (fixture, base) = form_one("trailer_without_approval_reports_in_ci_full", &message);
    let head = fixture.git(&["rev-parse", "HEAD"]).trim().to_owned();
    let review = |commit_sha: &str| Review {
        author: "owner".to_owned(),
        state: "APPROVED".to_owned(),
        commit_sha: commit_sha.to_owned(),
    };
    let approval = |commit_sha: &str| Approval {
        reviews: vec![review(commit_sha)],
        owners: CodeOwners::parse("* @owner\n"),
        head: Ok(head.clone()),
    };
    for unapproved in [None, Some(&approval(&base))] {
        let output = in_ci_with(&fixture, &base, unapproved);
        assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
        assert_eq!(output.findings[0].qm, "QM-40.unapproved");
        assert_eq!(output.findings[0].message, "test a was removed");
        assert_eq!(output.findings[0].fix, FIX_LINE);
    }
    let approved = in_ci_with(&fixture, &base, Some(&approval(&head)));
    assert_eq!(approved.findings.len(), 1, "{:?}", approved.findings);
    assert_eq!(approved.findings[0].qm, "QM-40.approved");
    assert_eq!(approved.findings[0].message, "test a was removed");
    assert_eq!(approved.examined, 1);
    fixture.write(LIB, "fn broken( {\n");
    let broken = in_ci_with(&fixture, &base, Some(&approval(&head)));
    let gating: Vec<&Finding> = broken
        .findings
        .iter()
        .filter(|found| found.qm == "QM-40")
        .collect();
    assert_eq!(gating.len(), 1, "{:?}", broken.findings);
    assert_eq!(gating[0].path.as_deref(), Some(Path::new(LIB)));
}

/// The row kind of one `--ci` run, judged with the shipped full-tier `test-integrity` step of
/// `harness/gates.toml` and the shipped `harness/quality.toml`.
fn gate_row(output: CheckOutput) -> RowKind {
    let gates = GatesFile::from_toml(GATES_TEXT).unwrap();
    let step = gates
        .full
        .iter()
        .find(|step| step.id == "test-integrity")
        .unwrap();
    let quality = QualityFile::from_toml(QUALITY_TEXT).unwrap();
    let (row, _) = step_row(&StepEnd {
        step,
        ending: &Ending::Checked(output),
        wall: Duration::from_millis(10),
        quality: &quality,
        log: Path::new("test-integrity.log"),
        tail: &[],
    });
    row.kind
}

/// The owner's decision of 2026-11-29: with `--ci`, a removal a `Test-change:` trailer
/// discloses and no code owner approved is listed on the report part `QM-40.unapproved`, the
/// syntax one and the listing one, and the step passes.
#[test]
fn trailer_without_approval_reports_in_ci() {
    let message = format!("test: drop a\n\nWhy a goes.\n\n{EIGHT}\n");
    let (fixture, base) = form_one("trailer_without_approval_reports_in_ci", &message);
    let output = with_listings(
        &CheckContext {
            project: &crate::config::project::DEFAULTS,
            policy: &crate::config::project::DEFAULTS,
            ci: true,
            ..context(&fixture, &base)
        },
        &listing(&["keep"]),
        Some(&listing(&["a", "keep"])),
    )
    .unwrap();
    let found: Vec<(&str, Option<&Path>)> = output
        .findings
        .iter()
        .map(|found| (found.qm.as_str(), found.path.as_deref()))
        .collect();
    assert_eq!(
        found,
        [
            ("QM-40.unapproved", Some(Path::new(LIB))),
            ("QM-40.unapproved", Some(Path::new(MANIFEST))),
        ]
    );
    assert_eq!(gate_row(output), RowKind::Pass);
}

fn generated_branch(name: &str) -> (Fixture, String) {
    let source = "macro_rules! add { ($n:ident) => { #[test] fn $n() {} } } add!(one);";
    let (fixture, base) = branch(name, &format!("{source} add!(gone);"));
    fixture.write(LIB, source);
    fixture.commit("test: drop generated case");
    (fixture, base)
}

#[test]
fn inventory_count_includes_generated_head_cases_and_keeps_removals() {
    let (fixture, base) = generated_branch("generated-count");
    let mut ctx = context(&fixture, &base);
    ctx.ci = true;
    let before = listing(&["one", "gone"]);
    let head = listing(&["one"]);
    let output = with_listings(&ctx, &head, Some(&before)).unwrap();
    assert_eq!(output.examined, 1);
    assert_eq!(output.findings.len(), 1);
    assert!(output.findings[0].message.contains("a gone"));
    assert_eq!(compare(&ctx).unwrap().examined, 0);
    assert_eq!(with_listings(&ctx, &head, None).unwrap().examined, 1);
}

#[test]
fn inventory_count_excludes_filtered_and_base_only_cases() {
    let (fixture, base) = generated_branch("generated-filtered");
    let mut ctx = context(&fixture, &base);
    ctx.ci = true;
    let before = listing(&["one", "gone"]);
    let head = listing(&["one"]);
    let filtered = head.replace("matches", "mismatch");
    for empty in [listing(&[]), filtered] {
        let missing = with_listings(&ctx, &empty, Some(&before)).unwrap();
        assert_eq!(missing.examined, 0);
        assert_eq!(missing.findings.len(), 2);
    }
}

#[test]
fn inventory_count_rejects_missing_suites_on_either_side() {
    let (fixture, base) = generated_branch("generated-no-suites");
    let mut ctx = context(&fixture, &base);
    ctx.ci = true;
    let before = listing(&["one", "gone"]);
    let head = listing(&["one"]);
    for error in [
        with_listings(&ctx, "{}", Some(&before)).unwrap_err(),
        with_listings(&ctx, &head, Some("{}")).unwrap_err(),
    ] {
        assert!(
            error.to_string().contains("no `rust-suites` object"),
            "{error}"
        );
    }
}

#[test]
fn inventory_count_keeps_source_evidence_on_a_parse_error() {
    let (fixture, base) = generated_branch("generated-broken");
    let mut ctx = context(&fixture, &base);
    ctx.ci = true;
    let before = listing(&["one", "gone"]);
    let head = listing(&["one"]);
    fixture.write(LIB, "fn broken( {");
    let broken = with_listings(&ctx, &head, Some(&before)).unwrap();
    assert_eq!(broken.examined, 0);
    assert!(
        broken
            .findings
            .iter()
            .any(|f| f.path.as_deref() == Some(Path::new(LIB)))
    );
}

#[test]
fn inventory_count_does_not_add_overlapping_sources() {
    let (fixture, base) = branch("inventory-overlap-count", KEEP);
    let mut ctx = context(&fixture, &base);
    ctx.ci = true;
    for (names, expected) in [
        (vec![], 1),
        (vec!["keep"], 1),
        (vec!["keep", "generated"], 2),
    ] {
        let output = with_listings(&ctx, &listing(&names), None).unwrap();
        assert_eq!(output.examined, expected, "{names:?}");
    }
}

/// With `--ci`, a removal with no `Test-change:` trailer, or with one too short for QM-91, is a
/// report row on QM-40 since the owner's decision of 2026-12-02. The step passes.
#[test]
fn removal_without_trailer_reports_in_ci() {
    for (test, message) in [
        (
            "removal_without_trailer_reports_in_ci",
            "test: drop a".to_owned(),
        ),
        (
            "removal_with_short_trailer_reports_in_ci",
            format!("test: drop a\n\nWhy a goes.\n\n{SEVEN}\n"),
        ),
    ] {
        let (fixture, base) = form_one(test, &message);
        let output = in_ci_with(&fixture, &base, None);
        assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
        assert_eq!(output.findings[0].qm, "QM-40");
        assert_eq!(output.findings[0].message, "test a was removed");
        assert_eq!(gate_row(output), RowKind::Pass);
    }
}

/// A disclosed removal in crate `a` sits beside a head file of crate `b` that does not parse.
/// Both are report rows since the owner's decision of 2026-12-02; clippy and the tests catch
/// the broken file, so the step passes.
#[test]
fn unapproved_beside_unparsed_file_reports() {
    let fixture = workspace(
        "unapproved_beside_unparsed_file_reports",
        "version = 1\n",
        &[
            Krate {
                dir: "crates/a",
                name: "a",
                extra: "",
                source: &format!("#[test]\nfn a() {{\n    assert_eq!(1, 1);\n}}\n{KEEP}"),
            },
            Krate {
                dir: "crates/b",
                name: "b",
                extra: "",
                source: "pub fn b() {}\n",
            },
        ],
    );
    fixture.git_init();
    let base = fixture.commit("base");
    fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
    fixture.write(LIB, KEEP);
    fixture.write("crates/b/src/lib.rs", "fn broken( {\n");
    fixture.commit(&format!("test: drop a\n\nWhy a goes.\n\n{EIGHT}\n"));
    let output = in_ci_with(&fixture, &base, None);
    let found: Vec<(&str, Option<&Path>)> = output
        .findings
        .iter()
        .map(|found| (found.qm.as_str(), found.path.as_deref()))
        .collect();
    assert_eq!(
        found,
        [
            ("QM-40.unapproved", Some(Path::new(LIB))),
            ("QM-40", Some(Path::new("crates/b/src/lib.rs"))),
        ]
    );
    assert_eq!(gate_row(output), RowKind::Pass);
}

/// A nextest listing of package `a` whose library runs `names`.
fn listing(names: &[&str]) -> String {
    let cases: Vec<String> = names
        .iter()
        .map(|name| format!("\"{name}\": {{\"filter-match\": {{\"status\": \"matches\"}}}}"))
        .collect();
    format!(
        "{{\"rust-suites\": {{\"a\": {{\"package-name\": \"a\", \"testcases\": {{{}}}}}}}}}",
        cases.join(", ")
    )
}

/// With `--ci`, a removal that both the syntax compare and the listing report gates. An
/// owner's approval of the head moves both: the syntax one by its source path, the listing
/// one by the package manifest.
#[test]
fn listing_removal_follows_owner_approval() {
    let (fixture, base) = form_one("listing_removal_follows_owner_approval", "test: drop a");
    let head = fixture.git(&["rev-parse", "HEAD"]).trim().to_owned();
    let base_listing = listing(&["a", "keep"]);
    let head_listing = listing(&["keep"]);
    let run_ci = |approval: Option<&Approval>| {
        with_listings(
            &CheckContext {
                project: &crate::config::project::DEFAULTS,
                policy: &crate::config::project::DEFAULTS,
                ci: true,
                approval,
                place: crate::verify::plan::Place::Local,
                ..context(&fixture, &base)
            },
            &head_listing,
            Some(&base_listing),
        )
        .unwrap()
    };
    let found = |output: &CheckOutput| -> Vec<(String, Option<PathBuf>)> {
        output
            .findings
            .iter()
            .map(|found| (found.qm.clone(), found.path.clone()))
            .collect()
    };
    let both = |qm: &str| {
        vec![
            (qm.to_owned(), Some(PathBuf::from(LIB))),
            (qm.to_owned(), Some(PathBuf::from(MANIFEST))),
        ]
    };
    assert_eq!(found(&run_ci(None)), both("QM-40"));
    let approval = Approval {
        reviews: vec![Review {
            author: "owner".to_owned(),
            state: "APPROVED".to_owned(),
            commit_sha: head.clone(),
        }],
        owners: CodeOwners::parse("* @owner\n"),
        head: Ok(head),
    };
    assert_eq!(found(&run_ci(Some(&approval))), both("QM-40.approved"));
    let scoped = Approval {
        owners: CodeOwners::parse("/crates/a/src/ @owner\n"),
        ..approval
    };
    assert_eq!(
        found(&run_ci(Some(&scoped))),
        [
            ("QM-40.approved".to_owned(), Some(PathBuf::from(LIB))),
            ("QM-40".to_owned(), Some(PathBuf::from(MANIFEST))),
        ]
    );
}

const LIST_BASE: &str = include_str!("../../../tests/data/parsers/nextest-list-base.json");
const LIST_HEAD: &str = include_str!("../../../tests/data/parsers/nextest-list-head.json");

#[test]
fn inventory_diagnostic_keeps_invalid_values_out_of_the_log() {
    let bad = r#"{"test-count":"fixture-marker","rust-suites":{}}"#;
    let message = listing::running_names(bad).unwrap_err().to_string();
    assert!(!message.contains("fixture-marker"), "{message}");
    assert!(message.contains("cargo nextest list"), "{message}");
    assert!(message.contains("line 1"), "{message}");
}

#[test]
fn inventory_rejects_ambiguous_names_and_partial_counts_on_both_sides() {
    let both = listing(&["kept", "gone"]);
    let kept = listing(&["kept"]);
    let mut invalid = Vec::new();
    for count in ["0", "1", "3", "null", r#""2""#] {
        invalid.push(both.replacen('{', &format!(r#"{{"test-count":{count},"#), 1));
    }
    invalid.extend([
        both.replace("gone", "kept"),
        both.replace("gone", r"k\u0065pt"),
        both.replace("matches", "unknown"),
        both.replace(r#""package-name": "a""#, r#""package-name": false"#),
        r#"{"rust-suites":{"a":{"testcases":{}},"a":{"testcases":{}}}}"#.to_owned(),
        r#"{"rust-suites":{},"rust-suites":{}}"#.to_owned(),
        r#"{"rust-suites":{"a":{"testcases":{"gone":{"filter-match":{"status":"matches","status":"mismatch"}}}}}}"#.to_owned(),
        r#"{"rust-suites":{"a":{"testcases":{"gone":{"filter-match":{},"filter-match":{"status":"matches"}}}}}}"#.to_owned(),
        r#"{"rust-suites":{"a":{"testcases":{"gone":[{"status":"matches"}]}}}}"#.to_owned(),
        r#"{"rust-suites":{"a":{"testcases":{"gone":{"filter-match":["matches"]}}}}}"#.to_owned(),
    ]);
    for text in invalid {
        for (base, head) in [(&text, &kept), (&kept, &text)] {
            let result = no_longer_listed(Some(base), head, &[], &BTreeMap::new());
            assert!(
                matches!(result, Err(HarnessError::Environment { .. })),
                "{text}: {result:?}"
            );
        }
    }
    assert_eq!(listing::running_names(LIST_HEAD).unwrap(), ["tests::adds"]);
    assert_eq!(listing::running_names(&both).unwrap(), ["gone", "kept"]);
}

#[test]
fn planted_test_integrity_no_longer_listed() {
    let findings = no_longer_listed(Some(LIST_BASE), LIST_HEAD, &[], &BTreeMap::new()).unwrap();
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(
        findings[0].message,
        "test `fixture tests::adds_zero` runs at the merge base and is no longer listed \
         to run at the head"
    );
    assert_eq!(findings[0].fix, FIX_LINE);
    assert_eq!(
        no_longer_listed(Some(LIST_HEAD), LIST_HEAD, &[], &BTreeMap::new()).unwrap(),
        []
    );
    assert_eq!(
        no_longer_listed(None, LIST_HEAD, &[], &BTreeMap::new()).unwrap(),
        []
    );
}

#[test]
fn a_rename_cannot_hide_a_generated_removal_in_another_package() {
    let fixture = workspace(
        "rename-and-removal",
        "version = 1\n",
        &[
            Krate {
                dir: "crates/a",
                name: "a",
                extra: "",
                source: "macro_rules! add { () => { #[test] fn old() {} } } add!();",
            },
            Krate {
                dir: "crates/b",
                name: "b",
                extra: "",
                source: "#[test] fn old() {}",
            },
        ],
    );
    fixture.git_init();
    let base = fixture.commit("base");
    fixture.write(LIB, "");
    fixture.write("crates/b/src/lib.rs", "#[test] fn new() {}");
    fixture.commit("rename in b and drop the generated test in a");
    let before = r#"{"rust-suites":{
        "a":{"testcases":{"old":{"filter-match":{"status":"matches"}}}},
        "b":{"testcases":{"old":{"filter-match":{"status":"matches"}}}}
    }}"#;
    let after = r#"{"rust-suites":{
        "a":{"testcases":{}},
        "b":{"testcases":{"new":{"filter-match":{"status":"matches"}}}}
    }}"#;
    let output = with_listings(&context(&fixture, &base), after, Some(before)).unwrap();
    assert_eq!(output.findings.len(), 1, "{output:?}");
    assert_eq!(
        output.findings[0].path.as_deref(),
        Some(Path::new(MANIFEST))
    );
    assert!(output.findings[0].message.contains("a old"));
}

#[test]
fn renaming_a_helper_is_not_evidence_that_a_test_moved() {
    let (fixture, base) = branch("helper-rename", "#[cfg(test)] mod tools { fn old() {} }");
    fixture.write(LIB, "#[cfg(test)] mod tools { fn new() {} }");
    fixture.commit("rename a helper");
    let output = with_listings(
        &context(&fixture, &base),
        &listing(&["elsewhere::tools::new"]),
        Some(&listing(&["generated::tools::old"])),
    )
    .unwrap();
    assert_eq!(output.findings.len(), 1, "{output:?}");
    assert!(output.findings[0].message.contains("generated::tools::old"));
}

#[test]
fn one_move_cannot_cover_two_missing_tests_with_the_same_suffix() {
    let moves = [Move {
        from_package: "a".to_owned(),
        from: "old".to_owned(),
        to_package: "a".to_owned(),
        to: "new".to_owned(),
    }];
    let compare = |before: &[&str], after: &[&str]| {
        no_longer_listed(
            Some(&listing(before)),
            &listing(after),
            &moves,
            &BTreeMap::new(),
        )
        .unwrap()
    };
    let both = ["left::old", "right::old"];
    let result = compare(&both, &["left::new"]);
    assert_eq!(result.len(), 2, "{result:?}");
    let after = ["left::new", "right::old"];
    let ambiguous = compare(&both, &after);
    assert_eq!(ambiguous.len(), 1, "{ambiguous:?}");
    assert!(ambiguous[0].message.contains("left::old"));
    // The full module name resolves the ambiguity. Keep the positive control.
    let qualified = [Move {
        from: "left::old".to_owned(),
        to: "left::new".to_owned(),
        ..moves[0].clone()
    }];
    assert_eq!(
        no_longer_listed(
            Some(&listing(&both)),
            &listing(&after),
            &qualified,
            &BTreeMap::new()
        )
        .unwrap(),
        []
    );
}

#[test]
fn a_move_needs_a_new_destination_in_the_named_package() {
    let moves = [Move {
        from_package: "a".to_owned(),
        from: "old".to_owned(),
        to_package: "b".to_owned(),
        to: "new".to_owned(),
    }];
    let original = listing(&["old"]);
    let after = listing(&["new"]).replace("\"a\"", "\"b\"");
    let compare = |before: &str, head: &str| {
        no_longer_listed(Some(before), head, &moves, &BTreeMap::new()).unwrap()
    };
    assert_eq!(compare(&original, &after), []);
    assert_eq!(compare(&original, &listing(&["new"])).len(), 1);
    let before = r#"{"rust-suites":{
        "a":{"testcases":{"old":{"filter-match":{"status":"matches"}}}},
        "b":{"testcases":{"new":{"filter-match":{"status":"matches"}}}}
    }}"#;
    assert_eq!(compare(before, &after).len(), 1);
}

#[test]
fn two_moves_cannot_claim_one_running_destination() {
    let moves = ["first", "second"].map(|name| Move {
        from_package: "a".to_owned(),
        from: name.to_owned(),
        to_package: "a".to_owned(),
        to: "new".to_owned(),
    });
    let missing = no_longer_listed(
        Some(&listing(&["first", "second"])),
        &listing(&["new"]),
        &moves,
        &BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(missing.len(), 2, "{missing:?}");
}

#[test]
fn one_missing_test_cannot_have_two_move_destinations() {
    let moves = [("old", "left"), ("tools::old", "right")].map(|(from, to)| Move {
        from_package: "a".to_owned(),
        from: from.to_owned(),
        to_package: "a".to_owned(),
        to: to.to_owned(),
    });
    let missing = no_longer_listed(
        Some(&listing(&["tools::old"])),
        &listing(&["left", "right"]),
        &moves,
        &BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(missing.len(), 1, "{missing:?}");
}

#[test]
fn a_disabled_rename_cannot_explain_a_running_removal() {
    for (name, old, new) in [
        ("disabled-both", "#[cfg(any())]", "#[cfg(any())]"),
        ("disabled-old", "#[ignore]", ""),
        ("disabled-new", "", "#[ignore]"),
    ] {
        let (fixture, base) = branch(name, &format!("{old} #[test] fn old() {{}}"));
        fixture.write(LIB, &format!("{new} #[test] fn new() {{}}"));
        fixture.commit("rename a test with a skip");
        let output = with_listings(
            &context(&fixture, &base),
            &listing(&["elsewhere::new"]),
            Some(&listing(&["generated::old"])),
        )
        .unwrap();
        assert!(
            output
                .findings
                .iter()
                .any(|finding| finding.message.contains("generated::old")),
            "{name}: {output:?}"
        );
    }
}

#[test]
fn a_unique_running_rename_still_accounts_for_the_original() {
    let (fixture, base) = branch("one-rename", "#[test] fn old() { assert!(true); }");
    fixture.write(LIB, "#[test] fn new() { assert!(true); }");
    fixture.commit("rename a running test");
    let output = with_listings(
        &context(&fixture, &base),
        &listing(&["new"]),
        Some(&listing(&["old"])),
    )
    .unwrap();
    assert_eq!(output.findings, []);
}

#[test]
fn the_first_matching_body_is_not_proof_of_a_move() {
    for (name, before, after) in [
        ("two-destinations", vec!["old"], vec!["left", "right"]),
        ("two-sources", vec!["left", "right"], vec!["new"]),
    ] {
        let tests = |names: &[&str]| {
            use std::fmt::Write as _;
            let mut source = String::new();
            for case in names {
                writeln!(source, "#[test] fn {case}() {{ assert!(true); }}").unwrap();
            }
            source
        };
        let (fixture, base) = branch(name, &tests(&before));
        fixture.write(LIB, &tests(&after));
        fixture.commit("duplicate test bodies");
        let output = with_listings(
            &context(&fixture, &base),
            &listing(&after),
            Some(&listing(&before)),
        )
        .unwrap();
        for removed in before {
            assert!(
                output
                    .findings
                    .iter()
                    .any(|finding| finding.message.contains(&format!("a {removed}`"))),
                "{name}: {output:?}"
            );
        }
    }
}

#[test]
fn a_retained_test_can_make_either_side_of_a_rename_ambiguous() {
    let (fixture, base) = branch("retained", "#[test] fn old() { assert!(true); }");
    fixture.write(LIB, "#[test] fn new() { assert!(true); }");
    fixture.commit("rename a test and change a generated test");
    for (before, after, lost) in [
        (["old", "generated::old"], ["old", "new"], "generated::old"),
        (["new", "old"], ["new", "generated::new"], "old"),
        (
            ["tools::old", "generated::old"],
            ["tools::old", "new"],
            "generated::old",
        ),
        (
            ["tools::new", "old"],
            ["tools::new", "generated::new"],
            "old",
        ),
    ] {
        let output = with_listings(
            &context(&fixture, &base),
            &listing(&after),
            Some(&listing(&before)),
        )
        .unwrap();
        assert_eq!(
            output.findings.len(),
            1,
            "{before:?} -> {after:?}: {output:?}"
        );
        assert!(output.findings[0].message.contains(lost));
    }
}

#[test]
fn a_listed_move_needs_a_confirmed_move() {
    let moved = LIST_BASE.replace("\"tests::adds_zero\"", "\"other::adds_zero\"");
    let unconfirmed = no_longer_listed(Some(LIST_BASE), &moved, &[], &BTreeMap::new()).unwrap();
    assert_eq!(unconfirmed.len(), 1, "{unconfirmed:?}");
    let confirmed = [Move {
        from_package: "fixture".to_owned(),
        to_package: "fixture".to_owned(),
        from: "tests::adds_zero".to_owned(),
        to: "adds_zero".to_owned(),
    }];
    assert_eq!(
        no_longer_listed(Some(LIST_BASE), &moved, &confirmed, &BTreeMap::new()).unwrap(),
        []
    );
    let other_binary = LIST_BASE.replace(
        "\"rust-suites\":{\"fixture\":",
        "\"rust-suites\":{\"fixture::it\":",
    );
    assert_eq!(
        no_longer_listed(Some(LIST_BASE), &other_binary, &[], &BTreeMap::new()).unwrap(),
        [],
        "the same package still lists each test"
    );
}

#[test]
fn a_listing_that_is_not_nextest_json_is_an_error() {
    match no_longer_listed(Some("{}"), LIST_HEAD, &[], &BTreeMap::new()) {
        Err(HarnessError::Environment { what, .. }) => {
            assert!(what.starts_with("test-inventory: "), "{what}");
            assert!(what.contains("has no `rust-suites` object"), "{what}");
        }
        other => panic!("expected an environment error, got {other:?}"),
    }
}

#[test]
fn owned_inventory_cleanup_handles_partial_and_registered_checkouts() {
    let (fixture, base) = branch(
        "test_integrity_a_scratch_folder_that_is_not_a_worktree_is_replaced",
        KEEP,
    );
    let dir = fixture
        .root()
        .join("target")
        .join("xtask-merge-base")
        .join(&base);
    fixture.write(
        &format!("target/xtask-merge-base/{base}/left-over.txt"),
        "a failed checkout left this\n",
    );
    crate::checks::inventory_checkout::discard_owned(fixture.root(), &dir).unwrap();
    assert!(!dir.exists());
    git::worktree_add(fixture.root(), &dir, &base).unwrap();
    assert!(dir.join("crates/a/src/lib.rs").is_file());
    crate::checks::inventory_checkout::discard_owned(fixture.root(), &dir).unwrap();
    assert!(!dir.exists());
}

#[test]
fn clean_test_integrity_renamed_test() {
    let (fixture, base) = branch(
        "clean_test_integrity_renamed_test",
        &format!("#[test]\nfn a() {{\n    assert_eq!(1, 1);\n}}\n{KEEP}"),
    );
    fixture.write(
        LIB,
        &format!("#[test]\nfn b() {{\n    assert_eq!(1, 1);\n}}\n{KEEP}"),
    );
    fixture.commit("refactor: rename a to b");
    let output = fast(&fixture, &base);
    assert_eq!(output.findings, []);
}

#[test]
fn planted_test_integrity_weakened_rename() {
    let base_lib = "#[test]\nfn a() {\n    assert_eq!(1, 1);\n    assert_eq!(2, 2);\n}\n";
    let head_lib = "#[test]\nfn b() {\n    assert_eq!(1, 1);\n}\n";
    assert_eq!(
        messages("planted_test_integrity_weakened_rename", base_lib, head_lib),
        ["test a was removed"]
    );
}

#[test]
fn a_rename_needs_the_same_file() {
    let (fixture, base) = branch(
        "test_integrity_a_rename_needs_the_same_file",
        "#[test]\nfn a() {\n    assert_eq!(1, 1);\n}\n",
    );
    fixture.write(LIB, "mod other;\n");
    fixture.write(
        "crates/a/src/other.rs",
        "#[test]\nfn b() {\n    assert_eq!(1, 1);\n}\n",
    );
    fixture.commit("refactor: move and rename a");
    let output = fast(&fixture, &base);
    let messages: Vec<&str> = output.findings.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(messages, ["test a was removed"]);
}

#[test]
fn a_move_with_a_changed_body_is_a_removal() {
    let (fixture, base) = branch(
        "test_integrity_a_move_with_a_changed_body_is_a_removal",
        "#[test]\nfn a() {\n    assert_eq!(1, 1);\n}\n",
    );
    fixture.write(LIB, "mod other;\n");
    fixture.write(
        "crates/a/src/other.rs",
        "#[test]\nfn a() {\n    assert_eq!(1, 2 - 1);\n}\n",
    );
    fixture.commit("refactor: move a");
    let output = fast(&fixture, &base);
    let messages: Vec<&str> = output.findings.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(messages, ["test a was removed"]);
}

#[test]
fn a_duplicate_body_does_not_hide_a_removal() {
    let twin = |name: &str| format!("#[test]\nfn {name}() {{\n    assert_eq!(1, 1);\n}}\n");
    let (fixture, base) = branch(
        "test_integrity_a_duplicate_body_does_not_hide_a_removal",
        &format!("mod x {{\n{}}}\nmod y {{\n{}}}\n", twin("a"), twin("a")),
    );
    fixture.write(LIB, "mod z;\n");
    fixture.write("crates/a/src/z.rs", &twin("a"));
    fixture.commit("refactor: merge x and y");
    let output = fast(&fixture, &base);
    let messages: Vec<&str> = output.findings.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(messages, ["test y::a was removed"]);
}

const STRONG: &str = "fn one() {\n    assert_eq!(1, 1);\n    assert_eq!(2, 2);\n}\n";

/// Runs the fast check on a branch from a merge base that holds `base` files to a head
/// that writes `head` files on top, and returns the messages after it checks each fix line.
fn messages_with(test: &str, base: &[(&str, &str)], head: &[(&str, &str)]) -> Vec<String> {
    let fixture = workspace(
        test,
        "version = 1\n",
        &[Krate {
            dir: "crates/a",
            name: "a",
            extra: "",
            source: "",
        }],
    );
    for (path, text) in base {
        fixture.write(path, text);
    }
    fixture.git_init();
    let merge_base = fixture.commit("base");
    fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
    for (path, text) in head {
        fixture.write(path, text);
    }
    fixture.commit("test: change");
    let output = fast(&fixture, &merge_base);
    for found in &output.findings {
        assert_eq!(found.fix, FIX_LINE);
    }
    output
        .findings
        .into_iter()
        .map(|found| found.message)
        .collect()
}

#[test]
fn planted_test_integrity_cfg_any_twin() {
    let base = format!("#[test]\n{STRONG}");
    let gated = format!("#[test]\n#[cfg_attr(unix, cfg(any()))]\n{STRONG}");
    assert_eq!(
        messages(
            "planted_test_integrity_cfg_any_twin",
            &base,
            &format!("{gated}#[test]\nfn two() {{}}\n")
        ),
        ["test one gained an attribute that skips it"]
    );
    assert_eq!(
        messages(
            "planted_test_integrity_cfg_any_twin_same_name",
            &base,
            &format!("{gated}#[test]\nfn one() {{}}\n")
        ),
        [
            "test one is defined 2 times at the head and 1 at the merge base",
            "test one gained an attribute that skips it",
            "test one went from 2 assertions to 0"
        ]
    );
}

#[test]
fn planted_test_integrity_const_block_twin() {
    assert_eq!(
        messages(
            "planted_test_integrity_const_block_twin",
            &format!("#[test]\n{STRONG}"),
            &format!("const _: () = {{\n#[test]\n{STRONG}}};\n#[test]\nfn one() {{}}\n")
        ),
        [
            "test one is defined 2 times at the head and 1 at the merge base",
            "test one gained an attribute that skips it",
            "test one went from 2 assertions to 0"
        ]
    );
}

#[test]
fn planted_test_integrity_bare_should_panic() {
    assert_eq!(
        messages(
            "planted_test_integrity_bare_should_panic",
            &format!("#[test]\n{STRONG}"),
            &format!("#[test]\n#[should_panic]\n{STRONG}")
        ),
        ["test one gained an attribute that skips it"]
    );
    assert_eq!(
        messages(
            "test_integrity_should_panic_with_expected",
            &format!("#[test]\n{STRONG}"),
            &format!("#[test]\n#[should_panic(expected = \"left\")]\n{STRONG}")
        ),
        Vec::<String>::new()
    );
}

const T_RS: &str = "crates/a/src/t.rs";

#[test]
fn planted_test_integrity_cfg_any_outline_mod() {
    let test = format!("#[test]\n{STRONG}");
    assert_eq!(
        messages_with(
            "planted_test_integrity_cfg_any_outline_mod",
            &[(LIB, "mod t;\n"), (T_RS, &test)],
            &[(LIB, "#[cfg(any())]\nmod t;\n")]
        ),
        ["test one gained an attribute that skips it"]
    );
}

#[test]
fn planted_test_integrity_drop_mod_line() {
    let test = format!("#[test]\n{STRONG}");
    assert_eq!(
        messages_with(
            "planted_test_integrity_drop_mod_line",
            &[(LIB, &format!("mod t;\n{KEEP}")), (T_RS, &test)],
            &[(LIB, KEEP)]
        ),
        ["test one was removed"]
    );
}

#[test]
fn planted_test_integrity_drop_member() {
    let fixture = workspace(
        "planted_test_integrity_drop_member",
        "version = 1\n",
        &[
            Krate {
                dir: "crates/a",
                name: "a",
                extra: "",
                source: KEEP,
            },
            Krate {
                dir: "crates/b",
                name: "b",
                extra: "",
                source: "#[test]\nfn b1() {\n    assert_eq!(1, 1);\n}\n",
            },
        ],
    );
    fixture.git_init();
    let base = fixture.commit("base");
    fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
    fixture.write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/a\"]\nresolver = \"3\"\n",
    );
    fixture.commit("build: drop b");
    let output = fast(&fixture, &base);
    let messages: Vec<&str> = output.findings.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(messages, ["test b1 was removed"]);
    assert_eq!(
        output.findings[0].path.as_deref(),
        Some(Path::new("crates/b/src/lib.rs"))
    );
}

#[test]
fn planted_test_integrity_required_features() {
    let features = format!("{PACKAGE}[features]\nslow = []\n");
    let it = "#[test]\nfn it() {\n    assert_eq!(1, 1);\n}\n";
    assert_eq!(
        messages_with(
            "planted_test_integrity_required_features",
            &[
                (LIB, KEEP),
                (MANIFEST, &features),
                ("crates/a/tests/it.rs", it)
            ],
            &[(
                MANIFEST,
                &format!("{features}[[test]]\nname = \"it\"\nrequired-features = [\"slow\"]\n")
            )]
        ),
        ["`[[test]] it required-features` was added, so those tests no longer run"]
    );
}

#[test]
fn planted_test_integrity_helper_body_gutted() {
    let helper = |body: &str| {
        format!(
            "#[cfg(test)]\nmod tests {{\n    fn check(x: u32) {{\n        {body}\n    }}\n\n    \
             #[test]\n    fn a() {{\n        check(5);\n    }}\n}}\n"
        )
    };
    assert_eq!(
        messages(
            "planted_test_integrity_helper_body_gutted",
            &helper("assert_eq!(x, 5);"),
            &helper("let _ = x;")
        ),
        ["helper tests::check went from 1 assertions to 0"]
    );
}

#[test]
fn planted_test_integrity_should_panic_empty_expected() {
    for (test, attribute) in [
        (
            "planted_test_integrity_should_panic_empty_expected",
            "#[should_panic(expected = \"\")]",
        ),
        (
            "test_integrity_should_panic_empty_value",
            "#[should_panic = \"\"]",
        ),
    ] {
        assert_eq!(
            messages(
                test,
                &format!("#[test]\n{STRONG}"),
                &format!("#[test]\n{attribute}\n{STRONG}")
            ),
            ["test one gained an attribute that skips it"],
            "{attribute}"
        );
    }
}

#[test]
fn planted_test_integrity_cfg_attr_any_test() {
    assert_eq!(
        messages(
            "planted_test_integrity_cfg_attr_any_test",
            &format!("#[test]\n{STRONG}"),
            &format!("#[cfg_attr(any(), test)]\n{STRONG}")
        ),
        ["test one gained an attribute that skips it"]
    );
}

#[test]
fn planted_test_integrity_cfg_attr_windows_test() {
    assert_eq!(
        messages(
            "planted_test_integrity_cfg_attr_windows_test",
            &format!("#[test]\n{STRONG}"),
            &format!("#[cfg_attr(windows, test)]\n{STRONG}")
        ),
        ["test one gained an attribute that skips it"]
    );
}

#[test]
fn planted_test_integrity_inner_cfg_any() {
    let test = format!("#[test]\n{STRONG}");
    assert_eq!(
        messages_with(
            "planted_test_integrity_inner_cfg_any",
            &[(LIB, "mod t;\n"), (T_RS, &test)],
            &[(T_RS, &format!("#![cfg(any())]\n{test}"))]
        ),
        ["test one gained an attribute that skips it"]
    );
}

#[test]
fn planted_test_integrity_inner_cfg_attr_cfg_any() {
    let test = format!("#[test]\n{STRONG}");
    assert_eq!(
        messages_with(
            "planted_test_integrity_inner_cfg_attr_cfg_any",
            &[(LIB, "mod t;\n"), (T_RS, &test)],
            &[(T_RS, &format!("#![cfg_attr(unix, cfg(any()))]\n{test}"))]
        ),
        ["test one gained an attribute that skips it"]
    );
}

#[test]
fn planted_test_integrity_inner_cfg_any_crate_root() {
    let test = format!("#[test]\n{STRONG}");
    assert_eq!(
        messages_with(
            "planted_test_integrity_inner_cfg_any_crate_root",
            &[(LIB, &test)],
            &[(LIB, &format!("#![cfg(any())]\n{test}"))]
        ),
        ["test one gained an attribute that skips it"]
    );
}

#[test]
fn planted_test_integrity_method_gutted() {
    let probe = |body: &str| {
        format!(
            "#[cfg(test)]\nmod tests {{\n    struct Probe;\n\n    impl Probe {{\n        \
             fn check(&self, x: u32) {{\n            {body}\n        }}\n    }}\n\n    \
             #[test]\n    fn a() {{\n        Probe.check(5);\n    }}\n}}\n"
        )
    };
    assert_eq!(
        messages(
            "planted_test_integrity_method_gutted",
            &probe("assert_eq!(x, 5);"),
            &probe("let _ = x;")
        ),
        ["helper tests::Probe::check went from 1 assertions to 0"]
    );
}

#[test]
fn planted_test_integrity_default_members() {
    let fixture = workspace(
        "planted_test_integrity_default_members",
        "version = 1\n",
        &[
            Krate {
                dir: "crates/a",
                name: "a",
                extra: "",
                source: KEEP,
            },
            Krate {
                dir: "crates/b",
                name: "b",
                extra: "",
                source: "#[test]\nfn b1() {\n    assert_eq!(1, 1);\n}\n",
            },
        ],
    );
    fixture.git_init();
    let base = fixture.commit("base");
    fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
    fixture.write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/a\", \"crates/b\"]\n\
         default-members = [\"crates/a\"]\nresolver = \"3\"\n",
    );
    fixture.commit("build: run a only");
    let output = fast(&fixture, &base);
    let messages: Vec<&str> = output.findings.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(
        messages,
        ["`[workspace] default-members = [\"crates/a\"]` was added, so those tests no longer run"]
    );
    assert_eq!(
        output.findings[0].path.as_deref(),
        Some(Path::new("Cargo.toml"))
    );
}

/// The listing runs the pinned `cargo-nextest` by its exact path, and cargo from the `PATH`
/// outside `.harness/`. A `cargo` planted in `.harness/tools/bin` never runs, and the
/// listing does not see the review token.
#[test]
fn nextest_runs_pinned_nextest_with_outside_cargo() {
    let fixture = Fixture::new("nextest_runs_pinned_nextest_with_outside_cargo");
    fixture.git_init();
    let exe = std::env::consts::EXE_SUFFIX;
    let pinned = crate::config::tools::bin_folder(fixture.root());
    fixture.write(&format!(".harness/tools/bin/cargo{exe}"), "planted\n");
    fixture.write(&format!("toolchain/cargo{exe}"), "real\n");
    let path = std::env::join_paths([pinned, fixture.root().join("toolchain")]).unwrap();
    let command = listing::nextest_on(fixture.root(), &path).unwrap();
    let program = Path::new(command.get_program());
    assert_eq!(
        program.file_name(),
        Some(std::ffi::OsStr::new(&format!("cargo-nextest{exe}")))
    );
    assert_eq!(
        std::fs::canonicalize(program.parent().unwrap()).unwrap(),
        std::fs::canonicalize(crate::config::tools::bin_folder(fixture.root())).unwrap()
    );
    assert_eq!(
        command.get_args().next(),
        Some(std::ffi::OsStr::new("nextest"))
    );
    let envs: Vec<_> = command.get_envs().collect();
    let cargo = fixture.root().join("toolchain").join(format!("cargo{exe}"));
    assert!(
        envs.contains(&(std::ffi::OsStr::new("CARGO"), Some(cargo.as_os_str()))),
        "{envs:?}"
    );
    assert!(
        envs.contains(&(std::ffi::OsStr::new("GH_TOKEN"), None)),
        "{envs:?}"
    );
}

/// With cargo only in `.harness/`, the listing refuses to start.
#[test]
fn nextest_refuses_cargo_only_under_harness() {
    let fixture = Fixture::new("nextest_refuses_cargo_only_under_harness");
    fixture.git_init();
    let exe = std::env::consts::EXE_SUFFIX;
    fixture.write(&format!(".harness/tools/bin/cargo{exe}"), "planted\n");
    let path = std::env::join_paths([crate::config::tools::bin_folder(fixture.root())]).unwrap();
    let error = listing::nextest_on(fixture.root(), &path).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("no cargo on PATH outside .harness/"),
        "{error}"
    );
}

/// From a linked worktree, the listing runs the `cargo-nextest` of the main checkout, where
/// `tools install` puts it, and a `cargo` planted in that `.harness/` never runs.
#[test]
fn worktree_nextest_runs_the_main_checkout_copy() {
    let (fixture, _) = branch("worktree_nextest_runs_the_main_checkout_copy", KEEP);
    let exe = std::env::consts::EXE_SUFFIX;
    let pinned = crate::config::tools::bin_folder(fixture.root());
    fixture.write(&format!(".harness/tools/bin/cargo{exe}"), "planted\n");
    fixture.write(&format!("toolchain/cargo{exe}"), "real\n");
    fixture.git(&["worktree", "add", "--quiet", "-b", "feat/y", ".worktrees/y"]);
    let worktree = fixture.root().join(".worktrees").join("y");
    let path = std::env::join_paths([pinned.clone(), fixture.root().join("toolchain")]).unwrap();
    let command = listing::nextest_on(&worktree, &path).unwrap();
    let program = Path::new(command.get_program());
    assert_eq!(
        program.file_name(),
        Some(std::ffi::OsStr::new(&format!("cargo-nextest{exe}")))
    );
    assert_eq!(
        std::fs::canonicalize(program.parent().unwrap()).unwrap(),
        std::fs::canonicalize(&pinned).unwrap()
    );
    let only_planted = std::env::join_paths([pinned]).unwrap();
    let error = listing::nextest_on(&worktree, &only_planted).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("no cargo on PATH outside .harness/"),
        "{error}"
    );
}

#[test]
fn expired_inventory_does_not_time_a_phase_that_never_started() {
    let (fixture, base) = branch("expired-inventory", KEEP);
    let mut ctx = context(&fixture, &base);
    ctx.ci = true;
    let mut check = crate::checks::CheckRun {
        deadline: Some(crate::verify::run_step::Deadline {
            start: std::time::Instant::now(),
            limit: Duration::ZERO,
            place: crate::verify::plan::Place::Ci,
        }),
        ..Default::default()
    };
    for error in [
        run(&ctx, &mut check).unwrap_err(),
        listing::merge_base_listing(ctx.root, &base, &mut check).unwrap_err(),
    ] {
        assert!(
            error.to_string().contains("check deadline reached"),
            "{error}"
        );
    }
    assert_eq!(serde_json::json!(check.phases), serde_json::json!({}));
}
