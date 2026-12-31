//! Test both sides of each name, including close matches in unrelated namespaces.
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::shape::tests::judged;
const ROW: &str = "half-wired-names";
const SEND: (&str, &str) = ("app.py", "def send():\n    bus.publish('order.paid', {})");
const PEER: (&str, &str) = ("client.ts", "bus.subscribe('order.paid', handle);");
const DECLARED: (&str, &str) = (
    "harness/declared.toml",
    "[[partner]]\nkind='topic'\nname='order.paid'\nside='read'",
);
type File<'a> = (&'a str, &'a str);
fn run(files: &[File<'_>]) -> Outcome {
    judged(ROW, files, Some(&[])).outcome
}
fn missing(answer: Outcome, path: &str, line: u32, key: &str) {
    let Outcome::Found { open, rows, .. } = answer else {
        panic!("{answer:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let [(hit, Newness::New)] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(hit.place.path.as_deref(), Some(std::path::Path::new(path)));
    assert_eq!(hit.place.lines.unwrap().first, line);
    assert!(hit.text.contains(key), "{hit:?}");
    assert!(!hit.text.contains("sample-data"), "{hit:?}");
}
fn quiet(out: &Outcome) {
    assert!(matches!(out, Outcome::Clear { .. }), "{out:?}");
}
#[test]
fn one_name_can_cross_two_languages() {
    missing(run(&[SEND]), "app.py", 2, "order.paid");
    missing(run(&[PEER]), "client.ts", 1, "order.paid");
    quiet(&run(&[SEND, PEER]));
}
#[test]
fn an_outside_consumer_has_to_be_declared_before_the_change() {
    missing(run(&[SEND, DECLARED]), "app.py", 2, "order.paid");
    quiet(&judged(ROW, &[SEND, DECLARED], Some(&[DECLARED])).outcome);
    missing(
        judged(ROW, &[PEER, DECLARED], Some(&[DECLARED])).outcome,
        "client.ts",
        1,
        "order.paid",
    );
}
#[test]
fn losing_a_peer_is_new() {
    missing(
        judged(ROW, &[SEND], Some(&[PEER, SEND])).outcome,
        "app.py",
        2,
        "order.paid",
    );
}
#[test]
fn another_producer_is_not_a_new_name() {
    let out = judged(
        ROW,
        &[SEND, ("other.py", "bus.publish('order.paid', data)")],
        Some(&[SEND]),
    )
    .outcome;
    assert!(
        matches!(&out,Outcome::Found{rows,..} if matches!(rows.as_slice(),[(_,Newness::Old)])),
        "{out:?}"
    );
}
#[test]
fn the_first_producer_represents_repeated_uses() {
    missing(
        run(&[(
            "send.rs",
            "pub fn send(){\n bus.publish(\"order.paid\", a);\n bus.publish(\"order.paid\", b);\n}",
        )]),
        "send.rs",
        2,
        "order.paid",
    );
}
#[test]
fn go_uses_both_ends_of_a_cache() {
    let get = ("get.go", "package app\nfunc read(){cache.Get(\"nav\")}");
    missing(run(&[get]), "get.go", 2, "nav");
    quiet(&run(&[
        get,
        (
            "set.go",
            "package app\nfunc save(){cache.Set(\"nav\", data)}",
        ),
    ]));
}
#[test]
fn do_not_mix_events_and_topics() {
    let out = run(&[SEND, ("view.ts", "events.on('order.paid', render);")]);
    let Outcome::Found { rows, .. } = out else {
        panic!("{out:?}")
    };
    assert_eq!(rows.len(), 2);
}
#[test]
fn no_payload_or_test_code_can_pair_an_event() {
    let send = ("api.ts", "events.emit('paint', 'sample-data');");
    missing(
        run(&[send, ("view.test.ts", "events.on('paint', draw);")]),
        "api.ts",
        1,
        "paint",
    );
    quiet(&run(&[send, ("view.ts", "events.on('paint', draw);")]));
}
#[test]
fn permissions_have_grants_and_checks() {
    let check = ("read.py", "def route():return has_permission('page.read')");
    missing(run(&[check]), "read.py", 1, "page.read");
    quiet(&run(&[
        check,
        ("grant.py", "grant_permission('page.read')"),
    ]));
}
#[test]
fn routes_need_a_caller() {
    let route = ("app.py", "@app.get('/page')\ndef page():return {}");
    missing(run(&[route]), "app.py", 1, "/page");
    quiet(&run(&[
        route,
        ("api.ts", "export const load = () => fetch('/page');"),
    ]));
}
#[test]
fn translation_keys_cross_files() {
    let text = ("page.ts", "export const name = i18n.t('page.title');");
    missing(run(&[text]), "page.ts", 1, "page.title");
    quiet(&run(&[
        text,
        ("locales/en.json", r#"{"page":{"title":"sample-data"}}"#),
    ]));
}
#[test]
fn setting_examples_supply_a_read() {
    let read = ("read.py", "import os\nsize = os.environ['PAGE_SIZE']");
    missing(run(&[read]), "read.py", 2, "PAGE_SIZE");
    quiet(&run(&[read, (".env.example", "PAGE_SIZE=1")]));
}
#[test]
fn assignments_supply_setting_reads() {
    quiet(&run(&[(
        "app.py",
        "import os\nos.environ['PAGE_SIZE']='sample-data'\nprint(os.getenv('PAGE_SIZE'))",
    )]));
}
#[test]
fn a_flag_can_be_supplied_by_a_declaration() {
    let read = ("app.py", "if flags.enabled('wide_page'): run()");
    missing(run(&[read]), "app.py", 1, "wide_page");
    quiet(&run(&[
        read,
        (
            "harness/declared.toml",
            "[[option]]\nname='wide_page'\nvalues=['on','off']",
        ),
    ]));
}
#[test]
fn a_written_column_needs_a_reader() {
    let write = (
        "save.sql",
        "INSERT INTO pages (id, title) VALUES (1,'sample-data');",
    );
    let read = ("app.py", "db.execute('SELECT id FROM pages')");
    missing(run(&[read, write]), "save.sql", 1, "pages.title");
    quiet(&run(&[write, ("load.sql", "SELECT id,title FROM pages;")]));
}
#[test]
fn a_sql_table_cannot_cover_a_topic() {
    let out = run(&[
        ("app.py", "bus.publish('pages', 1)"),
        ("count.sql", "SELECT count(*) FROM pages;"),
    ]);
    let Outcome::Found { rows, .. } = out else {
        panic!("{out:?}")
    };
    assert_eq!(rows.len(), 2);
}
#[test]
fn doubtful_subscriber_and_built_query_leave_gaps() {
    for body in [
        "bus.subscribe(prefix + name, handle)",
        "db.execute('SELECT * FROM ' + name)",
    ] {
        let out = run(&[("app.py", body)]);
        assert!(
            matches!(&out,Outcome::Unknown{why,..} if why.contains(&Reason::UnknownForm)),
            "{out:?}"
        );
    }
}
#[test]
fn a_dynamic_subscriber_could_be_the_missing_reader() {
    let out = run(&[SEND, ("read.py", "bus.subscribe(name, handler)")]);
    assert!(matches!(&out, Outcome::Unknown { .. }), "{out:?}");
}
#[test]
fn another_objects_getter_is_not_a_cache_read() {
    missing(
        run(&[(
            "api.ts",
            "cache.set('nav', data);\nconst title = fields.get('nav');",
        )]),
        "api.ts",
        1,
        "nav",
    );
}
#[test]
fn no_merge_base_leaves_newness_unknown() {
    let out = judged(ROW, &[SEND], None).outcome;
    assert!(
        matches!(&out,Outcome::Unknown{why,..} if why.contains(&Reason::NoMergeBase)),
        "{out:?}"
    );
}

#[test]
fn a_new_flag_definition_should_point_at_its_name() {
    let d = (
        "harness/declared.toml",
        "# switches\n[[option]]\nname='wide_page'\nvalues=['on','off']",
    );
    missing(
        run(&[d, ("app.py", "def route():return 1")]),
        "harness/declared.toml",
        3,
        "wide_page",
    );
}
#[test]
fn multivalued_settings_are_not_switches() {
    let d = (
        "harness/declared.toml",
        "[[option]]\nname='layout'\nvalues=['portrait','landscape','square']",
    );
    quiet(&run(&[d, SEND, PEER]));
}
#[test]
fn a_deployment_can_supply_the_environment() {
    let config = (
        "deploy.yaml",
        "spec:\n  containers:\n    - env:\n        - name: PAGE_SIZE\n          value: 'sample-data'",
    );
    quiet(&run(&[
        config,
        ("app.py", "import os\nprint(os.getenv('PAGE_SIZE'))"),
    ]));
}
#[test]
fn a_provisioned_topic_can_have_a_local_reader() {
    let resource = (
        "broker.tf",
        "resource \"kafka_topic\" \"sale\" {\n name = \"order.paid\"\n}",
    );
    quiet(&run(&[resource, PEER]));
}
#[test]
fn a_format_gap_must_not_erase_a_known_unrelated_problem() {
    let out = run(&[SEND, ("query.py", "db.execute(sql)")]);
    assert!(
        matches!(&out,Outcome::Found{rows,open,..} if matches!(rows.as_slice(),[(_,Newness::New)])&&!open.is_empty()),
        "{out:?}"
    );
}
#[test]
fn an_interface_method_is_not_a_call_with_a_dynamic_name() {
    for contract in [
        (
            "client.ts",
            "interface Stream { subscribe(key: string): void; }",
        ),
        (
            "feed.go",
            "package events\ntype Stream interface { Subscribe(key string) }",
        ),
    ] {
        missing(run(&[SEND, contract]), "app.py", 2, "order.paid");
    }
}
#[test]
fn an_injected_settings_object_can_supply_both_ends() {
    let getter = ("api.py", "def read(settings):return settings.get('LIMIT')");
    missing(run(&[getter]), "api.py", 1, "LIMIT");
    quiet(&run(&[
        getter,
        (
            "store.ts",
            "export function write(config: Config){config.set('LIMIT', 5);}",
        ),
    ]));
}
