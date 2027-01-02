//! The example of section C.7 of the design.

use super::Declared;
use crate::fixture::Fixture;

const EXAMPLE: &str = r#"
[layers]
order = [["src/api/**"], ["src/core/**"], ["src/store/**"]]
[[critical]]
path = "src/core/price.rs"
function = "total"
[[service]]
name = "orders"
availability = 0.999
calls = [{ to = "stock", timeout_ms = 300, tries = 2, optional = true }]
[[table]]
name = "refund"
columns = { paid = [true, false], sent = [true, false] }
rows = [{ paid = true, sent = "*", then = "refund" }, { paid = false, sent = "*", then = "refuse" }]
[[states]]
name = "order"
type = "OrderState"
allowed = [["open", "paid"], ["paid", "sent"]]
[[data]]
field = "users.email"
purpose = "login"
keep_days = 30
sinks = ["mail"]
[[option]]
name = "new_cart"
values = ["on", "off"]
owner = "shop"
until = "2030-01-01"
[[limit]]
row = "query-time"
place = "orders.by_user"
value = 50
unit = "ms"
[[rule]]
name = "one owner"
store = "orders"
query = "select count(*) from orders where owner is null"
[[test_system]]
address = "http://127.0.0.1:8080"
[[allow]]
row = "new-copies"
place = "src/a.rs"
reason = "Two forms of one table."
until = "2030-01-01"
"#;

#[test]
fn the_example_is_read_in_full() {
    let declared: Declared = toml::from_str(EXAMPLE).unwrap();
    assert_eq!(declared.layers.order.len(), 3);
    assert_eq!(declared.services[0].calls[0].timeout_ms, Some(300));
    assert_eq!(declared.tables[0].rows[0]["then"].as_str(), Some("refund"));
    assert_eq!(
        declared.states[0].allowed[1],
        ("paid".into(), "sent".into())
    );
    assert_eq!(declared.allowed[0].row, "new-copies");
}

#[test]
fn an_unknown_key_is_an_error() {
    let error = |text: &str| toml::from_str::<Declared>(text).unwrap_err().to_string();
    assert!(error("[layer]\norder = []").contains("layer"));
    let extra = EXAMPLE.replace("optional = true", "optional = true, retry = 1");
    assert!(error(&extra).contains("retry"));
}

