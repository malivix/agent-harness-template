//! What a project may change, and what a change may not.

use super::*;
use crate::fixture::Fixture;

/// The level of a row for a project with these settings.
fn level(row: &str, settings: &MeasureSettings) -> Level {
    let catalog = Catalog::load().unwrap().of_project(settings, &[]);
    catalog.find(row).unwrap().level()
}

const LONG: &str = "[function-length]\nlevel = \"off\"\n";

fn read(text: &str) -> Result<BTreeMap<String, RowSetting>, String> {
    let catalog = Catalog::load().unwrap();
    parse(text, Path::new(FILE), &catalog).map_err(|error| error.to_string())
}

#[test]
fn a_wrong_entry_is_an_error() {
    for (text, part) in [
        ("[no-such-row]\nlevel = \"off\"", "`no-such-row`"),
        (
            "[function-length]\nleval = \"off\"",
            "unknown field `leval`",
        ),
        ("[function-length]\nlevel = \"strong\"", "above the one"),
        (
            "[function-length]\nlimit = { kind = \"fixed\", over = 9 }",
            "another kind",
        ),
        (
            "[function-length]\nlimit = { kind = \"percentile\", bad = \"above\", at = 200, least = 1 }",
            "below 100",
        ),
        (
            "[agent-instruction-length]\nlimit = { kind = \"fixed\", over = 50 }",
            "`max_lines` below `[agents]`",
        ),
        (
            "[new-secrets]\nlimit = { kind = \"new\" }",
            "takes no limit here, because",
        ),
        ("\"new copy\" = { level = \"off\" }", "missing field `over`"),
        ("[engine]\nthreads = 1", "`engine`"),
        ("a = [", "measures.toml:1"),
    ] {
        let error = read(text).unwrap_err();
        assert!(error.contains(part), "{text}: {error}");
    }
}

#[test]
fn an_old_name_sets_the_level_of_its_row() {
    let rows = read(
        "\"new copy\" = { level = \"medium\", over = 0 }\n\
         \"new type escape\" = { level = \"weak\", over = 0 }\n\
         \"escape in a test\" = { level = \"weak\", over = 0 }\n\
         [type-escapes]\nlevel = \"off\"\n",
    )
    .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows["new-copies"].level, Some(Level::Weak));
    assert_eq!(rows["type-escapes"].level, Some(Level::Off));
    let catalog = Catalog::load().unwrap();
    let older = include_str!("../../checks/change_view/measures.toml");
    let older: BTreeMap<String, OldRule> = toml::from_str(older).unwrap();
    for (name, row) in OLD_NAMES {
        let Some(row) = row.map(|row| catalog.find(row).unwrap()) else {
            continue;
        };
        // Without a word in the catalog a row starts weak.
        let kept = row.text.starts.unwrap_or(Level::Weak);
        assert_eq!(kept, older[*name].level, "{name}");
    }
}

#[test]
fn the_view_and_the_rows_know_the_same_old_names() {
    let known: BTreeMap<String, Value> =
        toml::from_str(include_str!("../../checks/change_view/measures.toml")).unwrap();
    let mut names: Vec<&str> = OLD_NAMES.iter().map(|(name, _)| *name).collect();
    names.sort_unstable();
    assert_eq!(known.keys().collect::<Vec<_>>(), names);
}

/// A change that turns a row off is still judged by it.
#[test]
fn a_change_cannot_loosen_its_own_rows() {
    let fixture = Fixture::new("measure_settings_base");
    fixture.write("README.md", "a\n");
    fixture.git_init();
    let without = fixture.commit("chore: start");
    fixture.write(FILE, LONG);
    let load = |bases: &[&String]| {
        let bases: Vec<String> = bases.iter().map(|&base| base.clone()).collect();
        super::load(fixture.root(), &bases)
    };
    assert!(load(&[&without]).unwrap().rows.is_empty());
    assert!(load(&[]).unwrap().rows.is_empty());
    let with = fixture.commit("chore: turn it off");
    let settings = load(&[&with]).unwrap();
    assert_eq!(level("function-length", &settings), Level::Off);
    // One of two bases does not say it.
    assert!(load(&[&with, &without]).unwrap().rows.is_empty());
    // A fault in the change is told before it reaches the base.
    fixture.write(FILE, "[no-such-row]\n");
    assert!(
        load(&[&with])
            .unwrap_err()
            .to_string()
            .contains("no-such-row")
    );
}

#[test]
fn a_setting_never_lifts_a_row_above_its_proof() {
    let set = |name: &str, to| {
        let setting = RowSetting {
            level: Some(to),
            ..RowSetting::default()
        };
        let rows = BTreeMap::from([(name.to_owned(), setting)]);
        level(name, &MeasureSettings { rows })
    };
    assert_eq!(set("new-dependency-cycle", Level::Strong), Level::Weak);
    assert_eq!(set("unsafe-code", Level::Medium), Level::Medium);
    assert_eq!(
        level("truck-factor", &MeasureSettings::default()),
        Level::Off
    );
    assert_eq!(set("truck-factor", Level::Weak), Level::Weak);
}

#[test]
fn the_catalog_of_a_project_has_its_limits_and_the_marks_count() {
    let rows = read(
        "[function-length]\nrun = \"ci\"\n\
         limit = { kind = \"percentile\", bad = \"above\", at = 90, least = 200, grown = true }\n",
    )
    .unwrap();
    let plain = Catalog::load().unwrap();
    let own = plain.of_project(&MeasureSettings { rows: rows.clone() }, &[]);
    let row = own.find("function-length").unwrap();
    assert_eq!(row.text.run, crate::measures::RunWhen::Ci);
    assert_eq!(
        row.text.limit,
        rows["function-length"].limit.clone().unwrap()
    );
    assert_eq!(
        row.text.threshold,
        "among the worst 10 % of at least 200 values, and grown (harness/measures.toml)"
    );
}

#[test]
fn a_mark_lowers_the_level_that_the_settings_left() {
    use crate::ledger::verdicts::{FindingKey, Mark, Marker, Verdict};
    let marks = |row: &str| -> Vec<Mark> {
        let mark = |key: usize| Mark {
            row: row.to_owned(),
            key: FindingKey(key.to_string()),
            tree: "t".to_owned(),
            by: Marker::Owner,
            verdict: Verdict::Useless,
            session: None,
            at: 1,
        };
        (0..20).map(mark).collect()
    };
    let level = |marked: &str| {
        let none = MeasureSettings::default();
        let catalog = Catalog::load().unwrap().of_project(&none, &marks(marked));
        catalog.find("unsafe-code").unwrap().level()
    };
    assert_eq!(
        level("another"),
        Catalog::load()
            .unwrap()
            .find("unsafe-code")
            .unwrap()
            .level()
    );
    assert!(level("another") >= Level::Medium);
    let medium = MeasureSettings {
        rows: read("[unsafe-code]\nlevel = \"medium\"\n").unwrap(),
    };
    let own = Catalog::load()
        .unwrap()
        .of_project(&medium, &marks("unsafe-code"));
    assert_eq!(own.find("unsafe-code").unwrap().level(), Level::Weak);
}
