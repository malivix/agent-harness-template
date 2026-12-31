//! Audited packages are distinct from those with only an exemption.
use crate::engine::answer::{Amount, BaseValue, Outcome, Reason};
use crate::measures::shape::tests::judged;
use crate::measures::{Crossing, Judged};
const ROW: &str = "audited-dependencies";
const LOCK: &str = "Cargo.lock";
const CONFIG: &str = "supply-chain/config.toml";
const AUDITS: &str = "supply-chain/audits.toml";
const HEADER: &str = "[cargo-vet]\nversion='0.10'\n";
const GRAPH: &str = r"
version=4
[[package]]
name='demo'
version='1.0.0'
dependencies=['draw 1.0.0','draw 2.0.0']
[[package]]
name='draw'
version='1.0.0'
source='registry+https://github.com/rust-lang/crates.io-index'
[[package]]
name='draw'
version='2.0.0'
source='registry+https://github.com/rust-lang/crates.io-index'
";
const FIRST: &str = "[[audits.draw]]\ncriteria='safe-to-deploy'\nversion='1.0.0'\n";
const SECOND: &str = "[[audits.draw]]\ncriteria='safe-to-deploy'\nversion='2.0.0'\n";
const EXEMPT: &str = "[[exemptions.draw]]\nversion='2.0.0'\ncriteria='safe-to-deploy'\n";
const DELTA: &str = "[[audits.draw]]\ncriteria='safe-to-deploy'\ndelta='1.0.0 -> 2.0.0'\n";

fn check(before: &[(&str, &str)], after: &[(&str, &str)]) -> Judged {
    let code = ("src/lib.rs", "pub fn changed() {}");
    let mut files = after.to_vec();
    files.push(code);
    judged(ROW, &files, Some(before))
}
fn record(j: &Judged, key: &str) -> (Amount, Vec<BaseValue>, Crossing) {
    let Outcome::Found { rows, open, .. } = &j.outcome else {
        panic!("{:?}", j.outcome)
    };
    assert!(open.is_empty(), "{open:?}");
    let (index, (hit, _)) = rows
        .iter()
        .enumerate()
        .find(|(_, (f, _))| f.place.name.as_deref() == Some(key))
        .unwrap();
    (
        hit.sides.head.amount,
        hit.sides.bases.clone(),
        j.crossings[index],
    )
}
#[test]
fn an_exemption_instead_of_one_of_two_audits_is_a_regression() {
    let all = format!("{FIRST}{SECOND}");
    let exception = format!("{HEADER}{EXEMPT}");
    let j = check(
        &[(LOCK, GRAPH), (AUDITS, &all), (CONFIG, HEADER)],
        &[(LOCK, GRAPH), (AUDITS, FIRST), (CONFIG, &exception)],
    );
    let (n, base, mark) = record(&j, "exemptions");
    assert_eq!(n, Amount::Count(1));
    assert_eq!(
        base,
        [BaseValue::same(crate::engine::answer::Value::count(0))]
    );
    assert_eq!(mark, Crossing::Beyond);
    assert_eq!(record(&j, "audited").0, Amount::Share { part: 1, whole: 2 });
}
#[test]
fn delta_audits_chain_from_a_review_but_never_from_an_unrooted_cycle() {
    let cycle = format!(
        "{DELTA}{}",
        DELTA.replace("1.0.0 -> 2.0.0", "2.0.0 -> 1.0.0")
    );
    let chain = format!("{FIRST}{DELTA}");
    let before = format!("{HEADER}{EXEMPT}");
    for (records, count) in [(&chain, 2), (&cycle, 0)] {
        let j = check(
            &[(LOCK, GRAPH), (AUDITS, FIRST), (CONFIG, &before)],
            &[(LOCK, GRAPH), (AUDITS, records), (CONFIG, HEADER)],
        );
        assert_eq!(
            record(&j, "audited").0,
            Amount::Share {
                part: count,
                whole: 2
            }
        );
        assert_ne!(record(&j, "audited").2, Crossing::Beyond);
        assert_eq!(record(&j, "exemptions").2, Crossing::Within);
    }
}
#[test]
fn missing_sources_and_unsupported_criteria_are_not_empty_audits() {
    for files in [
        vec![(LOCK, GRAPH), (CONFIG, HEADER)],
        vec![(LOCK, GRAPH), (CONFIG, HEADER), (AUDITS, "[audits")],
        vec![
            (LOCK, GRAPH),
            (CONFIG, HEADER),
            (
                AUDITS,
                "[[audits.draw]]\nversion='1.0.0'\ncriteria='custom'\n",
            ),
        ],
    ] {
        let j = check(&[], &files);
        assert!(
            matches!(j.outcome,Outcome::Unknown{ref why,..} if !why.contains(&Reason::NotBuilt)),
            "{:?}",
            j.outcome
        );
    }
}
#[test]
fn unreviewed_packages_are_in_the_denominator_and_exemptions_stay_separate() {
    let except = format!("{HEADER}{EXEMPT}");
    let j = check(
        &[(LOCK, GRAPH), (CONFIG, HEADER), (AUDITS, "[audits]\n")],
        &[(LOCK, GRAPH), (CONFIG, &except), (AUDITS, "[audits]\n")],
    );
    assert_eq!(record(&j, "audited").0, Amount::Share { part: 0, whole: 2 });
    assert_eq!(record(&j, "exemptions").0, Amount::Count(1));
}
#[test]
fn an_old_exception_for_another_version_is_ignored() {
    let expired = format!("{HEADER}{}", EXEMPT.replace("2.0.0", "1.9.9"));
    let j = check(
        &[(LOCK, GRAPH), (CONFIG, HEADER), (AUDITS, FIRST)],
        &[(LOCK, GRAPH), (CONFIG, &expired), (AUDITS, FIRST)],
    );
    assert_eq!(record(&j, "exemptions").0, Amount::Count(0));
    assert_eq!(record(&j, "audited").0, Amount::Share { part: 1, whole: 2 });
}

