use crate::engine::answer::{Bound, Outcome};
use crate::measures::shape::tests::judged;
use crate::measures::{Crossing, Judged};
use std::fmt::Write;

const ROW: &str = "ml-test-score";
const RULES: &str = "harness/declared.toml";
const CODE: &str = "proof.py";
const PROOF: &str = "def check(): return True\n\n";

fn section(last: &str) -> String {
    let mut rules = String::new();
    let hash = crate::sha256::hex(PROOF.as_bytes());
    for i in 1..=7 {
        let answer = if i == 7 { last } else { "auto" };
        if answer.is_empty() {
            continue;
        }
        writeln!(rules,"[[ml_check]]\nitem='infra-{i}'\nanswer='{answer}'\nfile='proof.py'\nline=1\nsha256='{hash}'").unwrap();
    }
    rules
}

fn read(old: &str, now: &str) -> Judged {
    judged(
        ROW,
        &[(RULES, now), (CODE, PROOF)],
        Some(&[(RULES, old), (CODE, PROOF)]),
    )
}

fn infra(result: &Judged) -> (&crate::engine::answer::Finding, Crossing) {
    let Outcome::Found { rows, .. } = &result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(rows.len(), 4);
    let at = rows
        .iter()
        .position(|(r, _)| r.place.name.as_deref() == Some("infra"))
        .unwrap();
    (&rows[at].0, result.crossings[at])
}

#[test]
fn report_each_section_and_the_loss_of_rollback_checks() {
    let old = section("auto");
    for (answer, points, comparison) in [
        ("manual", "6.5", Crossing::Beyond),
        ("no", "6", Crossing::Beyond),
        ("auto", "7", Crossing::Within),
    ] {
        let result = read(&old, &section(answer));
        let (hit, mark) = infra(&result);
        assert_eq!(mark, comparison);
        assert_eq!(hit.sides.head.to_string(), points);
        assert!(
            hit.text.contains("infra-7") && !hit.text.contains("return True"),
            "{hit:?}"
        );
        let Outcome::Found { rows, .. } = &result.outcome else {
            panic!("missing section results: {result:?}");
        };
        for (r, _) in rows {
            if r.place.name.as_deref() != Some("infra") {
                assert_eq!(r.sides.head.bound, Bound::AtLeast);
                assert!(r.text.contains("missing"), "{r:?}");
            }
        }
    }
}

#[test]
fn missing_and_stale_answers_stay_open() {
    let old = section("auto");
    let last = old.rfind("line=1").unwrap();
    for invalid in [
        section(""),
        section("maybe"),
        format!(
            "{}line=2\nsha256='{}'",
            &old[..last],
            crate::sha256::hex(PROOF.as_bytes())
        ),
        format!("{}line=1\nsha256='bad'", &old[..last]),
    ] {
        let result = read(&old, &invalid);
        let (hit, mark) = infra(&result);
        assert_eq!(mark, Crossing::NotComparable);
        assert_eq!(hit.sides.head.to_string(), "at least 6");
        assert!(hit.text.contains("missing") && hit.text.contains("infra-7"));
        assert_eq!(infra(&read(&invalid, &old)).1, Crossing::NotComparable);
    }
    let changed = judged(
        ROW,
        &[(RULES, &old), (CODE, "def check(): return False\n")],
        Some(&[(RULES, &old), (CODE, PROOF)]),
    );
    assert_eq!(infra(&changed).0.sides.head.to_string(), "at least 0");
}

#[test]
fn match_the_same_applicable_items_and_reject_duplicate_ids() {
    let auto = section("auto");
    let skip = section("na");
    assert_eq!(infra(&read(&skip, &skip)).1, Crossing::Within);
    assert_eq!(infra(&read(&auto, &skip)).1, Crossing::NotComparable);
    assert_eq!(infra(&read(&skip, &auto)).1, Crossing::NotComparable);
    let opposite = skip
        .replace("infra-7", "temp")
        .replace("infra-1", "infra-7")
        .replace("temp", "infra-1");
    assert_eq!(infra(&read(&skip, &opposite)).1, Crossing::NotComparable);
    for invalid in [skip.repeat(2), skip.replace("infra-7", "unknown")] {
        assert!(matches!(
            read(&auto, &invalid).outcome,
            Outcome::Unknown { .. }
        ));
    }
}
