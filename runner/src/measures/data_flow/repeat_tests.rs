//! Ordinary calculations in private helpers.
use crate::engine::answer::Outcome;
use crate::measures::Crossing;
use crate::measures::shape::tests::judged;
const ROW: &str = "repeated-check-downward";
const FILE: &str = "src/amount.py";
const TWO: &str = "def first(x):\n    if x < 5: return 0\n    return _rate(x)\ndef second(y):\n    if y < 5: return 0\n    return _rate(y)\n";
const HELPER: &str = "def _rate(n):\n    if n < 5: return 0\n    return n+1\n";
fn check(before: &str, head: &str) {
    let got = judged(ROW, &[(FILE, head)], Some(&[(FILE, before)]));
    let Outcome::Found { rows, .. } = got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.place.name.as_deref(), Some("_rate"));
    assert_eq!(rows[0].0.place.lines.unwrap().first, 1);
    assert!(rows[0].0.text.contains("2 calls"));
    assert_eq!(got.crossings, [Crossing::Beyond]);
}

#[test]
fn the_same_rule_must_precede_each_call() {
    let base = format!("def _rate(n): return n+1\n{TWO}");
    let head = format!("{HELPER}{TWO}");
    check(&base, &head);
    let unguarded = head.replace("    if y < 5: return 0\n", "");
    check(&unguarded, &head);
    let old = judged(ROW, &[(FILE, &head)], Some(&[("src/old.py", &head)]));
    assert_eq!(old.crossings, [Crossing::Within], "{old:?}");
}

#[test]
fn an_unchecked_call_or_a_changed_argument_stops_the_question() {
    for second in [
        "return _rate(y)",
        "if y < 6: return 0\n    return _rate(y)",
        "if y < 5: return 0\n    y-=3\n    return _rate(y)",
        "if y < 5: return 0\n    return _rate(y-1)",
        "if y < 5: return _rate(y)\n    return _rate(y)",
        "if y < 5:\n        if y < 5: return 0\n    return _rate(y)",
        "v=_rate(y)\n    if y < 5: return 0\n    return _rate(y)+v",
    ] {
        let text = format!(
            "{HELPER}{}def second(y):\n    {second}\n",
            TWO.split("def second").next().unwrap()
        );
        let got = judged(ROW, &[(FILE, &text)], Some(&[]));
        assert!(
            matches!(got.outcome, Outcome::Clear { .. }),
            "{text} {got:?}"
        );
    }
}

#[test]
fn a_public_entry_or_a_callback_is_not_a_private_chain() {
    let text = format!("{HELPER}{TWO}");
    let public = text.replace("_rate", "rate");
    let outside = judged(ROW, &[(FILE, &public)], Some(&[]));
    assert!(
        matches!(outside.outcome, Outcome::Clear { .. }),
        "{outside:?}"
    );
    for extra in [
        "def callback(): return _rate\n",
        "def callback(x):\n    f=_rate\n    return f(x)\n",
    ] {
        let code = format!("{text}{extra}");
        let got = judged(ROW, &[(FILE, &code)], Some(&[]));
        assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
    }
}

#[test]
fn a_length_check_can_be_repeated_in_a_private_helper() {
    let text = format!("{HELPER}{TWO}");
    let mut both = text.clone();
    for var in ["n", "x", "y"] {
        both = both.replace(&format!("{var} < 5"), &format!("len({var}) == 0"));
    }
    check(&text, &both);
}

#[test]
fn a_history_gap_cannot_establish_a_new_question() {
    let text = format!("{HELPER}{TWO}");
    let got = judged(ROW, &[(FILE, &text)], None);
    assert!(
        matches!(&got.outcome,Outcome::Unknown{why,..} if why.contains(&crate::engine::answer::Reason::NoMergeBase)),
        "{got:?}"
    );
}

#[test]
fn the_same_caller_can_also_pass_the_function_around() {
    let text = format!("{HELPER}{TWO}").replace(
        "return _rate(y)",
        "callback=_rate\n    return _rate(y)+callback(3)",
    );
    let got = judged(ROW, &[(FILE, &text)], Some(&[]));
    assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
}

#[test]
fn a_collection_changed_in_between_is_not_already_checked() {
    let code = "def _total(xs):\n    if len(xs)==0: return 0\n    return xs[0]\ndef run(x):\n    if len(x)==0: return 0\n    x.clear()\n    return _total(x)\n";
    let got = judged(ROW, &[(FILE, code)], Some(&[]));
    assert!(got.crossings.is_empty(), "{got:?}");
}

#[test]
fn a_local_length_function_can_change_the_condition() {
    let text = "def _total(xs):\n    if len(xs)==0: return 0\n    return 1\ndef caller(x,len):\n    if len(x)==0: return 0\n    return _total(x)\n";
    let got = judged(ROW, &[(FILE, text)], Some(&[]));
    assert!(got.crossings.is_empty(), "{got:?}");
}

#[test]
fn an_argument_or_a_later_iteration_can_change_a_collection() {
    let helper = "def _total(xs,t):\n    if len(xs)==0: return 0\n    return 1\n";
    for body in [
        "return _total(x,x.clear())",
        "while more():\n        n=_total(x,0)\n        x.clear()\n    return n",
    ] {
        let text = format!("{helper}def run(x):\n    if len(x)==0: return 0\n    {body}\n");
        let got = judged(ROW, &[(FILE, &text)], Some(&[]));
        assert!(got.crossings.is_empty(), "{got:?}");
    }
}

#[test]
fn a_project_definition_of_len_is_not_a_known_collection_test() {
    let text = "def len(xs): return 3\ndef _total(xs):\n    if len(xs)==0: return 0\n    return 1\ndef caller(x):\n    if len(x)==0: return 0\n    return _total(x)\n";
    let got = judged(ROW, &[(FILE, text)], Some(&[]));
    assert!(got.crossings.is_empty(), "{got:?}");
}

#[test]
fn another_language_does_not_replace_the_builtin_length_test() {
    let code = "def _total(xs):\n    if len(xs)==0: return 0\n    return 1\ndef caller(x):\n    if len(x)==0: return 0\n    return _total(x)\n";
    let side = ("src/b.rs", "fn len()->u32 { 4 }\n");
    let got = judged(ROW, &[(FILE, code), side], Some(&[side]));
    assert_eq!(got.crossings, [Crossing::Beyond], "{got:?}");
}

#[test]
fn a_missing_piece_can_hide_an_unchecked_call() {
    let code = format!("{HELPER}{TWO}");
    let got = judged(ROW, &[(FILE, &code), ("src/b.py", "x = = 1\n")], Some(&[]));
    assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
}
