//! Released codes outlive their first file and wording.
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::shape::tests::judged;
const ROW: &str = "stable-error-codes";
const DECL: &str = "harness/declared.toml";
const RULE: &str = "[error_codes]\npattern='E[0-9]{3}'\nfile='docs/errors.toml'\n";
const LIST: &str = "docs/errors.toml";
const KNOWN: &str = "# Published codes\nE042='Missing paper'";
const USE: (&str, &str) = ("app.py", "def issue():\n    return 'E042'");
const NONE: (&str, &str) = ("app.py", "def issue():\n    return None");
const ALLOW: &str =
    "[[allow]]\nrow='stable-error-codes'\nplace='E042'\nreason='Retired the printed edition'\n";
type File<'a> = (&'a str, &'a str);
fn changed(site: File<'_>, text: &str) -> Outcome {
    judged(
        ROW,
        &[(DECL, RULE), (LIST, text), site],
        Some(&[(DECL, RULE), (LIST, KNOWN), USE]),
    )
    .outcome
}
fn missing(answer: Outcome, path: &str, line: u32, key: &str) {
    let Outcome::Found { rows, open, .. } = answer else {
        panic!("{answer:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let [(hit, Newness::New)] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(hit.place.path.as_deref(), Some(std::path::Path::new(path)));
    assert_eq!(hit.place.lines.unwrap().first, line);
    assert!(hit.text.contains(key), "{hit:?}");
    assert!(!hit.text.contains("paper"), "{hit:?}");
}
fn quiet(answer: &Outcome) {
    assert!(matches!(answer, Outcome::Clear { .. }), "{answer:?}");
}
fn uncertain(answer: &Outcome, reason: Reason) {
    assert!(
        matches!(answer,Outcome::Unknown{why,..} if why.contains(&reason)),
        "{answer:?}"
    );
}
#[test]
fn removing_both_copies_counts_only_once() {
    missing(changed(NONE, ""), LIST, 2, "E042");
}
#[test]
fn removing_the_literal_alone_counts() {
    missing(changed(NONE, KNOWN), LIST, 2, "E042");
}
#[test]
fn removing_the_entry_alone_counts() {
    missing(changed(USE, ""), LIST, 2, "E042");
}
#[test]
fn discarding_the_file_does_not_hide_a_removed_code() {
    missing(
        judged(
            ROW,
            &[(DECL, RULE), NONE],
            Some(&[(DECL, RULE), (LIST, KNOWN), USE]),
        )
        .outcome,
        LIST,
        2,
        "E042",
    );
}
#[test]
fn published_text_can_change_without_proving_a_new_meaning() {
    let out = changed(USE, "E042='Out of paper'");
    missing(out.clone(), LIST, 1, "E042");
    let Outcome::Found { rows, .. } = out else {
        panic!()
    };
    assert!(rows[0].0.text.contains("text") && !rows[0].0.text.contains("meaning"));
}
#[test]
fn movement_and_quote_changes_are_harmless() {
    quiet(&changed(
        ("codes.ts", "export const missing = \"E042\";"),
        "E042 = \"Missing paper\"",
    ));
}
#[test]
fn a_new_unlisted_code_should_be_published_once() {
    missing(
        changed(("app.py", "code='E042'\nfirst='E043'\nagain='E043'"), KNOWN),
        "app.py",
        2,
        "E043",
    );
}
#[test]
fn an_existing_unlisted_code_is_old() {
    let out = judged(
        ROW,
        &[(DECL, RULE), (LIST, ""), ("new.py", USE.1)],
        Some(&[(DECL, RULE), (LIST, ""), USE]),
    )
    .outcome;
    assert!(
        matches!(&out,Outcome::Found{rows,..} if matches!(rows.as_slice(),[(_,Newness::Old)])),
        "{out:?}"
    );
}
#[test]
fn a_mention_cannot_preserve_a_code() {
    for file in [
        ("test_app.py", USE.1),
        ("lib.rs", "#[test] fn check(){assert_eq!(x,\"E042\");}"),
        ("app.py", "# 'E042'\nmsg='try E042 again'"),
        ("client.ts", "const msg = 'E042' + tail;"),
    ] {
        missing(changed(file, KNOWN), LIST, 2, "E042");
    }
}
#[test]
fn old_approval_is_specific_to_one_break() {
    let d = format!("{RULE}{ALLOW}");
    let before = [(DECL, d.as_str()), (LIST, KNOWN), USE];
    quiet(&judged(ROW, &[(DECL, &d), (LIST, ""), NONE], Some(&before)).outcome);
    missing(
        judged(
            ROW,
            &[(DECL, &d), (LIST, ""), ("app.py", "code='E999'")],
            Some(&before),
        )
        .outcome,
        "app.py",
        1,
        "E999",
    );
}
#[test]
fn a_new_allowance_cannot_excuse_its_own_removal() {
    let d = format!("{RULE}{ALLOW}");
    missing(
        judged(
            ROW,
            &[(DECL, &d), (LIST, ""), NONE],
            Some(&[(DECL, RULE), (LIST, KNOWN), USE]),
        )
        .outcome,
        LIST,
        2,
        "E042",
    );
}
#[test]
fn changing_the_pattern_cannot_hide_a_removal() {
    let d = RULE.replace("E[", "X[");
    missing(
        judged(
            ROW,
            &[(DECL, &d), (LIST, ""), NONE],
            Some(&[(DECL, RULE), (LIST, KNOWN), USE]),
        )
        .outcome,
        LIST,
        2,
        "E042",
    );
}
#[test]
fn a_renamed_code_and_its_entry_are_still_a_break() {
    missing(
        changed(
            ("api.go", "package app\nconst out = \"E541\""),
            "E541='Missing paper'",
        ),
        LIST,
        2,
        "E042",
    );
}
#[test]
fn a_code_only_in_the_list_can_be_retired() {
    missing(
        judged(
            ROW,
            &[(DECL, RULE), (LIST, ""), NONE],
            Some(&[(DECL, RULE), (LIST, KNOWN), NONE]),
        )
        .outcome,
        LIST,
        2,
        "E042",
    );
}
#[test]
fn absent_inputs_are_distinct() {
    uncertain(
        &judged(ROW, &[USE], Some(&[NONE])).outcome,
        Reason::NothingDeclared,
    );
    uncertain(
        &judged(ROW, &[(DECL, RULE), USE, (LIST, KNOWN)], None).outcome,
        Reason::NoMergeBase,
    );
}
#[test]
fn malformed_lists_leave_a_gap() {
    for list in [
        "E042=true",
        "E042=",
        "[service]\nE042='a'",
        "X042='a'",
        "E042=''",
    ] {
        uncertain(&changed(USE, list), Reason::UnknownForm);
    }
}
#[test]
fn patterns_and_list_names_have_limits() {
    for d in [
        RULE.replace("E[0-9]{3}", ".*"),
        RULE.replace("E[0-9]{3}", "("),
        RULE.replace("docs/", "../"),
    ] {
        uncertain(
            &judged(
                ROW,
                &[(DECL, &d), (LIST, KNOWN), USE],
                Some(&[(DECL, &d), (LIST, KNOWN), USE]),
            )
            .outcome,
            Reason::UnknownForm,
        );
    }
}
#[test]
fn multiple_references_and_language_quotes() {
    for file in [
        ("lib.rs", r##"pub const ERR:&str=r#"E042"#;"##),
        ("api.go", "package app\nconst code = `E042`"),
        ("client.ts", "const code = `E042`;"),
    ] {
        quiet(&changed(file, KNOWN));
    }
}

#[test]
fn an_expired_approval_no_longer_permits_removal() {
    let d = format!("{RULE}{ALLOW}until='2001-01-01'\n");
    let before = [(DECL, d.as_str()), (LIST, KNOWN), USE];
    missing(
        judged(ROW, &[(DECL, &d), (LIST, ""), NONE], Some(&before)).outcome,
        LIST,
        2,
        "E042",
    );
}

#[test]
fn an_unlisted_use_at_one_base_cannot_hide_a_break_at_another() {
    use crate::checks::{ReadingCell, measures::judge_rows};
    use crate::engine::{Limits, facts::FactSet};
    use crate::fixture::Fixture;
    use crate::measures::{Catalog, RunWhen};
    let repo = Fixture::new("published_on_one_branch");
    repo.git_init();
    repo.write(DECL, RULE);
    repo.write(LIST, "# errors\n");
    repo.write(USE.0, USE.1);
    repo.commit("feat: introduce an error");
    repo.branch("shipping");
    repo.write(LIST, KNOWN);
    repo.commit("docs: publish the error code");
    repo.git(&["branch", "published"]);
    repo.git(&["checkout", "-q", "main"]);
    repo.write("readme.md", "Current version");
    repo.commit("docs: add an introduction");
    repo.git(&["branch", "unlisted"]);
    repo.git(&[
        "merge",
        "-q",
        "-m",
        "docs: merge published list",
        "published",
    ]);
    repo.git(&["checkout", "-q", "shipping"]);
    repo.git(&["merge", "-q", "-m", "docs: merge introduction", "unlisted"]);
    repo.write(LIST, "# errors\n");
    repo.write(NONE.0, NONE.1);
    let catalog = Catalog::load().unwrap();
    let checks = [catalog.find(ROW).unwrap()];
    let reader = ReadingCell::new(
        repo.root().to_path_buf(),
        Some("main".to_owned()),
        FactSet::default(),
        Vec::new(),
    );
    let input = (
        reader.for_rows(&checks).unwrap(),
        reader.project(RunWhen::Schedule).unwrap(),
    );
    let answer = judge_rows(input, &checks, &Limits::gate())
        .unwrap()
        .pop()
        .unwrap();
    missing(answer.outcome, LIST, 2, "E042");
}
