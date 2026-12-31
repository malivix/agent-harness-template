//! A new member in one file can require an answer in a file the change left alone.
use super::{Beside, Case, Catalog, Outcome};
use crate::engine::answer::Newness;
use crate::measures::Judged;
use std::path::Path;

const ROW: &str = "reach-of-new-value";
const BEFORE: &str = "type Phase = 'queued' | 'started' | 'complete';";
const AFTER: &str = "type Phase = 'queued' | 'started' | 'complete' | 'archived';";
const CHECK: &str = "-- unchanged\nCREATE TABLE job (phase TEXT CHECK (phase IN ('queued', 'started', 'complete')));";

fn run(old: &str, new: &str, path: &str, before: &str, now: &str) -> Judged {
    let source = |ty: &str, listing: &str| {
        [
            ("type.ts".to_owned(), ty.to_owned()),
            (path.to_owned(), listing.to_owned()),
        ]
        .into_iter()
        .collect()
    };
    let case = Case {
        base: Some(source(old, before)),
        files: source(new, now),
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    case.judge(
        catalog.find(ROW).unwrap(),
        &super::super::UNIT,
        Beside::NOTHING,
    )
    .unwrap()
}

fn lost(answer: Judged, path: &str, line: u32) {
    let Outcome::Found { rows, open, .. } = answer.outcome else {
        panic!("{:?}", answer.outcome)
    };
    assert_eq!(open, vec![]);
    assert_eq!(rows.len(), 1);
    let (hit, new) = &rows[0];
    assert_eq!(*new, Newness::New);
    assert_eq!(hit.place.path.as_deref(), Some(Path::new(path)));
    assert_eq!(hit.place.lines.unwrap().first, line);
    assert_eq!(hit.place.name.as_deref(), Some("Phase"));
    assert!(!hit.text.contains("archived"));
}

fn clear(answer: &Judged) {
    assert!(
        matches!(answer.outcome, Outcome::Clear { .. }),
        "{answer:?}"
    );
}

#[test]
fn an_unchanged_sql_constraint_rejects_the_new_state() {
    lost(
        run(BEFORE, AFTER, "schema.sql", CHECK, CHECK),
        "schema.sql",
        2,
    );
}

#[test]
fn a_constraint_that_includes_the_new_state_has_an_answer() {
    let updated = CHECK.replace("'complete'", "'complete','archived'");
    clear(&run(BEFORE, AFTER, "schema.sql", CHECK, &updated));
}

#[test]
fn distinct_lists_and_repetitions_do_not_combine() {
    for text in [
        "SELECT * FROM job WHERE phase IN ('queued','queued');",
        "SELECT * FROM job WHERE phase IN ('queued') AND name IN ('started');",
        "SELECT * FROM job WHERE phase = 'queued'; -- IN ('queued', 'started')",
    ] {
        clear(&run(BEFORE, AFTER, "schema.sql", text, text));
    }
}

#[test]
fn one_old_member_and_the_same_set_give_no_new_finding() {
    clear(&run(BEFORE, BEFORE, "schema.sql", CHECK, CHECK));
    clear(&run(AFTER, BEFORE, "schema.sql", CHECK, CHECK));
}

#[test]
fn a_set_of_strings_in_product_code_is_a_place_to_check() {
    let old = "const supported = ['queued','started','complete'];";
    lost(run(BEFORE, AFTER, "allowed.ts", old, old), "allowed.ts", 1);
    let updated = old.replace("'complete'", "'complete','archived'");
    clear(&run(BEFORE, AFTER, "allowed.ts", old, &updated));
}

#[test]
fn a_switch_without_a_default_needs_the_new_member() {
    let text = "function run(phase: Phase) {\n switch (phase) {case 'queued': case 'started': return 2; case 'complete': return 3;}\n}";
    lost(run(BEFORE, AFTER, "choose.ts", text, text), "choose.ts", 2);
}

#[test]
fn a_deliberate_default_can_cover_the_new_member() {
    let text = "function run(phase: Phase) {\n switch (phase) {case 'queued': case 'started': return 2; default: return 3;}\n}";
    clear(&run(BEFORE, AFTER, "choose.ts", text, text));
}

#[test]
fn a_query_put_together_at_run_time_cannot_be_checked() {
    let text = "function query(values: string) {return 'SELECT * FROM job WHERE phase IN (' + values + ')';}";
    let answer = run(BEFORE, AFTER, "read.ts", text, text);
    assert!(
        matches!(&answer.outcome,Outcome::Unknown{why,..} if why.contains(&crate::engine::answer::Reason::UnknownForm)),
        "{answer:?}"
    );
}

#[test]
fn listed_values_in_guides_and_settings_can_be_stale() {
    for (path, text) in [
        ("config.json", r#"{"allowed":["queued","started"]}"#),
        ("guide.md", "Supported phases: queued, started, complete."),
        (
            "query.ts",
            r#"const q = "SELECT * FROM job WHERE phase IN ('queued','started')";"#,
        ),
    ] {
        lost(run(BEFORE, AFTER, path, text, text), path, 1);
    }
    let text = r#"{"left":["queued"],"right":["started"]}"#;
    clear(&run(BEFORE, AFTER, "config.json", text, text));
}

#[test]
fn compare_stored_spellings_and_count_each_member_once() {
    for (path, old, new) in [
        (
            "phase.py",
            "from enum import Enum\nclass Phase(Enum):\n    Q = 'queued'\n    S = 'started'\n",
            "    A = 'archived'\n",
        ),
        (
            "phase.go",
            "package app\ntype Phase string\nconst Q Phase = \"queued\"\nconst S Phase = \"started\"\n",
            "const A Phase = \"archived\"\n",
        ),
    ] {
        let judge = |query: &str| {
            let side = |ty: &str| {
                [
                    (path.to_owned(), ty.to_owned()),
                    ("schema.sql".to_owned(), query.to_owned()),
                ]
                .into_iter()
                .collect()
            };
            let case = Case {
                base: Some(side(old)),
                files: side(&format!("{old}{new}")),
                ..Case::default()
            };
            let catalog = Catalog::load().unwrap();
            case.judge(
                catalog.find(ROW).unwrap(),
                &super::super::UNIT,
                Beside::NOTHING,
            )
            .unwrap()
        };
        lost(judge(CHECK), "schema.sql", 2);
        clear(&judge(&CHECK.replace("'started'", "'Q'")));
        clear(&judge(&CHECK.replace("'complete'", "'archived'")));
    }
}

#[test]
fn a_new_type_does_not_make_an_existing_list_incomplete() {
    clear(&run("", AFTER, "schema.sql", CHECK, CHECK));
}

#[test]
fn two_added_members_require_two_answers() {
    let new = AFTER.replace("'archived'", "'archived' | 'parked'");
    let updated = CHECK.replace("'complete'", "'archived'");
    lost(
        run(BEFORE, &new, "schema.sql", CHECK, &updated),
        "schema.sql",
        2,
    );
}

#[test]
fn contracts_can_restrict_a_new_member_without_using_a_sql_constraint() {
    for (path, text) in [
        (
            "event.schema.json",
            r#"{"type": "string", "enum": ["queued", "started", "complete"]}"#,
        ),
        ("job.graphql", "enum Stage { queued started complete }"),
        (
            "message.proto",
            "enum Stage { queued = 0; started = 1; complete = 2; }",
        ),
    ] {
        lost(run(BEFORE, AFTER, path, text, text), path, 1);
    }
    let text = r#"{"type": "object", "properties": {"queued":{"type":"number"},"started":{"type":"number"}}}"#;
    clear(&run(BEFORE, AFTER, "event.schema.json", text, text));
}

#[test]
fn shared_spellings_cannot_expand_into_unbounded_findings_or_defaults() {
    let aliases = |declaration: &str| {
        (0..96)
            .map(|n| declaration.replace("Phase", &format!("Phase{n}")))
            .collect::<Vec<_>>()
            .join("\n")
    };
    for text in [
        "const listN = ['queued','started'];",
        "function fN(p: Phase0) { switch(p) {case 'queued': case 'started': return 2; default: return 3;} }",
    ] {
        let listing = (0..96)
            .map(|n| text.replace('N', &n.to_string()))
            .collect::<Vec<_>>()
            .join("\n");
        let answer = run(
            &aliases(BEFORE),
            &aliases(AFTER),
            "list.ts",
            &listing,
            &listing,
        );
        assert!(matches!(answer.outcome, Outcome::Unknown { ref why, .. }
            if why.contains(&crate::engine::answer::Reason::TooLarge)));
        assert!(answer.covered_by_default.len() < 96 * 96);
    }
}

#[test]
fn broken_settings_do_not_prove_that_all_lists_include_a_new_member() {
    let broken = r#"{"allowed":["queued","started""#;
    let answer = run(BEFORE, AFTER, "config.json", broken, broken);
    assert!(
        matches!(answer.outcome, Outcome::Unknown { .. }),
        "{answer:?}"
    );
}

#[test]
fn vendored_settings_neither_create_findings_nor_hide_missing_input() {
    for text in [r#"{"allowed":["queued","started"]}"#, "{"] {
        clear(&run(BEFORE, AFTER, "vendor/config.json", text, text));
    }
}