thread_local! {
    pub(super) static PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn unchanged_declarations_need_one_parse_and_a_new_edit_is_visible() {
    let fixture = Fixture::new("same_declarations");
    let limit = "[[limit]]\nrow='test-time'\nplace='*'\nunit='s'\nvalue=2\n";
    fixture.write(super::FILE, limit);
    fixture.git_init();
    let bases = [fixture.commit("chore: record a limit")];
    PARSES.set(0);
    let before = Declared::load(fixture.root(), &bases).unwrap();
    assert_eq!(before.limits.len(), 1);
    assert_eq!(PARSES.get(), 1);
    fixture.write(
        super::FILE,
        &format!("{limit}[[critical]]\npath='a.rs'\nfunction='work'\n"),
    );
    let after = Declared::load(fixture.root(), &bases).unwrap();
    assert_eq!(after.limits, before.limits);
    assert_eq!(after.criticals.len(), 1);
}

#[test]
fn a_broken_change_still_exposes_the_unmerged_base_declarations() {
    let fixture = Fixture::new("declarations_separate_errors");
    fixture.write(super::FILE, "[[critical]]\npath='a.rs'\nfunction='read'\n");
    fixture.git_init();
    let good = fixture.commit("chore: mark a function");
    fixture.write(super::FILE, "wrong_key=1\n");
    let (now, old) = Declared::load_pair(fixture.root(), &[good]);
    assert!(now.unwrap_err().to_string().contains("wrong_key"));
    assert_eq!(old.unwrap()[0].criticals[0].function, "read");
    let bad = fixture.commit("chore: record a mistake");
    fixture.write(super::FILE, "");
    let (merged, bases) = Declared::load_pair(fixture.root(), &[bad]);
    let problem = bases.unwrap_err().to_string();
    assert!(problem.contains("merge base"));
    assert_eq!(merged.unwrap_err().to_string(), problem);
}

#[test]
fn a_wildcard_from_any_base_covers_only_its_own_row() {
    let limit = |row: &str, place: &str| {
        format!("[[limit]]\nrow='{row}'\nplace='{place}'\nunit='s'\nvalue=2\n")
    };
    let base = |row: &str, place: &str| toml::from_str::<Declared>(&limit(row, place)).unwrap();
    let head: Declared =
        toml::from_str(&(limit("one", "x") + &limit("two", "x") + &limit("one", "z"))).unwrap();
    let got = head.beside(&[base("one", "y"), base("two", "*")]);
    let places: Vec<_> = got
        .limits
        .iter()
        .map(|l| (l.row.as_str(), l.place.as_str()))
        .collect();
    assert_eq!(
        places,
        [("one", "y"), ("two", "*"), ("one", "x"), ("one", "z")]
    );
}

/// The file at the merge base, and the file that the change writes.
fn counted(base: &str, change: &str) -> Declared {
    let name = std::thread::current().name().unwrap().replace("::", "_");
    let fixture = Fixture::new(&name);
    fixture.write(super::FILE, base);
    fixture.git_init();
    let commit = fixture.commit("chore: start");
    fixture.write(super::FILE, change);
    Declared::load(fixture.root(), &[commit]).unwrap()
}

#[test]
fn retention_requires_the_same_store_and_reason_in_every_revision() {
    let rule = "[[erasure_store]]\nname='invoices'\nretain='receipt'\n";
    let saved: Declared = toml::from_str(rule).unwrap();
    let must_delete: Declared = toml::from_str("[[erasure_store]]\nname='invoices'\n").unwrap();
    let other: Declared = toml::from_str(&rule.replace("receipt", "other")).unwrap();
    let merge = |bases: &[Declared]| saved.clone().beside(bases);
    assert_eq!(merge(std::slice::from_ref(&saved)), saved);
    assert_eq!(merge(&[saved.clone(), other]), must_delete);
    assert_eq!(merge(&[saved.clone(), Declared::default()]), must_delete);
    assert_eq!(merge(&[]), must_delete);
    assert_eq!(Declared::default().beside(&[saved]), must_delete);
}

#[test]
fn a_loosened_entry_of_the_change_does_not_count() {
    let valid = EXAMPLE.replace("query-time", "function-length");
    let loose = valid
        .replace("value = 50\nunit = \"ms\"", "value = 5000\nunit = \"s\"")
        .replace("timeout_ms = 300", "timeout_ms = 90000")
        .replace(
            "[\"paid\", \"sent\"]",
            "[\"paid\", \"sent\"], [\"open\", \"sent\"]",
        )
        .replace(", [\"src/store/**\"]", "")
        .replace("sinks = [\"mail\"]", "sinks = [\"mail\", \"ads\"]");
    let before: Declared = toml::from_str(&valid).unwrap();
    assert_ne!(toml::from_str::<Declared>(&loose).unwrap(), before);
    assert_eq!(counted(&valid, &loose), before);
    // Nor does taking all of it away.
    assert_eq!(counted(&valid, ""), before);
}

/// The limit for all places covers the one that the change names.
#[test]
fn an_exception_from_the_limit_for_all_places_waits_for_the_base() {
    let limit = |row: &str, place: &str, value: u8| {
        format!("[[limit]]\nrow = \"{row}\"\nplace = \"{place}\"\nunit = \"s\"\nvalue = {value}\n")
    };
    let all = limit("test-time", "*", 1);
    let change =
        all.clone() + &limit("test-time", "waits", 99) + &limit("generator-label-coverage", "a", 9);
    let own = counted(&all, &change).limits;
    let own: Vec<_> = own.iter().map(|one| (&*one.row, &*one.place)).collect();
    assert_eq!(own, [("test-time", "*"), ("generator-label-coverage", "a")]);
}

#[test]
fn a_new_entry_counts_at_once_but_frees_nothing() {
    let valid = EXAMPLE.replace("query-time", "function-length");
    let declared = counted("[[critical]]\npath = \"a.rs\"\nfunction = \"a\"\n", &valid);
    assert_eq!(declared.criticals.len(), 2);
    assert_eq!(declared.services.len(), 1);
    assert_eq!(declared.layers.order.len(), 3);
    assert_eq!(declared.test_systems, []);
    assert_eq!(declared.allowed, []);
}

#[test]
fn two_bases_count_both_and_free_only_together() {
    let base = |text: &str| toml::from_str::<Declared>(text).unwrap();
    let limit = |value: u32| {
        format!("[[limit]]\nrow = \"a\"\nplace = \"b\"\nvalue = {value}\nunit = \"ms\"\n")
    };
    let free = "[[test_system]]\naddress = \"http://127.0.0.1:1\"\n";
    let one = base(&(limit(5) + free));
    let two = base(&limit(9));
    let both = base(&limit(99)).beside(&[one.clone(), two]);
    let values: Vec<f64> = both.limits.iter().map(|entry| entry.value).collect();
    assert_eq!(values, [5.0, 9.0]);
    assert_eq!(both.test_systems, []);
    let same = Declared::default().beside(&[one.clone(), one]);
    assert_eq!((same.limits.len(), same.test_systems.len()), (1, 1));
}

#[test]
fn a_library_extends_one_job_without_replacing_a_known_package() {
    let path = std::path::Path::new("harness/declared.toml");
    let parse = |pkg: &str, job: &str| {
        Declared::parse(
            Some(&format!(
                "[[library]]\nlanguage='python'\npackage='{pkg}'\njob='{job}'\n"
            )),
            path,
        )
    };
    let base = parse("helper", "http").unwrap();
    parse("requests", "json").unwrap_err();
    parse("../client", "http").unwrap_err();
    parse("client", "").unwrap_err();
    let none = Declared::default();
    assert_eq!(base.clone().beside(std::slice::from_ref(&none)), none);
    assert_eq!(none.clone().beside(&[base.clone(), none.clone()]), none);
    assert_eq!(none.beside(&[base.clone(), base.clone()]), base);
}

#[test]
fn a_file_with_a_fault_is_an_error_at_both_places() {
    let fixture = Fixture::new("declared_faults");
    fixture.git_init();
    let empty = fixture.commit("chore: start");
    let load = |base: &str| Declared::load(fixture.root(), &[base.to_owned()]);
    assert_eq!(load(&empty).unwrap(), Declared::default());
    let allow = |row: &str, until: &str| {
        format!("[[allow]]\nrow = \"{row}\"\nplace = \"a\"\nreason = \"b\"\nuntil = \"{until}\"\n")
    };
    let limit = "[[limit]]\nrow = \"new-copies\"\nplace = \"a\"\nunit = \"b\"\nvalue = nan\n";
    for (text, part) in [
        ("[layer]\n".to_owned(), "unknown field `layer`"),
        (limit.to_owned(), "is no number"),
        (allow("new-copies", "2030-02-30"), "no date"),
        (allow("new-copies", "never"), "no date"),
        (allow("no-such-row", "2030-02-28"), "`no-such-row`"),
        (
            "[[service]]\nname = \"a\"\navailability = 99.9\n".to_owned(),
            "between 0 and 1",
        ),
    ] {
        fixture.write(super::FILE, &text);
        let error = load(&empty).unwrap_err().to_string();
        assert!(error.contains(part), "{error}");
        let base = fixture.commit("chore: a fault");
        fixture.write(super::FILE, "");
        let at_base = load(&base).unwrap_err().to_string();
        assert!(at_base.contains(part), "{at_base}");
        assert!(at_base.contains("at the merge base"), "{at_base}");
    }
}

#[test]
fn a_log_wrapper_names_both_a_file_and_a_function() {
    let text = "[[log_wrapper]]\npath='src/log.rs'\nfunction='record'\n";
    let expected = toml::from_str::<Declared>(text).unwrap();
    toml::from_str::<Declared>("[[log_wrapper]]\nfunction='record'").unwrap_err();
    let beside = counted(text, "");
    assert_eq!(beside, expected);
}
#[test]
fn a_ban_requires_a_qualified_name_and_a_known_kind() {
    for path in [
        "os.getcwd",
        "std::path::PathBuf",
        "@pkg/name.Client",
        "example.org/app/pkg.Do",
    ] {
        let text = format!("[[ban]]\nkind='call'\npath='{path}'");
        Declared::parse(Some(&text), std::path::Path::new("declared.toml")).unwrap();
    }
    for rule in [
        "[[ban]]\npath='os.getcwd'",
        "[[ban]]\nkind='type'",
        "[[ban]]\nkind='module'\npath='os.getcwd'",
    ] {
        assert!(toml::from_str::<Declared>(rule).is_err(), "{rule}");
    }
    for path in ["", "  ", "stray", "os.", "foo..bar", "::", "a::", "a b.c"] {
        let text = format!("[[ban]]\nkind='call'\npath='{path}'");
        assert!(
            Declared::parse(Some(&text), std::path::Path::new("declared.toml")).is_err(),
            "{text}"
        );
    }
}
#[test]
fn a_ban_at_either_base_still_applies_and_keeps_its_kind() {
    let read = |kind: &str| {
        toml::from_str::<Declared>(&format!("[[ban]]\npath='lib.Handle'\nkind='{kind}'")).unwrap()
    };
    let first = read("call");
    let second = read("type");
    let old = Declared::default().beside(&[first.clone(), second.clone()]);
    assert_ne!(old, first);
    assert_ne!(old, second);
    assert_eq!(first.clone().beside(&[first, second]), old);
}

#[test]
fn a_change_cannot_make_an_existing_temporary_switch_permanent() {
    let old = "[[option]]\nname='wide_page'\nuntil='2000-01-02'";
    let new = "[[option]]\nname='wide_page'\npermanent=true";
    let active = counted(old, new);
    assert_eq!(active.options[0].until.as_deref(), Some("2000-01-02"));
}

#[test]
fn the_base_keeps_its_choice_of_environment_file() {
    let old = "[[environment]]\nname='stage'\nfile='stage.example.json'";
    let own = "[[environment]]\nname='stage'\nfile='other.example.json'";
    let answer = counted(old, own);
    assert_eq!(answer, toml::from_str::<Declared>(old).unwrap());
}
#[test]
fn environment_examples_have_distinct_names_and_safe_paths() {
    let path = std::path::Path::new(super::FILE);
    let valid = "[[environment]]\nname='stage'\nfile='stage.example.json'\n";
    Declared::parse(Some(valid), path).unwrap();
    for file in [
        ".env",
        ".env.local",
        "data/production.json",
        "examples/.env",
        "../stage.example.json",
        "/tmp/x.example.yml",
    ] {
        let text = format!("[[environment]]\nname='stage'\nfile='{file}'");
        Declared::parse(Some(&text), path).unwrap_err();
    }
    for extra in [
        valid.replace("stage.example", "other.example"),
        valid.replace("'stage'", "'other'"),
    ] {
        Declared::parse(Some(&format!("{valid}{extra}")), path).unwrap_err();
    }
}

#[test]
fn a_new_outside_partner_waits_for_the_base() {
    let partner = "[[partner]]\nkind='topic'\nname='order.paid'\nside='read'";
    assert_eq!(counted("", partner), Declared::default());
    assert_eq!(
        counted(partner, ""),
        toml::from_str::<Declared>(partner).unwrap()
    );
}

#[test]
fn database_history_keeps_the_existing_migration_directory() {
    let read =
        |file: &str| super::Declared::parse(Some(file), std::path::Path::new("declared.toml"));
    let original =
        "[[database]]\nname='app'\ndialect='postgresql'\nversion=16\nmigrations='db/changes'\n";
    let moved = original.replace("db/changes", "new");
    let base = read(original).unwrap();
    let head = read(&moved).unwrap().beside(std::slice::from_ref(&base));
    assert_eq!(head.databases, base.databases);
    assert_eq!(head.databases[0].version, Some(16));
    read(&original.replace("version=16\n", "")).unwrap();
    for invalid in ["", "../db", "/schema", "db//files", "db/.", "a\\b"] {
        read(&original.replace("db/changes", invalid)).unwrap_err();
    }
    read(&format!("{original}{original}")).unwrap_err();
    read(&format!("{original}{}", original.replace("app", "copy"))).unwrap_err();
    read(&original.replace("version=16", "version=0")).unwrap_err();
}

#[test]
fn a_declared_message_has_a_distinct_local_history() {
    let config = "[[message]]\nname='item'\npath='item.avsc'\nlevel='full-transitive'\nretained=['v1.avsc']\nstored=true\n";
    let good: Declared = toml::from_str(config).unwrap();
    assert_eq!(good.fault().unwrap(), None);
    for bad in [
        config.repeat(2),
        config.replace("v1.avsc", "../item.avsc"),
        config.replace("v1.avsc", "item.avsc"),
        config.replace("item.avsc", "item.txt"),
        config.replace("v1.avsc", "v1.proto"),
        config.replace("full-transitive", "sometimes"),
    ] {
        assert!(
            toml::from_str::<Declared>(&bad).is_err()
                || toml::from_str::<Declared>(&bad)
                    .unwrap()
                    .fault()
                    .unwrap()
                    .is_some(),
            "{bad}"
        );
    }
}

#[test]
fn existing_total_comparisons_keep_their_queries_and_settle_interval() {
    let original = "[[store_total]]
name='paired'
fault='after_first'
settle_ms=2
left={store='orders',query='SELECT amount FROM entries'}
right={store='receipts',query='SELECT amount FROM entries'}";
    let base: Declared = toml::from_str(original).unwrap();
    let changed = original
        .replace("settle_ms=2", "settle_ms=9")
        .replace("SELECT amount", "SELECT 0");
    let head: Declared = toml::from_str(&changed).unwrap();
    assert_eq!(
        head.beside(std::slice::from_ref(&base)).store_totals,
        base.store_totals
    );
}
