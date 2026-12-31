//! A new event can leave several states without a decision.
use super::{Beside, Case, Catalog, Outcome};
use crate::engine::answer::{BaseValue, Value};
use crate::measures::{Crossing, Judged};
const ROW: &str = "state-event-table";

fn run(path: &str, before: &str, after: &str) -> Judged {
    let source = |text: &str| [(path.to_owned(), text.to_owned())].into_iter().collect();
    let case = Case {
        base: Some(source(before)),
        files: source(after),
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

fn compare(answer: Judged, line: u32, missing: u64, mark: Crossing) {
    counts(answer, line, 0, missing, mark);
}

fn counts(answer: Judged, line: u32, previous: u64, missing: u64, mark: Crossing) {
    let Outcome::Found { rows, open, .. } = answer.outcome else {
        panic!("{:?}", answer.outcome)
    };
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(rows.len(), 1);
    let at = &rows[0].0;
    assert_eq!(at.place.lines.unwrap().first, line);
    assert_eq!(at.sides.head, Value::count(missing));
    assert_eq!(at.sides.bases, [BaseValue::same(Value::count(previous))]);
    assert_eq!(answer.crossings, [mark]);
}

const RUST: &str = r"enum Gate { Open, Shut }
enum Action { Unlock, Lock }
fn react(g: Gate, a: Action) {
    match (g,a) {
        (Gate::Open, Action::Lock) => close(),
        (Gate::Open, Action::Unlock) => (),
        (Gate::Shut, Action::Lock) => refuse(),
        (Gate::Shut, Action::Unlock) => lift(),
        _ => (),
    }
}
";

fn event(body: &str) -> String {
    RUST.replace("Unlock, Lock", "Unlock, Lock, Ring").replace(
        "_ => ()",
        &format!("(Gate::Open, Action::Ring) => ring(), {body} _ => ()"),
    )
}

#[test]
fn rust_an_empty_fallback_leaves_one_unanswered_pair() {
    compare(run("gate.rs", RUST, &event("")), 4, 1, Crossing::Beyond);
}

#[test]
fn rust_an_explicit_ignore_is_an_answer() {
    compare(
        run("gate.rs", RUST, &event("(Gate::Shut, Action::Ring) => (),")),
        4,
        0,
        Crossing::Within,
    );
}

#[test]
fn rust_a_fallback_that_refuses_the_event_covers_the_pair() {
    let new = event("").replace("_ => ()", "_ => refuse()");
    compare(run("gate.rs", RUST, &new), 4, 0, Crossing::Within);
}

const TS: &str = r"type Door = 'open' | 'shut';
type Signal = 'unlock' | 'lock';
function next(d: Door, s: Signal) {
    switch (d) {
      case 'open':
        switch (s) { case 'unlock': return 0; case 'lock': return 1; default: return null; }
      case 'shut':
        switch (s) { case 'unlock': return 1; case 'lock': return 0; default: return null; }
    }
}";

#[test]
fn two_empty_inner_defaults_leave_two_unanswered_pairs() {
    let new = TS.replace("| 'lock';", "| 'lock' | 'ring';");
    compare(run("door.ts", TS, &new), 4, 2, Crossing::Beyond);
}

#[test]
fn one_inner_switch_handles_the_new_event() {
    let new = TS.replace("| 'lock';", "| 'lock' | 'ring';").replacen(
        "default:",
        "case 'ring': return 2; default:",
        1,
    );
    compare(run("door.ts", TS, &new), 4, 1, Crossing::Beyond);
}

#[test]
fn two_separate_switches_do_not_make_a_table() {
    let text = "type A = 'hot'|'cold'; type B = 'low'|'high'; function reset(a:A,b:B){switch(a){case 'hot':break; case 'cold':break;} switch(b){case 'low':break;case 'high':break;}}";
    let answer = run("reset.ts", text, &text.replace("'hot'|", "'warm'|'hot'|"));
    assert!(matches!(answer.outcome, Outcome::NotHere), "{answer:?}");
}

const PY: &str = r"from enum import Enum
class Gate(Enum):
    OPEN = 1
    SHUT = 2
class Action(Enum):
    LOCK = 1
    UNLOCK = 2
def react(g: Gate, a: Action):
    match (g,a):
        case (Gate.OPEN, Action.LOCK): close()
        case (Gate.OPEN, Action.UNLOCK): pass
        case (Gate.SHUT, Action.LOCK): refuse()
        case (Gate.SHUT, Action.UNLOCK): lift()
        case _: pass
";

#[test]
fn python_an_explicit_pass_covers_only_its_named_pair() {
    let new = PY
        .replace("UNLOCK = 2", "UNLOCK = 2\n    RING = 3")
        .replace(
            "case _:",
            "case (Gate.OPEN, Action.RING): pass\n        case _:",
        );
    compare(run("gate.py", PY, &new), 10, 1, Crossing::Beyond);
}

const GO: &str = r"package example
type Gate int
const (
    Open Gate = iota
    Shut
)
type Action int
const (
    Lock Action = iota
    Unlock
)
func react(g Gate, a Action) {
    switch g {
    case Open:
        switch a {
        case Lock: closeGate()
        case Unlock: return
        default: return
        }
    case Shut:
        switch a {
        case Lock: refuse()
        case Unlock: lift()
        default: return
        }
    }
}";

#[test]
fn go_a_nonempty_default_can_refuse_a_new_event() {
    let new = GO
        .replace("    Unlock\n", "    Unlock\n    Ring\n")
        .replacen("default: return", "default: refuse()", 1);
    compare(run("gate.go", GO, &new), 14, 1, Crossing::Beyond);
}

#[test]
fn an_outer_else_cannot_answer_inside_a_named_state() {
    let new = TS
        .replace("| 'lock';", "| 'lock' | 'ring';")
        .replace("    }", "      default: throw new Error();\n    }");
    compare(run("door.ts", TS, &new), 4, 2, Crossing::Beyond);
}

#[test]
fn a_guard_is_not_an_unconditional_answer() {
    let new = event("(Gate::Shut, Action::Ring) if can_ring() => ring(),");
    let answer = run("gate.rs", RUST, &new);
    assert!(
        matches!(answer.outcome, Outcome::Unknown{why,..} if why.contains(&crate::engine::answer::Reason::UnknownForm))
    );
}

#[test]
fn retired_gaps_do_not_cancel_out_different_new_gaps() {
    let old = event("");
    let new = event("(Gate::Shut, Action::Ring) => ring(),")
        .replace("(Gate::Open, Action::Lock) => close(),", "");
    counts(run("gate.rs", &old, &new), 4, 1, 1, Crossing::Beyond);
}

#[test]
fn a_table_too_large_for_the_work_allowance_is_unknown() {
    let names = |prefix: &str| {
        (0..3300)
            .map(|i| format!("{prefix}{i}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let large = event("")
        .replace("Open, Shut", &format!("Open, Shut, {}", names("Gate")))
        .replace(
            "Unlock, Lock",
            &format!("Unlock, Lock, {}", names("Action")),
        );
    let answer = run("gate.rs", RUST, &large);
    assert!(
        matches!(&answer.outcome, Outcome::Unknown{why,..} if why.contains(&crate::engine::answer::Reason::WorkLimit)),
        "{answer:?}"
    );
}

fn beside_types(old: &str, new: &str, body: &str) -> Judged {
    let source = |text: &str| {
        [
            ("types.ts".to_owned(), text.to_owned()),
            ("next.ts".to_owned(), body.to_owned()),
        ]
        .into_iter()
        .collect()
    };
    let case = Case {
        base: Some(source(old)),
        files: source(new),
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

#[test]
fn the_changed_declaration_reaches_an_unchanged_function() {
    let (types, body) = TS.split_once("function ").unwrap();
    let new = types.replace("| 'lock';", "| 'lock' | 'ring';");
    compare(
        beside_types(types, &new, &format!("function {body}")),
        2,
        2,
        Crossing::Beyond,
    );
}

#[test]
fn an_unrelated_file_change_leaves_the_table_in_the_population() {
    let (types, body) = TS.split_once("function ").unwrap();
    let new = format!("{types}type Temperature = 'hot'|'cold';");
    let answer = beside_types(types, &new, &format!("function {body}"));
    assert!(
        matches!(answer.outcome, Outcome::Unchanged { others: 1, .. }),
        "{answer:?}"
    );
}

#[test]
fn two_different_event_parameters_do_not_describe_one_table() {
    let new = TS
        .replace("s: Signal", "s: Signal, second: Signal")
        .replacen("switch (s)", "switch (second)", 1);
    let answer = run("door.ts", TS, &new);
    assert!(
        matches!(&answer.outcome,Outcome::Unknown{why,..} if why.contains(&crate::engine::answer::Reason::UnknownForm)),
        "{answer:?}"
    );
}

#[test]
fn a_pair_with_an_undefined_axis_is_not_evidence_of_coverage() {
    let new = TS.replace("type Signal = 'unlock' | 'lock';", "");
    let answer = run("door.ts", TS, &new);
    assert!(
        matches!(&answer.outcome,Outcome::Unknown{why,..} if why.contains(&crate::engine::answer::Reason::UnclearLink)),
        "{answer:?}"
    );
}

#[test]
fn a_new_gap_is_reported_separately_from_an_existing_one() {
    let old = event("");
    let new = old.replace("(Gate::Shut, Action::Lock) => refuse(),", "");
    let answer = run("gate.rs", &old, &new);
    let Outcome::Found { rows, .. } = &answer.outcome else {
        panic!("{:?}", answer.outcome)
    };
    assert!(rows[0].0.text.contains("2 unanswered"), "{rows:?}");
    counts(answer, 4, 1, 2, Crossing::Beyond);
}

#[test]
fn the_base_keeps_the_count_before_a_repair() {
    let old = event("");
    let new = event("(Gate::Shut, Action::Ring) => ring(),");
    counts(run("gate.rs", &old, &new), 4, 1, 0, Crossing::Within);
}

#[test]
fn an_old_gap_is_visible_after_a_change_to_another_arm() {
    let old = event("");
    let new = old.replace("refuse()", "deny()");
    counts(run("gate.rs", &old, &new), 4, 1, 1, Crossing::Within);
}

#[test]
fn closing_one_of_two_gaps_leaves_the_other_on_both_sides() {
    let new = event("");
    let old = new.replace("(Gate::Shut, Action::Lock) => refuse(),", "");
    counts(run("gate.rs", &old, &new), 4, 2, 1, Crossing::Within);
}

#[test]
fn two_tables_on_one_line_keep_their_own_gaps_and_explanations() {
    let (prefix, rest) = RUST.split_once("    match").unwrap();
    let body = rest.trim_end().strip_suffix('}').unwrap();
    let expression = format!(
        "match {}",
        body.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    let old = format!("{prefix}    {expression} {expression}\n}}");
    let new = old.replacen("(Gate::Shut, Action::Lock) => refuse(),", "", 1);
    let answer = run("gate.rs", &old, &new);
    let Outcome::Found { rows, .. } = &answer.outcome else {
        panic!("{:?}", answer.outcome)
    };
    assert_eq!(answer.crossings, [Crossing::Beyond, Crossing::Within]);
    assert!(rows[0].0.text.contains("1 new"));
    assert!(rows[1].0.text.contains("0 new"));
    assert_ne!(rows[0].0.place, rows[1].0.place);
}
