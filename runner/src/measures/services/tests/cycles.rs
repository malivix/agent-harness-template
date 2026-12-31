//! Only synchronous edges can complete a waiting cycle. Relations have owners.
use super::{Outcome, PATH, SIMPLE, judged};
use crate::engine::answer::Newness;
const ROW: &str = "service-cycles-foreign-tables";
const ROOTS: &str =
    "[[service]]\nname='a'\nsql_root='db/one'\n[[service]]\nname='b'\nsql_root='db/two'\n";
const OWNER: &str = "db/one/1.sql";
const USER: &str = "db/two/query.sql";
const CREATE: &str = "CREATE TABLE sale.items (id int);";

#[test]
fn asynchronous_return_does_not_close_a_wait_cycle() {
    let now = format!("{SIMPLE}calls=[{{to='a'}}]\n");
    let later = now.replace("{to='a'}", "{to='a',asynchronous=true}");
    let outcome = judged(ROW, &[(PATH, &now)], Some(&[(PATH, SIMPLE)])).outcome;
    let Outcome::Found { rows, open, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(rows.len(), 2);
    assert_eq!(open, []);
    assert!(rows.iter().all(|(_, age)| *age == Newness::New));
    let clear = judged(ROW, &[(PATH, &later)], Some(&[(PATH, SIMPLE)])).outcome;
    assert!(matches!(clear, Outcome::Clear { .. }), "{clear:?}");
    let old = judged(ROW, &[(PATH, &now)], Some(&[(PATH, &now)])).outcome;
    assert!(
        matches!(&old,Outcome::Found{rows: prior,..} if prior.len()==2 && prior.iter().all(|(_,age)|*age==Newness::Old)),
        "{old:?}"
    );
}
fn tables(owner: &str, query: &str) -> Outcome {
    let base = [
        (PATH, ROOTS),
        (OWNER, owner),
        (USER, "CREATE TABLE other.items(id int);"),
    ];
    let sql = format!("CREATE TABLE other.items(id int);\n{query}");
    judged(
        ROW,
        &[(PATH, ROOTS), (OWNER, owner), (USER, &sql)],
        Some(&base),
    )
    .outcome
}
#[test]
fn same_table_name_in_another_schema_has_a_separate_owner() {
    let ok = tables(CREATE, "SELECT id FROM other.items;");
    assert!(matches!(ok, Outcome::Clear { .. }), "{ok:?}");
    for query in [
        "SELECT id FROM sale.items;",
        "UPDATE sale.items SET id=2;",
        "SELECT a.id FROM other.items a JOIN sale.items b ON b.id=a.id;",
    ] {
        let got = tables(CREATE, query);
        let Outcome::Found { rows, open, .. } = got else {
            panic!("{got:?}")
        };
        assert_eq!(open, []);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1, Newness::New);
        assert_eq!(rows[0].0.place.lines.unwrap().first, 2);
    }
}
#[test]
fn uncertain_or_competing_owners_stay_unknown() {
    for got in [
        tables(CREATE, "SELECT id FROM items;"),
        tables(
            "CREATE TABLE other.items(id int);",
            "SELECT id FROM other.items;",
        ),
        tables(
            "CREATE VIEW q AS SELECT id FROM sale.items;",
            "SELECT id FROM q;",
        ),
        tables(CREATE, "SELECT id FROM \"Sale\".items;"),
    ] {
        assert!(
            matches!(got, Outcome::Unknown { .. } | Outcome::NoneNew { .. }),
            "{got:?}"
        );
    }
}
#[test]
fn a_new_cycle_does_not_hide_a_separate_unread_table() {
    let before = ROOTS.replace("name='a'", "name='a'\ncalls=[{to='b'}]");
    let now = format!("{before}calls=[{{to='a'}}]\n");
    let left = [
        (PATH, before.as_str()),
        (OWNER, CREATE),
        (USER, "SELECT 1;"),
    ];
    let right = [
        (PATH, now.as_str()),
        (OWNER, CREATE),
        (USER, "SELECT * FROM absent;"),
    ];
    let got = judged(ROW, &right, Some(&left)).outcome;
    let Outcome::Found { rows, open, .. } = got else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 2);
    assert_eq!(open.len(), 1);
}
#[test]
fn an_unread_extension_cannot_clear_a_table_use() {
    let files = [
        (PATH, ROOTS),
        (OWNER, CREATE),
        ("db/two/query.SQL", "SELECT id FROM sale.items;"),
    ];
    let got = judged(ROW, &files, Some(&files)).outcome;
    assert!(
        matches!(got, Outcome::Unknown { .. } | Outcome::NoneNew { .. }),
        "{got:?}"
    );
}

#[test]
fn removing_a_root_cannot_clear_a_table_use() {
    let query = "SELECT id FROM sale.items;";
    let files = [(PATH, ROOTS), (OWNER, CREATE), (USER, query)];
    for settings in [ROOTS.replace("sql_root='db/two'", ""), SIMPLE.to_owned()] {
        let head = [(PATH, settings.as_str()), (OWNER, CREATE), (USER, query)];
        let got = judged(ROW, &head, Some(&files)).outcome;
        assert!(
            matches!(got, Outcome::Unknown { .. } | Outcome::NoneNew { .. }),
            "{got:?}"
        );
    }
}
#[test]
fn an_insert_into_a_schema_named_temp_keeps_its_target() {
    let got = tables(
        "CREATE TABLE temp.items(id int);",
        "INSERT INTO temp.items(id) VALUES (1);",
    );
    assert!(
        matches!(&got, Outcome::Found { rows, open, .. } if rows.len()==1 && open.is_empty()),
        "{got:?}"
    );
}

#[test]
fn inserting_a_local_selection_still_checks_the_target_table() {
    for name in ["temp", "temporary", "unlogged"] {
        let got = tables(
            &format!("CREATE TABLE {name}(id int);"),
            &format!("INSERT INTO {name}(id) SELECT id FROM other.items;"),
        );
        assert!(
            matches!(&got, Outcome::Found { rows, open, .. } if rows.len()==1 && open.is_empty()),
            "{got:?}"
        );
    }
}
