use super::*;

fn mutant(id: u32, kind: MutantKind, function: &str, state: MutantState) -> Mutant {
    let (was, now) = match kind {
        MutantKind::Emptied => (format!("fn {function}() -> bool {{"), "true"),
        MutantKind::LeftOutCall => ("save(x)".to_owned(), ""),
        MutantKind::TurnedCondition => ("x".to_owned(), "!x"),
        MutantKind::AndOr => ("a && b".to_owned(), "a || b"),
        MutantKind::Edge => ("a < b".to_owned(), "a <= b"),
    };
    let reached = state != MutantState::Unreached;
    Mutant {
        id,
        path: "src/a.rs".to_owned(),
        line: id * 10,
        kind,
        function: function.to_owned(),
        was,
        now: now.to_owned(),
        advice: "write a test".to_owned(),
        state,
        reached_by: reached.then(|| "t::one".to_owned()).into_iter().collect(),
        noticed_by: Vec::new(),
        new_tests_only: false,
        why: None,
        infected: None,
    }
}

fn report(mutants: Vec<Mutant>) -> MutantReport {
    let mut report = MutantReport::new(String::new(), ReportScope::Change);
    report.mutants = mutants;
    report
}

#[test]
fn the_most_telling_come_first_and_each_function_once_before_a_second() {
    use MutantKind::{AndOr, Edge, Emptied, LeftOutCall};
    let own = report(vec![
        mutant(1, Edge, "a", MutantState::Survived),
        mutant(2, LeftOutCall, "b", MutantState::Survived),
        mutant(3, AndOr, "b", MutantState::Survived),
        mutant(4, Emptied, "b", MutantState::Survived),
        mutant(5, Edge, "c", MutantState::Noticed),
    ]);
    let own = words("mutants", &own);
    let facts: Vec<&str> = own.problems.iter().map(|one| one.fact.as_str()).collect();
    assert_eq!(
        facts,
        [
            "no test notices when `b` does nothing",
            "no test notices `a <= b` in place of `a < b`",
            "no test notices when `save(x)` is left out",
            "no test notices `a || b` in place of `a && b`",
        ]
    );
    assert_eq!(own.summary, "1 of 5 changes noticed, 4 not noticed");
    assert_eq!(
        own.problems[0].notes,
        ["the body returned `true` at once; 1 test ran it and passed: t::one"]
    );
}

#[test]
fn true_and_false_are_one_change_and_count_only_together() {
    let pair = |one, two| {
        let first = mutant(1, MutantKind::Emptied, "a", one);
        let second = Mutant {
            id: 2,
            now: "false".to_owned(),
            state: two,
            ..first.clone()
        };
        words("mutants", &report(vec![first, second]))
    };
    let both = pair(MutantState::Survived, MutantState::Survived);
    assert_eq!(both.summary, "0 of 1 change noticed, 1 not noticed");
    let note = &both.problems[0].notes[0];
    assert!(note.starts_with("the body returned `true`, and then `false`, at once; "));
    let one = pair(MutantState::Survived, MutantState::Noticed);
    assert_eq!((one.survived, &*one.summary), (0, "1 of 1 change noticed"));
    let open = pair(MutantState::Survived, MutantState::NotTried);
    assert_eq!(open.survived, 0);
}

#[test]
fn what_was_not_tried_is_said() {
    let mut own = report(vec![
        mutant(1, MutantKind::Edge, "a", MutantState::Unreached),
        mutant(2, MutantKind::Edge, "a", MutantState::NotTried),
    ]);
    (own.tests_all, own.tests_asked, own.above_limit) = (200, 36, 4);
    own.tests_failing = vec!["t::red".to_owned()];
    own.left_out = vec![("Go".to_owned(), "go is not installed".to_owned())];
    let own = words("mutants", &own);
    assert_eq!(
        own.summary,
        "0 of 1 change noticed, 1 on a line that no test runs; 5 changes not tried; \
         164 slow tests not tried"
    );
    assert_eq!(
        own.notes,
        [
            "no test runs src/a.rs:10",
            "left out, because it fails without a change: t::red",
            "Go was not tried: go is not installed",
            "try all: `cargo xtask verify mutants --no-limit`",
        ]
    );
    // The next sample has other places, and no option tries the whole project.
    let mut sample = report(vec![mutant(
        1,
        MutantKind::Edge,
        "a",
        MutantState::NotTried,
    )]);
    sample.scope = ReportScope::Sample;
    assert_eq!(words("mutants", &sample).notes, [""; 0]);
    let none = words("mutants", &report(Vec::new()));
    assert_eq!(none.summary, "no changed line to try");
}
