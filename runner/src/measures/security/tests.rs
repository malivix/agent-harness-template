use crate::engine::answer::{Newness, Outcome};
use crate::measures::Catalog;
use crate::parsers::facts::{Beside, Case};

const ROW: &str = "split-effect";
fn result(path: &str, before: &str, after: &str) -> Outcome {
    let case = Case {
        files: [(path.into(), after.into())].into(),
        base: Some([(path.into(), before.into())].into()),
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    case.judge(catalog.find(ROW).unwrap(), &super::UNIT, Beside::NOTHING)
        .unwrap()
        .outcome
}
#[test]
fn delivery_links_the_transaction_and_the_notification_to_the_handler() {
    let after = "def record():\n    db.commit()\ndef notify():\n    send_mail()\ndef handle():\n    record()\n    notify()\n";
    let outcome = result("app.py", "def handle():\n    return\n", after);
    let Outcome::Found { rows, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.place.name.as_deref(), Some("handle"));
    assert_eq!(rows[0].0.place.lines.unwrap().first, 5);
    assert_eq!(rows[0].1, Newness::New);
}

#[test]
fn delivery_outbox_and_keyed_messages_stay_clear() {
    for after in [
        "def handle():\n    tx.insert_outbox(event)\n    tx.commit()\ndef worker():\n    send_mail()\n",
        "def handle():\n    tx.execute('INSERT INTO outbox (id) VALUES (?)', key)\n    tx.commit()\n",
        "def handle():\n    tx.commit()\n    queue.publish(event, idempotency_key=request_id)\n",
        "def handle():\n    db.commit()\n    # send_mail()\n    return 'publish()'\n",
        "def handle():\n    git.commit()\n    send_mail()\n",
        "def publish():\n    return 2\ndef handle():\n    tx.commit()\n    publish()\n",
    ] {
        let outcome = result("app.py", "", after);
        assert!(
            matches!(outcome, Outcome::Clear { .. } | Outcome::NoneNew { .. }),
            "{after} {outcome:?}"
        );
    }
}
#[test]
fn delivery_does_not_hide_an_unprotected_second_message() {
    for send in [
        "send_mail()",
        "queue.publish(event, idempotency_key=None)",
        "queue.publish(event, idempotency_key='')",
    ] {
        let after = format!(
            "def handle():\n    db.commit()\n    queue.publish(event, idempotency_key=key)\n    {send}\n"
        );
        let outcome = result("app.py", "", &after);
        let Outcome::Found { rows, .. } = outcome else {
            panic!("{send} {outcome:?}")
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1, Newness::New);
    }
}
#[test]
fn delivery_matches_earlier_operations_by_handler() {
    let old = "def handle():\n    db.commit()\n    send_mail()\n";
    let outcome = result("app.py", old, &format!("# Changed a comment\n{old}"));
    if let Outcome::Found { rows, .. } = outcome {
        assert_eq!(rows[0].1, Newness::Old);
    } else {
        assert!(
            matches!(outcome, Outcome::NoneNew { .. } | Outcome::Unchanged { .. }),
            "{outcome:?}"
        );
    }
}
#[test]
fn delivery_follows_a_helper_across_an_import() {
    let case = Case {
        files: [
            (
                "app.py".into(),
                "from store import save\ndef handle():\n    save()\n    queue.publish(message)\n"
                    .into(),
            ),
            ("store.py".into(), "def save():\n    tx.commit()\n".into()),
        ]
        .into(),
        base: Some([("store.py".into(), "def save():\n    tx.commit()\n".into())].into()),
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    let outcome = case
        .judge(catalog.find(ROW).unwrap(), &super::UNIT, Beside::NOTHING)
        .unwrap()
        .outcome;
    let Outcome::Found { rows, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.place.name.as_deref(), Some("handle"));
    assert_eq!(rows[0].1, Newness::New);
}
#[test]
fn delivery_keeps_dynamic_transaction_statements_open() {
    let after = "def handle(sql):\n    tx.execute(sql)\n    queue.publish(event)\n";
    let outcome = result("app.py", "", after);
    assert!(matches!(outcome, Outcome::Unknown { .. }), "{outcome:?}");
}

#[test]
fn delivery_recognizes_options_on_the_message_itself() {
    for (path, after) in [
        (
            "app.ts",
            "function confirm(){db.commit(); publish(item, { trace: true, idempotencyKey: item.id });}",
        ),
        (
            "app.go",
            "package example\nfunc Confirm(){tx.Commit(); Publish(item, Options{IdempotencyKey: item.ID})}",
        ),
        (
            "app.rs",
            "fn confirm(){tx.commit(); publish(item, Options { idempotency_key: item.id });}",
        ),
        (
            "app.py",
            "def confirm():\n    tx.commit()\n    publish(event, {'idempotency_key':event.id})\n",
        ),
    ] {
        let outcome = result(path, "", after);
        assert!(
            matches!(outcome, Outcome::Clear { .. } | Outcome::NoneNew { .. }),
            "{after} {outcome:?}"
        );
    }
}
#[test]
fn delivery_an_unrelated_nested_key_does_not_cover_the_message() {
    for send in [
        "publish(message, {note: {idempotencyKey: item.id}})",
        "publish(message, {idempotencyKey: null})",
        "publish(message, format({idempotencyKey: item.id}))",
    ] {
        let after = format!("function confirm(){{db.commit(); {send};}}");
        let outcome = result("app.ts", "", &after);
        assert!(
            matches!(outcome, Outcome::Found { .. }),
            "{after} {outcome:?}"
        );
    }
}

#[test]
fn delivery_does_not_guess_at_receivers_or_parameters() {
    for after in [
        "class Storage:\n    def save(self):\n        db.commit()\ndef handle(service):\n    service.save()\n    send_mail()\n",
        "def handle(publish):\n    db.commit()\n    publish()\n",
        "def handle():\n    tx.commit()\n    send_mail(\n",
    ] {
        let outcome = result("app.py", "", after);
        assert!(
            matches!(outcome, Outcome::Unknown { .. }),
            "{after} {outcome:?}"
        );
    }
}
#[test]
fn delivery_checks_the_owner_of_a_method() {
    let old = "class A:\n    def run(self):\n        db.commit()\n        send_mail()\n";
    let outcome = result("app.py", old, &old.replace("class A", "class B"));
    let Outcome::Found { rows, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(rows[0].1, Newness::New);
}
#[test]
fn delivery_ignores_test_callers_but_keeps_recursive_product_code() {
    for after in [
        "fn dispatch(){db.commit(); send_mail();}\n#[test]\nfn exercise(){dispatch();}\n",
        "fn dispatch(){db.commit(); remind();}\nfn remind(){send_mail(); dispatch();}\n",
    ] {
        let outcome = result("app.rs", "", after);
        assert!(
            matches!(outcome, Outcome::Found { .. }),
            "{after} {outcome:?}"
        );
    }
}
#[test]
fn delivery_does_not_use_a_subject_as_a_key() {
    let after = "def handle():\n    db.commit()\n    send_mail(subject=idempotency_key)\n";
    let outcome = result("app.py", "", after);
    assert!(matches!(outcome, Outcome::Found { .. }), "{outcome:?}");
}

#[test]
fn moving_an_existing_delivery_does_not_make_it_new() {
    let source = "def handle():\n    tx.commit()\n    queue.publish(event)\n";
    let case = Case {
        files: [("moved.py".into(), source.into())].into(),
        base: Some([("old.py".into(), source.into())].into()),
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    let outcome = case
        .judge(catalog.find(ROW).unwrap(), &super::UNIT, Beside::NOTHING)
        .unwrap()
        .outcome;
    if let Outcome::Found { rows, .. } = outcome {
        assert_eq!(rows[0].1, Newness::Old);
    } else {
        assert!(
            matches!(outcome, Outcome::NoneNew { .. } | Outcome::Unchanged { .. }),
            "{outcome:?}"
        );
    }
}
#[test]
fn delivery_charges_once_for_each_link_in_a_long_chain() {
    use std::fmt::Write as _;
    crate::counted::assert_linear(64, |count| {
        let mut code = String::from("fn handle(){tx.commit(); relay0();}\n");
        for i in 0..count {
            writeln!(code, "fn relay{i}(){{relay{}();}}", i + 1).unwrap();
        }
        writeln!(code, "fn relay{count}(){{send_mail();}}").unwrap();
        let outcome = result("app.rs", "", &code);
        let Outcome::Found { rows, .. } = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0.place.name.as_deref(), Some("handle"));
    });
}

#[test]
fn delivery_a_same_named_receiver_cannot_add_an_effect_from_the_caller_itself() {
    let after = "def archive(store):\n    store.archive()\n    db.commit()\n";
    let outcome = result("app.py", "", after);
    assert!(
        matches!(outcome, Outcome::Clear { .. } | Outcome::NoneNew { .. }),
        "{outcome:?}"
    );
}
