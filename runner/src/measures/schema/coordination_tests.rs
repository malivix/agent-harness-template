//! Inspect declared guarantees without executing the project's query.

use crate::engine::answer::{Outcome, Reason};
use crate::measures::shape::tests::judged;

const ROW: &str = "coordination-need";
const PATH: &str = "harness/declared.toml";
const RULE: &str = "[[rule]]\nstore='ledger'\nname='nonnegative'\nquery='SELECT id FROM balance WHERE total < 0'\n";

fn check(settings: &str) -> Outcome {
    judged(ROW, &[(PATH, settings)], None).outcome
}

#[test]
fn additions_and_concurrent_read_then_write_are_different() {
    for kind in [
        "unique",
        "nonnegative-sum",
        "foreign-key-with-delete",
        "growing-set",
    ] {
        let rule = format!("{RULE}kind='{kind}'\nguard='none'\n");
        let answer = check(&rule);
        if kind == "growing-set" {
            assert!(matches!(answer, Outcome::Clear { .. }), "{answer:?}");
        } else {
            assert!(
                matches!(&answer,Outcome::Found { rows,open,.. } if rows.len()==1 && open.is_empty() && rows[0].0.text.contains("nonnegative")),
                "{kind}: {answer:?}"
            );
        }
    }
}

#[test]
fn named_guarantees_apply_only_to_their_own_rule() {
    for guard in ["single-writer", "transaction-lock", "constraint"] {
        let one =
            format!("{RULE}kind='nonnegative-sum'\nguard='{guard}'\nevidence='post_balance'\n");
        let answer = check(&one);
        assert!(matches!(answer, Outcome::Clear { .. }), "{answer:?}");
        let other = RULE.replace("ledger", "credit");
        let both = check(&format!(
            "{one}{other}kind='nonnegative-sum'\nguard='none'\n"
        ));
        assert!(
            matches!(&both,Outcome::Found {rows,..} if rows.len()==1 && rows[0].0.text.contains("credit")),
            "{both:?}"
        );
    }
}

#[test]
fn incomplete_or_conflicting_declarations_are_unknown() {
    let naked = format!("{RULE}kind='unique'\nguard='none'\n");
    for rule in [
        RULE.to_owned(),
        format!("{RULE}kind='unique'\n"),
        format!("{RULE}kind='unique'\nguard='single-writer'\n"),
        format!("{RULE}kind='unknown'\nguard='none'\n"),
        naked.replace("SELECT id FROM balance WHERE total < 0", "EXECUTE q"),
        format!("{naked}{}", naked.replace("unique", "growing-set")),
    ] {
        let answer = check(&rule);
        assert!(
            matches!(&answer,Outcome::Unknown{why,..} if why.contains(&Reason::UnknownForm)),
            "{rule}: {answer:?}"
        );
    }
}

#[test]
fn unfinished_queries_do_not_establish_coordination() {
    for ending in [
        "total <",
        "total =",
        "total > 0 AND",
        "",
        "total IN",
        "total BETWEEN",
        "title ILIKE",
        "total LIMIT",
    ] {
        let query = RULE.replace("total < 0", ending);
        let answer = check(&format!(
            "{query}kind='unique'\nguard='constraint'\nevidence='limited'\n"
        ));
        assert!(
            matches!(&answer, Outcome::Unknown {why,..} if why.contains(&Reason::UnknownForm)),
            "{query}: {answer:?}"
        );
    }
}