#[test]
fn expired_records_cannot_stand_in_for_current_reviews() {
    let old = format!("{FIRST}until='2000-01-01'\n");
    let ended = format!("{HEADER}{EXEMPT}until='2000-01-01'\n");
    let j = check(
        &[(LOCK, GRAPH), (AUDITS, FIRST), (CONFIG, HEADER)],
        &[(LOCK, GRAPH), (AUDITS, &old), (CONFIG, &ended)],
    );
    assert_eq!(record(&j, "audited").0, Amount::Share { part: 0, whole: 2 });
    assert_eq!(record(&j, "exemptions").0, Amount::Count(0));
}
#[test]
fn an_exemption_can_support_a_delta_but_does_not_make_it_an_audit() {
    let except = format!("{HEADER}{}", EXEMPT.replace("2.0.0", "1.0.0"));
    let j = check(
        &[(LOCK, GRAPH), (CONFIG, HEADER), (AUDITS, FIRST)],
        &[(LOCK, GRAPH), (CONFIG, &except), (AUDITS, DELTA)],
    );
    assert_eq!(record(&j, "exemptions").0, Amount::Count(1));
    assert_eq!(record(&j, "audited").0, Amount::Share { part: 0, whole: 2 });
}
#[test]
fn never_claim_an_audit_for_a_different_registry_or_an_unresolved_import() {
    let alt = GRAPH.replace(
        "github.com/rust-lang/crates.io-index",
        "registry.example.invalid",
    );
    let imports = format!("{HEADER}[imports.other]\nurl='https://example.invalid/audits.toml'\n");
    for (lock, config) in [(alt.as_str(), HEADER), (GRAPH, imports.as_str())] {
        let j = check(&[], &[(LOCK, lock), (CONFIG, config), (AUDITS, FIRST)]);
        assert!(
            matches!(j.outcome,Outcome::Unknown{ref why,..} if !why.contains(&Reason::NotBuilt)),
            "{:?}",
            j.outcome
        );
    }
}

