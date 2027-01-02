use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::shape::tests::judged;

fn state(old: &str, now: &str) -> Outcome {
    judged("hidden-state", &[("app.py", now)], Some(&[("app.py", old)])).outcome
}

#[test]
fn package_initialization_is_not_a_repeatable_call() {
    let old = "package counter\nvar total int\n";
    let now = format!("{old}func init() {{ total = 2 }}\nfunc reset() {{ total = 3 }}\n");
    let got = judged(
        "hidden-state",
        &[("counter.go", &now)],
        Some(&[("counter.go", old)]),
    )
    .outcome;
    let Outcome::Found { rows, .. } = got else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].0.text.contains("reset"));
}

#[test]
fn ask_for_the_edited_write_even_if_the_binding_is_old() {
    let old = "data = []\ndef log(): data.append(1)\n";
    let now = format!("{old}def clear():\n    data.clear()\n    data.append(2)\n");
    let Outcome::Found { rows, .. } = state(old, &now) else {
        panic!("no write");
    };
    assert_eq!(rows.len(), 1);
    let (hit, age) = &rows[0];
    assert_eq!(*age, Newness::New);
    assert_eq!(hit.place.lines.unwrap().first, 4);
    assert!(hit.text.contains("data") && hit.text.contains("clear"));
    assert_eq!(hit.question.as_ref().unwrap().status, "Open");
    for extra in [
        "def size(): return len(data)\n",
        "def size(data): data.clear()\n",
        "def size():\n    data=[]\n    data.clear()\n",
    ] {
        assert!(matches!(
            state(old, &format!("{old}{extra}")),
            Outcome::Clear { .. }
        ));
    }
}

#[test]
fn captured_data_is_distinct_from_a_new_local_of_the_same_name() {
    let body = "def make():\n    buf=[]\n    def push():\n        buf.append(1)\n    return push\n";
    assert!(matches!(state("", body), Outcome::Found { .. }));
    let local = body.replace("buf.append", "buf=[]\n        buf.append");
    assert!(matches!(state("", &local), Outcome::Clear { .. }));
}

#[test]
fn a_rust_const_is_copied_at_use_but_a_static_shares_its_value() {
    let text = "use std::sync::atomic::{AtomicU32, Ordering};\nconst A:AtomicU32=AtomicU32::new(0);\nstatic B:AtomicU32=AtomicU32::new(0);\nfn next(){ A.store(0,Ordering::Relaxed); B.store(0,Ordering::Relaxed); }\n";
    let got = judged("hidden-state", &[("src/a.rs", text)], Some(&[]));
    let Outcome::Found { rows, .. } = got.outcome else {
        panic!("missing shared write");
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.place.name.as_deref(), Some("B"));
}

#[test]
fn an_unresolved_external_assignment_stays_open() {
    let got = state("", "def reset():\n    global missing\n    missing = 1\n");
    assert!(
        matches!(got,Outcome::Unknown {ref why,..} if why.contains(&Reason::UnclearLink)),
        "{got:?}"
    );
}