#[test]
fn an_unmarked_share_does_not_prove_a_count_threshold() {
    use crate::engine::answer::Claim;
    use crate::parsers::facts::{Case, Expected};
    let except = format!("{HEADER}{EXEMPT}");
    let baseline = [(LOCK, GRAPH), (AUDITS, FIRST), (CONFIG, HEADER)];
    for (config, n, wrong) in [
        (HEADER, 0, Expected::Alarm),
        (except.as_str(), 1, Expected::Silence),
    ] {
        let j = check(
            &baseline,
            &[(LOCK, GRAPH), (AUDITS, FIRST), (CONFIG, config)],
        );
        let case = Case {
            found: vec![
                "Cargo.lock audited = 1 of 2 (50 %)".into(),
                format!("Cargo.lock exemptions = {n}"),
            ],
            ..Case::default()
        };
        assert!(case.fault_of(&j, Claim::Value, wrong).is_some());
    }
}

#[test]
fn invalid_sources_and_dates_make_the_result_unknown() {
    let source = GRAPH.replacen(
        "source='registry+https://github.com/rust-lang/crates.io-index'",
        "source=12",
        1,
    );
    let date = format!("{FIRST}until='2026-02-29'\n");
    for (graph, audits) in [(source.as_str(), FIRST), (GRAPH, date.as_str())] {
        let j = check(&[], &[(LOCK, graph), (CONFIG, HEADER), (AUDITS, audits)]);
        assert!(
            matches!(j.outcome, Outcome::Unknown { .. }),
            "{:?}",
            j.outcome
        );
    }
}

#[test]
fn a_lock_change_alone_can_activate_an_exemption() {
    let before = GRAPH.replace("2.0.0", "1.9.9");
    let config = format!("{HEADER}{EXEMPT}");
    let j = judged(
        ROW,
        &[(LOCK, GRAPH), (CONFIG, &config), (AUDITS, FIRST)],
        Some(&[(LOCK, &before), (CONFIG, &config), (AUDITS, FIRST)]),
    );
    assert_eq!(record(&j, "exemptions").2, Crossing::Beyond);
}

#[test]
fn count_each_version_once_even_if_repeated_in_the_records() {
    let config = format!("{HEADER}{EXEMPT}{EXEMPT}");
    let audits = format!("{FIRST}{FIRST}");
    let j = check(&[], &[(LOCK, GRAPH), (CONFIG, &config), (AUDITS, &audits)]);
    assert_eq!(record(&j, "exemptions").0, Amount::Count(1));
    assert_eq!(record(&j, "audited").0, Amount::Share { part: 1, whole: 2 });
}

#[test]
fn a_long_delta_chain_charges_linear_work() {
    use std::fmt::Write as _;
    crate::counted::assert_linear(100, |n| {
        let graph = GRAPH.replace("2.0.0", &format!("1.0.{n}"));
        let mut audits = String::from(FIRST);
        for i in 0..n {
            writeln!(
                audits,
                "[[audits.draw]]\ncriteria='safe-to-deploy'\ndelta='1.0.{i} -> 1.0.{}'",
                i + 1
            )
            .unwrap();
        }
        let j = check(&[], &[(LOCK, &graph), (CONFIG, HEADER), (AUDITS, &audits)]);
        assert_eq!(record(&j, "audited").0, Amount::Share { part: 2, whole: 2 });
    });
}

#[test]
fn one_unlocked_exemption_can_support_multiple_locked_versions() {
    let old = format!("{HEADER}{}", EXEMPT.replace("2.0.0", "0.9.0"));
    let first = DELTA.replace("1.0.0 -> 2.0.0", "0.9.0 -> 1.0.0");
    let chain = format!("{first}{DELTA}");
    let j = check(
        &[(LOCK, GRAPH), (CONFIG, &old), (AUDITS, DELTA)],
        &[(LOCK, GRAPH), (CONFIG, &old), (AUDITS, &chain)],
    );
    let (n, _, mark) = record(&j, "exemptions");
    assert_eq!(n, Amount::Count(1));
    assert_eq!(mark, Crossing::Beyond);
    assert_eq!(record(&j, "audited").0, Amount::Share { part: 0, whole: 2 });
}

#[test]
fn a_comment_alone_is_not_an_empty_audits_table() {
    let j = check(
        &[],
        &[
            (LOCK, GRAPH),
            (CONFIG, HEADER),
            (AUDITS, "# cargo-vet audits file\n"),
        ],
    );
    assert!(
        matches!(j.outcome, Outcome::Unknown { .. }),
        "{:?}",
        j.outcome
    );
}
