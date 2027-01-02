//! What reaches the screen and the page, on outcomes made by hand.

use std::path::Path;
use std::sync::Arc;

use super::{Finished, Line, Results, finish, made_worse, write_profile};
use crate::engine::answer::{
    Amount, BaseValue, Bound, Finding, Gap, LineRange, Newness, Origin, Outcome, Place, Reason,
    Sides, Value,
};
use crate::fixture::Fixture;
use crate::measures::{Catalog, Crossing, Judged, Level};

fn results<'a>(judged: &'a [Judged], catalog: &'a Catalog) -> Results<'a> {
    Results {
        judged,
        catalog,
        unread: &[],
        aside: &[],
        fault: None,
    }
}

/// What the end of a run gets, with the profile written.
fn end_of(rows: &[Judged], catalog: &Catalog) -> Finished {
    let test = std::thread::current();
    let test = test.name().unwrap().replace("::", "_");
    let fixture = Fixture::new(&format!("{test}_lines"));
    let done = finish(Some(results(rows, catalog)), fixture.root(), Some(&[]));
    assert_eq!(done.profile, Some(fixture.root().join("profile.md")));
    assert_eq!(done.faults, [""; 0]);
    done
}

/// Each finding with its level.
fn lines(done: &Finished) -> Vec<String> {
    done.found.iter().map(Line::show).collect()
}

fn path(text: &str) -> Arc<Path> {
    Arc::from(Path::new(text))
}

fn place(file: &str, line: u32) -> Place {
    Place::lines(&path(file), LineRange::one(line))
}

fn judged(catalog: &Catalog, row: &str, level: Level, outcome: Outcome) -> Judged {
    let row = catalog.find(row).unwrap();
    let count = match &outcome {
        Outcome::Found { rows, .. } => rows.len(),
        Outcome::Clear { .. }
        | Outcome::Unchanged { .. }
        | Outcome::NoneNew { .. }
        | Outcome::Unknown { .. }
        | Outcome::NotHere => 0,
    };
    Judged {
        row: row.id,
        level,
        outcome,
        crossings: vec![Crossing::Beyond; count],
        test_only: Vec::new(),
        declared_breaks: Vec::new(),
        covered_by_default: Vec::new(),
        startup: None,
        library_choices: vec![],
        test_runs: crate::measures::TestRuns::new(),
    }
}

fn found(rows: Vec<(Finding, Newness)>) -> Outcome {
    Outcome::Found {
        rows,
        bound: Bound::Exact,
        open: Vec::new(),
        origin: Origin::Fresh,
    }
}

fn unknown(why: &[Reason], open: Vec<Gap>) -> Outcome {
    Outcome::Unknown {
        why: why.to_vec(),
        open,
        origin: Origin::Fresh,
    }
}

fn cycle(at: u32) -> Finding {
    Finding::new(place("src/price.rs", at), "price -> rates -> price")
}

fn grown(file: &str, now: u64, before: u64) -> (Finding, Newness) {
    let finding = Finding {
        sides: Sides {
            head: Value::count(now),
            bases: vec![BaseValue::same(Value::count(before))],
        },
        ..Finding::new(place(file, 7).named("total"), "")
    };
    (finding, Newness::NotAsked)
}

#[test]
fn a_new_finding_says_what_why_where_and_what_to_do() {
    let catalog = Catalog::load().unwrap();
    let new = found(vec![(cycle(4), Newness::New)]);
    let one = judged(&catalog, "new-dependency-cycle", Level::Medium, new);
    let done = end_of(&[one], &catalog);
    assert_eq!(done.worse, 1);
    assert_eq!(
        lines(&done),
        [
            "medium New dependency cycle: price -> rates -> price at src/price.rs:4 (limit: 0 new \
             edges; old cycles may only shrink)"
        ]
    );
}

#[test]
fn what_was_there_before_is_silent_and_a_doubt_is_not() {
    let catalog = Catalog::load().unwrap();
    let end = |newness| {
        let outcome = found(vec![(cycle(4), newness)]);
        let one = judged(&catalog, "new-dependency-cycle", Level::Strong, outcome);
        end_of(&[one], &catalog)
    };
    assert_eq!(end(Newness::Old).found, []);
    let gap = Gap::file(&path("src/old.rs"), Reason::TooLarge);
    let open = end(Newness::NotKnown(gap));
    assert_eq!(open.worse, 0);
    assert_eq!(
        lines(&open),
        [
            "strong New dependency cycle: price -> rates -> price at src/price.rs:4 (not known if \
             new)"
        ]
    );

    let gaps = vec![Gap::file(&path("src/big.rs"), Reason::TooLarge)];
    let rows = [
        judged(
            &catalog,
            "new-dependency-cycle",
            Level::Strong,
            unknown(&[Reason::TooLarge], gaps),
        ),
        // Nobody declared anything. That is no doubt about the change.
        judged(
            &catalog,
            "decision-table-complete",
            Level::Strong,
            unknown(&[Reason::NothingDeclared], Vec::new()),
        ),
    ];
    assert_eq!(
        end_of(&rows, &catalog).doubt.unwrap(),
        "1 quality measure has no answer: New dependency cycle; 1 file was not read in full: \
         src/big.rs (too large)"
    );
}

/// A value of the whole project without a base can be old.
#[test]
fn a_fault_of_the_whole_project_without_a_base_is_a_doubt() {
    let catalog = Catalog::load().unwrap();
    let finding = Finding::new(Place::project(), "no case for paid = false");
    let one = found(vec![(finding, Newness::NotAsked)]);
    let one = judged(&catalog, "decision-table-complete", Level::Strong, one);
    let done = end_of(&[one], &catalog);
    let lines = lines(&done);
    assert_eq!((done.worse, lines.len()), (0, 1), "{lines:#?}");
    assert!(lines[0].ends_with("no case for paid = false (not known if new)"));
}

#[test]
fn weak_rows_are_counted_and_rows_at_one_place_share_theirs() {
    let catalog = Catalog::load().unwrap();
    let rows = [
        judged(
            &catalog,
            "nesting-depth",
            Level::Weak,
            found(vec![grown("a.rs", 90, 80), grown("b.rs", 90, 95)]),
        ),
        judged(
            &catalog,
            "new-dependency-cycle",
            Level::Medium,
            found(vec![
                (cycle(4), Newness::New),
                (Finding::new(place("src/price.rs", 4), "b"), Newness::New),
            ]),
        ),
        judged(
            &catalog,
            "suppressed-warnings",
            Level::Strong,
            found(vec![(
                Finding::new(place("src/price.rs", 4), "x"),
                Newness::New,
            )]),
        ),
    ];
    let done = end_of(&rows, &catalog);
    let lines = lines(&done);
    assert_eq!(lines.len(), 2, "{lines:#?}");
    assert!(lines[0].starts_with("strong New dependency cycle: "));
    assert!(
        lines[0].contains("; also Suppressed warnings"),
        "{lines:#?}"
    );
    assert!(lines[1].starts_with("medium New dependency cycle: b"));
    assert_eq!(done.weak, 1);
}

/// The reader needs the action more than the end of a long name.
#[test]
fn a_long_finding_keeps_its_hint_on_the_screen() {
    let line = |text: String| Line {
        level: Level::Medium,
        row: "a".to_owned(),
        text,
        source: None,
        hint: " (reason: `Test-change: <why>` in a commit)".to_owned(),
    };
    let long = line("long ".repeat(80));
    assert_eq!(long.fact().chars().count(), 200);
    assert!(long.fact().ends_with(&format!(" ...{}", long.hint)));
    assert!(long.show().contains(&long.text), "the log has all of it");
    let short = line("short".to_owned());
    assert_eq!(short.fact(), format!("short{}", short.hint));
}

fn many(catalog: &Catalog) -> Vec<Judged> {
    let gaps = || {
        let path = |at| path(&format!("src/unread{at}.rs"));
        (0..40)
            .map(|at| Gap::file(&path(at), Reason::TooDeep))
            .collect::<Vec<_>>()
    };
    let one = |(at, row): (usize, &crate::measures::Row)| {
        let finding = |line| {
            let finding = Finding::new(place(&format!("src/a{at}.rs"), line), "a | b\n<c>");
            (finding, Newness::New)
        };
        let outcome = match at % 7 {
            0 => unknown(&[Reason::TooDeep, Reason::NoMergeBase], gaps()),
            1 => unknown(&[Reason::NothingDeclared], Vec::new()),
            2 => Outcome::NotHere,
            _ => found((0..9).map(finding).collect()),
        };
        let level = [Level::Weak, Level::Medium, Level::Strong][at % 3];
        judged(catalog, row.id.0, level, outcome)
    };
    catalog.rows().iter().enumerate().map(one).collect()
}

#[test]
fn the_log_has_every_finding_and_the_page_two_hundred_lines() {
    let catalog = Catalog::load().unwrap();
    let fixture = Fixture::new("profile_most");
    let older = |at| Line {
        level: Level::Medium,
        row: format!("old {at}"),
        text: format!("old {at}: a.rs"),
        source: None,
        hint: String::new(),
    };
    let view: Vec<Line> = (0..6).map(older).collect();
    let rows = many(&catalog);
    let done = finish(Some(results(&rows, &catalog)), fixture.root(), Some(&view));
    assert!(lines(&done).iter().all(|line| line.chars().count() <= 260));
    assert!(done.doubt.unwrap().chars().count() <= 260);
    let page = std::fs::read_to_string(fixture.root().join("profile.md")).unwrap();
    let count = page.lines().count();
    assert!((130..=200).contains(&count), "{count}");
    assert!(!page.contains("<c>") && !page.contains("a | b"));
    let log = std::fs::read_to_string(fixture.root().join("change-view.log")).unwrap();
    assert!(log.contains("old 5: a.rs") && log.lines().count() > 100);
    assert_eq!(log.lines().count(), done.found.len());
}

/// The older check and the row can see one thing. Only one of them says it.
#[test]
fn a_row_with_an_answer_speaks_for_the_older_check() {
    let catalog = Catalog::load().unwrap();
    let fixture = Fixture::new("profile_older");
    let view = ["new-copies", "escape in a test"].map(|row| Line {
        level: Level::Medium,
        row: row.to_owned(),
        text: format!("old {row}"),
        source: None,
        hint: String::new(),
    });
    let shown = |level, outcome| {
        let rows = [judged(&catalog, "new-copies", level, outcome)];
        let done = finish(Some(results(&rows, &catalog)), fixture.root(), Some(&view));
        lines(&done)
            .into_iter()
            .filter(|line| line.contains(" old "))
            .collect::<Vec<_>>()
    };
    let clear = Outcome::Clear {
        examined: 3,
        origin: Origin::Fresh,
    };
    let new = found(vec![(cycle(4), Newness::New)]);
    let other = "medium old escape in a test";
    assert_eq!(shown(Level::Medium, clear.clone()), [other]);
    assert_eq!(shown(Level::Medium, new.clone()), [other]);
    // A weak row is only counted, so the older line is the only one that says what and where.
    let both = [other, "weak   old new-copies"];
    assert_eq!(shown(Level::Weak, clear), both);
    assert_eq!(shown(Level::Weak, new), both);
    // Without an answer the older check goes on, at the level that the project gave the row.
    let waits = || unknown(&[Reason::NotBuilt], Vec::new());
    assert_eq!(
        shown(Level::Medium, waits()),
        ["medium old new-copies", other]
    );
    assert_eq!(shown(Level::Weak, waits()), both);
    assert_eq!(shown(Level::Weak, Outcome::NotHere), both);
    // What the older check found may be what this row could not judge.
    let none_new = Outcome::NoneNew {
        examined: 3,
        open: vec![Gap::whole(Reason::PartUnread)],
        origin: Origin::Fresh,
    };
    assert_eq!(
        shown(Level::Medium, none_new),
        ["medium old new-copies", other]
    );
    // No row was judged at all.
    let done = finish(None, fixture.root(), Some(&view));
    assert_eq!((done.found.len(), done.worse), (2, 2), "{done:?}");
}

/// A row says nothing about a file in a language that it does not read, also when it is clear.
#[test]
fn a_clear_row_leaves_the_finding_in_a_file_that_it_does_not_read() {
    let catalog = Catalog::load().unwrap();
    let fixture = Fixture::new("profile_other_language");
    let view = ["src/P.vue", "src/a.ts"].map(|file| Line {
        level: Level::Medium,
        row: "suppressed-warnings".to_owned(),
        text: format!("blanket suppression: {file}:3"),
        source: Some(file.into()),
        hint: String::new(),
    });
    let clear = Outcome::Clear {
        examined: 3,
        origin: Origin::Fresh,
    };
    for outcome in [clear, found(vec![(cycle(4), Newness::New)])] {
        let row = judged(&catalog, "suppressed-warnings", Level::Medium, outcome);
        let done = finish(Some(results(&[row], &catalog)), fixture.root(), Some(&view));
        let lines = lines(&done);
        let has = |part: &str| lines.iter().any(|line| line.contains(part));
        assert!(has("medium blanket suppression: src/P.vue:3"), "{lines:?}");
        assert!(!has("src/a.ts"), "{lines:?}");
    }
}

/// No row reports something in a file that a tool wrote, so a clear one says nothing about it.
#[test]
fn a_clear_row_leaves_the_finding_in_a_file_that_it_left_out() {
    let catalog = Catalog::load().unwrap();
    let fixture = Fixture::new("profile_left_out");
    let view = ["vendor/a.ts", "src/a.ts"].map(|file| Line {
        level: Level::Medium,
        row: "suppressed-warnings".to_owned(),
        text: format!("blanket suppression: {file}:3"),
        source: Some(file.into()),
        hint: String::new(),
    });
    let clear = Outcome::Clear {
        examined: 3,
        origin: Origin::Fresh,
    };
    let row = [judged(
        &catalog,
        "suppressed-warnings",
        Level::Medium,
        clear,
    )];
    let results = Results {
        aside: &[path("vendor/a.ts")],
        ..results(&row, &catalog)
    };
    let lines = lines(&finish(Some(results), fixture.root(), Some(&view)));
    let has = |part: &str| lines.iter().any(|line| line.contains(part));
    assert!(
        has("medium blanket suppression: vendor/a.ts:3"),
        "{lines:?}"
    );
    assert!(!has("src/a.ts"), "{lines:?}");
}

/// A step that only reports and the row can name one fault. What only the step says stays.
#[test]
fn a_row_and_a_step_with_the_same_words_are_one_line() {
    let catalog = Catalog::load().unwrap();
    let fixture = Fixture::new("profile_one_line");
    let line = |text: &str| Line {
        level: Level::Weak,
        row: "agents-md".to_owned(),
        text: text.to_owned(),
        source: None,
        hint: String::new(),
    };
    let view = [
        line("AGENTS.md 174 lines, over the limit of 100"),
        line("AGENTS.md no `## Safety` section"),
    ];
    let whole = Place {
        path: Some(path("AGENTS.md")),
        ..Place::project()
    };
    for newness in [Newness::New, Newness::Old] {
        let finding = Finding::new(whole.clone(), "174 lines, over the limit of 100");
        let outcome = found(vec![(finding, newness.clone())]);
        let row = judged(&catalog, "agent-instruction-length", Level::Medium, outcome);
        let done = finish(
            Some(results(std::slice::from_ref(&row), &catalog)),
            fixture.root(),
            Some(&view),
        );
        let lines = lines(&done);
        let count = |part: &str| lines.iter().filter(|one| one.contains(part)).count();
        assert_eq!(count("174 lines"), usize::from(newness == Newness::New));
        assert_eq!(count("no `## Safety`"), 1, "{lines:#?}");
        // A weak row shows no line of its own, so the line of the step stays.
        let row = Judged {
            level: Level::Weak,
            ..row
        };
        let weak = finish(Some(results(&[row], &catalog)), fixture.root(), Some(&view));
        let said = weak
            .found
            .iter()
            .filter(|one| one.text.contains("174 lines"));
        assert_eq!(said.count(), 1);
    }
}

/// What limits all rows is named in each run, on the screen and on the page.
#[test]
fn a_fault_of_the_settings_and_an_unread_file_are_named() {
    let catalog = Catalog::load().unwrap();
    let fixture = Fixture::new("profile_limits");
    let unread = [Gap::file(&path("src/latin.py"), Reason::NotText)];
    let limited = Results {
        unread: &unread,
        fault: Some("harness/measures.toml: no measure has the name `x`\nmore"),
        ..results(&[], &catalog)
    };
    let page = || std::fs::read_to_string(fixture.root().join("profile.md")).unwrap();
    for view in [None, Some(&[][..])] {
        let done = finish(Some(limited), fixture.root(), view);
        assert_eq!(
            done.doubt.unwrap(),
            "1 file was not read in full: src/latin.py (not readable as text)"
        );
        let fault = "The settings of the measures do not count: harness/measures.toml: no measure \
                     has the name `x`";
        assert_eq!(done.faults, [fault]);
        assert!(page().contains(fault));
        assert!(page().contains("- src/latin.py: not readable as text"));
    }
}

/// Without a base the reader gets the findings and not only their number.
#[test]
fn findings_that_can_be_old_come_after_those_that_are_new() {
    let catalog = Catalog::load().unwrap();
    let gap = || Gap::whole(Reason::NoBaseReport);
    let old = |line| (cycle(line), Newness::NotKnown(gap()));
    let rows = [
        judged(
            &catalog,
            "new-dependency-cycle",
            Level::Strong,
            found(vec![old(4), old(5)]),
        ),
        judged(
            &catalog,
            "suppressed-warnings",
            Level::Medium,
            found(vec![(cycle(9), Newness::New)]),
        ),
    ];
    let done = end_of(&rows, &catalog);
    let lines = lines(&done);
    assert_eq!((done.worse, lines.len()), (1, 3), "{lines:#?}");
    assert!(lines[0].starts_with("medium Suppressed warnings"));
    assert!(lines[1].contains(":4 (not known if new)"), "{lines:#?}");
    assert_eq!(made_worse(results(&rows, &catalog)), 1);
    let fixture = Fixture::new("profile_open");
    write_profile(results(&rows, &catalog), fixture.root()).unwrap();
    let page = std::fs::read_to_string(fixture.root().join("profile.md")).unwrap();
    let (_, open) = page.split_once("## Found, and nobody knows").unwrap();
    assert!(open.contains("lines 4, 5: "), "{open}");
}

/// A failed step hides the findings, and both files are there all the same.
#[test]
fn both_files_are_written_after_a_failed_step() {
    let catalog = Catalog::load().unwrap();
    let fixture = Fixture::new("profile_failed");
    let new = found(vec![(cycle(4), Newness::New)]);
    let rows = [judged(&catalog, "new-dependency-cycle", Level::Strong, new)];
    let done = finish(Some(results(&rows, &catalog)), fixture.root(), None);
    assert_eq!(done.found, []);
    assert!(done.profile.unwrap().ends_with("profile.md"));
    let json = std::fs::read_to_string(fixture.root().join("profile.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    let row = &json["rows"][0];
    assert_eq!(row["found"][0]["worse"], "yes");
    assert_eq!(row["found"][0]["path"], "src/price.rs");
    assert_eq!(row["found"][0]["key"].as_str().unwrap().len(), 64);
    assert!(row["trust"].as_str().unwrap().len() > 10);
    assert_eq!(json["not_built"].as_array().unwrap().len(), 57);
    // Without a folder nothing is lost in silence.
    let gone = finish(
        Some(results(&rows, &catalog)),
        &fixture.root().join("gone"),
        None,
    );
    assert_eq!(gone.profile, None);
    assert!(gone.faults[0].starts_with("the profile is not written: "));
}

type Sample = (&'static str, Level, Outcome);

fn sample_findings() -> Vec<Sample> {
    let share = |part| Value::exact(Amount::Share { part, whole: 4_200 });
    let copied = Finding {
        sides: Sides {
            head: share(168),
            bases: vec![BaseValue::same(share(126))],
        },
        ..Finding::new(Place::project(), "")
    };
    let mark = Finding::new(place("src/stock.py", 31), "`noqa` without a rule");
    let old = Finding::new(place("web/cart.ts", 8), "`any`");
    let long = vec![grown("src/price.rs", 96, 71), grown("src/rates.rs", 12, 14)];
    let new = |finding| found(vec![(finding, Newness::New)]);
    let known = found(vec![(old, Newness::Old)]);
    let copied = found(vec![(copied, Newness::NotAsked)]);
    vec![
        ("new-dependency-cycle", Level::Medium, new(cycle(4))),
        ("suppressed-warnings", Level::Medium, new(mark)),
        ("function-length", Level::Weak, found(long)),
        ("prime-path-coverage", Level::Weak, copied),
        ("type-escapes", Level::Weak, known),
    ]
}

fn sample_others() -> Vec<Sample> {
    let origin = Origin::Fresh;
    let clear = Outcome::Clear {
        examined: 312,
        origin,
    };
    let equal = Outcome::Unchanged { others: 48, origin };
    let big = vec![Gap::file(&path("web/bundle.ts"), Reason::TooLarge)];
    let missing = |why| unknown(&[why], Vec::new());
    let unread = unknown(&[Reason::TooLarge], big);
    vec![
        ("unsafe-code", Level::Strong, clear.clone()),
        ("new-copies", Level::Weak, clear),
        ("fan-in-fan-out", Level::Weak, equal),
        ("largest-cyclic-group", Level::Medium, unread),
        (
            "decision-table-complete",
            Level::Weak,
            missing(Reason::NothingDeclared),
        ),
        ("unasked-surface", Level::Weak, missing(Reason::NoTaskText)),
        ("queries-off-schema", Level::Weak, Outcome::NotHere),
    ]
}

/// The sample that the owner reads. It has one row of each kind.
#[test]
fn a_sample_has_each_part() {
    let catalog = Catalog::load().unwrap();
    let fixture = Fixture::new("profile_sample");
    let outcomes = sample_findings().into_iter().chain(sample_others());
    let mut rows: Vec<Judged> = outcomes
        .map(|(row, level, outcome)| judged(&catalog, row, level, outcome))
        .collect();
    // A trend has no mark yet.
    rows[3].crossings = vec![Crossing::NoMark];
    write_profile(results(&rows, &catalog), fixture.root()).unwrap();
    let page = std::fs::read_to_string(fixture.root().join("profile.md")).unwrap();
    for part in [
        "## What the change made worse",
        "## Not known",
        "## Areas",
        "## Numbers",
        "## Not set up",
        "| 168 of 4200 (4 %) | 126 of 4200 (3 %) |",
    ] {
        assert!(page.contains(part), "{part}");
    }
    let done = finish(Some(results(&rows, &catalog)), fixture.root(), Some(&[]));
    assert_eq!((done.found.len(), done.worse), (2, 2), "{done:#?}");
}

#[test]
fn average_reach_shows_change_beside_the_average_in_the_profile() {
    let catalog = Catalog::load().unwrap();
    let mut hit = Finding::new(Place::project(), "");
    let value = |n| Value::exact(Amount::Number(n));
    hit.sides = Sides {
        head: value(2.5),
        bases: vec![BaseValue::same(value(2.25))],
    };
    let outcome = found(vec![(hit, Newness::NotAsked)]);
    let rows = [judged(&catalog, "reach-acd", Level::Weak, outcome)];
    let report = page("average_reach", &rows, &catalog);
    assert!(report.contains("| 2.5 (+0.25 modules) | 2.25 |"));
}

#[test]
fn effective_library_choices_are_visible_even_without_a_warning() {
    use crate::measures::UNITS;
    use crate::parsers::facts::{Beside, Case};
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("ways-to-do-one-job").unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name() == row.unit)
        .unwrap()
        .unit;
    let files = |text: &str| {
        [("app.py".to_owned(), text.to_owned())]
            .into_iter()
            .collect()
    };
    let case = Case {
        base: Some(files("import requests\nimport httpx\n")),
        files: files("import requests as r\nimport httpx\nimport requests\n"),
        ..Case::default()
    };
    let result = case.judge(row, unit, Beside::NOTHING).unwrap();
    let mut buffer = Vec::new();
    super::json::write(&[(row, &result)], &catalog, &mut buffer).unwrap();
    let data: serde_json::Value = serde_json::from_slice(&buffer).unwrap();
    let entry = &data["rows"][0];
    assert_eq!(entry["outcome"], "clear");
    let job = &entry["library_choices"][0];
    assert_eq!(job["language"], "python");
    assert_eq!(job["job"], "http");
    assert_eq!(job["head"]["imports"]["requests"], 2);
    assert_eq!(job["bases"][0]["effective"], 2.0);
    let effective = job["head"]["effective"].as_f64().unwrap();
    assert!((effective - 1.889_881_574_842_31).abs() < 1e-10);
}

#[test]
fn architecture_preserves_the_original_level_and_names_missing_readings() {
    let catalog = Catalog::load().unwrap();
    let rows = [
        judged(
            &catalog,
            "architecture-smells",
            Level::Weak,
            unknown(&[Reason::NotReported], Vec::new()),
        ),
        judged(
            &catalog,
            "new-dependency-cycle",
            Level::Strong,
            found(vec![(cycle(5), Newness::New)]),
        ),
        judged(
            &catalog,
            "lines-of-code",
            Level::Weak,
            found(vec![grown("a.py", 501, 1)]),
        ),
    ];
    let report = page("architecture_missing", &rows, &catalog);
    assert!(report.contains("## Structure"), "{report}");
    assert!(report.contains("| New cycles | strong | 1 |"), "{report}");
    assert!(report.contains("| New hubs | missing |"), "{report}");
    assert!(
        report.contains("| Files with size changes | weak | 1 |"),
        "{report}"
    );
    assert_eq!(lines(&end_of(&rows, &catalog)).len(), 1);
    let mut buffer = Vec::new();
    super::json::write(
        &[(catalog.find("architecture-smells").unwrap(), &rows[0])],
        &catalog,
        &mut buffer,
    )
    .unwrap();
    let data: serde_json::Value = serde_json::from_slice(&buffer).unwrap();
    assert_eq!(
        data["rows"][0]["sources"],
        serde_json::json!([
            "new-dependency-cycle",
            "fan-in-fan-out",
            "instability-distance",
            "lines-of-code"
        ])
    );
}

fn page(name: &str, rows: &[Judged], catalog: &Catalog) -> String {
    let fixture = Fixture::new(name);
    write_profile(results(rows, catalog), fixture.root()).unwrap();
    std::fs::read_to_string(fixture.root().join("profile.md")).unwrap()
}

/// A reader goes to a place once and then sees all that is wrong there.
#[test]
fn a_place_that_several_rows_name_is_there_once() {
    let catalog = Catalog::load().unwrap();
    let within = |name: &str, first, last, text: &str| {
        let lines = LineRange { first, last };
        let place = Place::lines(&path("src/a.rs"), lines).named(name);
        (Finding::new(place, text), Newness::New)
    };
    let mut long = grown("src/a.rs", 90, 40);
    long.0.place = Place::lines(&path("src/a.rs"), LineRange { first: 7, last: 97 }).named("total");
    let one = |row, level, all| judged(&catalog, row, level, found(all));
    let rows = [
        one("nesting-depth", Level::Weak, vec![long]),
        one(
            "line-coverage",
            Level::Medium,
            vec![
                within("total", 9, 9, "one"),
                within("total", 20, 21, "one"),
                within("total", 30, 30, "two"),
                within("other", 200, 201, "three"),
            ],
        ),
    ];
    let page = page("profile_places", &rows, &catalog);
    let (_, worse) = page.split_once("made worse\n\n").unwrap();
    let (worse, _) = worse.split_once("\n\n").unwrap();
    let limit = "Limit: above 5 and grown; up to 7 only counted.";
    let wanted = [
        "- **medium** src/a.rs:7 total".to_owned(),
        format!("  - Nesting depth: 90, before 40. {limit}"),
        "  - Statement or line coverage, lines 9, 20: one".to_owned(),
        "  - Statement or line coverage, line 30: two".to_owned(),
        "- **medium** src/a.rs:200 other: Statement or line coverage: three".to_owned(),
    ];
    assert_eq!(worse.lines().collect::<Vec<_>>(), wanted);
}

/// A number of the whole project, and a finding on which nobody acts, stand in the last table alone.
#[test]
fn what_is_only_counted_is_never_called_worse() {
    let catalog = Catalog::load().unwrap();
    let of_project = Finding {
        place: Place::project(),
        ..grown("", 9, 4).0
    };
    let cast = Finding::new(place("web/cart.ts", 8), "`as any`");
    let sure = [(of_project, Newness::NotAsked)].to_vec();
    let rows = [
        judged(
            &catalog,
            "function-length",
            Level::Weak,
            found(vec![grown("a.rs", 90, 80)]),
        ),
        judged(
            &catalog,
            "type-escapes",
            Level::Weak,
            found(vec![(cast, Newness::New)]),
        ),
        judged(
            &catalog,
            "nesting-depth",
            Level::Weak,
            found(vec![grown("b.rs", 7, 5)]),
        ),
        judged(&catalog, "largest-cyclic-group", Level::Weak, found(sure)),
    ];
    assert_eq!(made_worse(results(&rows, &catalog)), 0);
    let done = end_of(&rows, &catalog);
    assert_eq!(lines(&done), [""; 0]);
    assert_eq!(done.doubt, None);
    let text = page("profile_counted", &rows, &catalog);
    let (first, numbers) = text.split_once("## Numbers").unwrap();
    assert!(first.contains("Nothing was found."), "{first}");
    assert!(first.contains("has 4 findings more"), "{first}");
    for line in ["| 90 | 80 |", "| `as any` |", "| 7 | 5 |", "| 9 | 4 |"] {
        assert!(
            !first.contains(line) && numbers.contains(line),
            "{line}: {text}"
        );
    }
    let deeper = found(vec![grown("b.rs", 8, 5)]);
    let deeper = [judged(&catalog, "nesting-depth", Level::Weak, deeper)];
    assert_eq!(made_worse(results(&deeper, &catalog)), 1);
}

/// A project that sets its own limit for a row wants to hear of it.
#[test]
fn an_own_limit_makes_a_counted_row_speak() {
    let settings = "[function-length]\nlimit = { kind = \"percentile\", bad = \"above\", at = 90, \
                    least = 9, over = 60, grown = true }\n";
    let fixture = Fixture::new("profile_own_limit");
    fixture.git_init();
    fixture.write("harness/measures.toml", settings);
    let base = fixture.commit("chore: start");
    let own = crate::config::measures::load(fixture.root(), &[base]).unwrap();
    let catalog = Catalog::load().unwrap().of_project(&own, &[]);
    let long = found(vec![grown("a.rs", 90, 80)]);
    let rows = [judged(&catalog, "function-length", Level::Weak, long)];
    assert_eq!(made_worse(results(&rows, &catalog)), 1);
}

/// The same holds for a number of the whole project.
#[test]
fn an_own_limit_makes_a_number_of_the_whole_project_speak() {
    let of_project = Finding {
        place: Place::project(),
        ..grown("", 9, 4).0
    };
    let row = "largest-cyclic-group";
    let worse = |name: &str, settings: &str| {
        let fixture = Fixture::new(name);
        fixture.git_init();
        fixture.write("harness/measures.toml", settings);
        let base = fixture.commit("chore: start");
        let own = crate::config::measures::load(fixture.root(), &[base]).unwrap();
        let catalog = Catalog::load().unwrap().of_project(&own, &[]);
        let all = found(vec![(of_project.clone(), Newness::NotAsked)]);
        let rows = [judged(&catalog, row, Level::Weak, all)];
        made_worse(results(&rows, &catalog))
    };
    assert_eq!(worse("profile_project_plain", ""), 0);
    let own = format!("[{row}]\nlimit = {{ kind = \"worse\", bad = \"above\", step = 1 }}\n");
    assert_eq!(worse("profile_project_limit", &own), 1);
}

/// What has nothing to say is counted and takes no line of a table.
#[test]
fn the_tables_hold_only_what_says_something() {
    let catalog = Catalog::load().unwrap();
    let rows = [
        judged(
            &catalog,
            "function-length",
            Level::Weak,
            found(vec![grown("same.rs", 9, 9), grown("other.rs", 8, 9)]),
        ),
        judged(
            &catalog,
            "file-length",
            Level::Weak,
            found(vec![grown("same.rs", 9, 9)]),
        ),
        judged(
            &catalog,
            "queries-off-schema",
            Level::Weak,
            unknown(&[Reason::NotBuilt], Vec::new()),
        ),
    ];
    let page = page("profile_tables", &rows, &catalog);
    assert!(page.contains("| 8 (and 1 more) | 9 |"), "{page}");
    assert!(
        page.contains("- 1 measure has the value of before"),
        "{page}"
    );
    assert!(
        page.contains("- 1 area has nothing set up or nothing to look at"),
        "{page}"
    );
    assert!(!page.contains("| Databases |"), "{page}");
}

#[test]
fn helpers_used_only_by_tests_stand_apart_from_unused_code() {
    use crate::measures::UNITS;
    use crate::parsers::facts::{Beside, Case};

    let catalog = Catalog::load().unwrap();
    let row = catalog.find("unused-code").unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name() == row.unit)
        .unwrap()
        .unit;
    let code = "fn seed() {}\nfn clean() {}\npub fn run() { clean(); }\n#[test]\nfn smoke() { seed(); clean(); }";
    let case = Case {
        base: Some(std::collections::BTreeMap::new()),
        files: [("lib.rs".to_owned(), code.to_owned())]
            .into_iter()
            .collect(),
        ..Case::default()
    };
    let answer = case.judge(row, unit, Beside::NOTHING).unwrap();
    let mut buffer = Vec::new();
    super::json::write(&[(row, &answer)], &catalog, &mut buffer).unwrap();
    let data: serde_json::Value = serde_json::from_slice(&buffer).unwrap();
    let entry = &data["rows"][0];
    assert_eq!(entry["outcome"], "clear");
    assert_eq!(
        entry["test_only"],
        serde_json::json!([{"path":"lib.rs","lines":[1,1],"item":"seed"}])
    );
}

#[test]
fn declared_breaks_have_places_but_reveal_no_commit_text() {
    use crate::measures::UNITS;
    use crate::parsers::facts::{Beside, Case};
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("breaking-interface-change").unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name() == row.unit)
        .unwrap()
        .unit;
    let files = |source: &str| {
        [("lib.rs".to_owned(), source.to_owned())]
            .into_iter()
            .collect()
    };
    let case = Case {
        base: Some(files("pub fn fold(a:i32) {} pub fn same() {}")),
        files: files("pub fn fold() {} pub fn same() {}"),
        commits: vec![String::from("feat!: unprinted_message")],
        ..Case::default()
    };
    let answer = case.judge(row, unit, Beside::NOTHING).unwrap();
    let mut buffer = Vec::new();
    super::json::write(&[(row, &answer)], &catalog, &mut buffer).unwrap();
    let data: serde_json::Value = serde_json::from_slice(&buffer).unwrap();
    let entry = &data["rows"][0];
    assert_eq!(entry["outcome"], "clear");
    assert_eq!(
        entry["declared_breaks"],
        serde_json::json!([{"path":"lib.rs","item":"fold","lines":[1,1]}])
    );
    assert!(!data.to_string().contains("unprinted_message"));
}

#[test]
fn the_profile_names_a_fallback_without_counting_a_failure() {
    use crate::parsers::facts::{Beside, Case};
    let code = "function run(phase: Phase) {\n switch (phase) {case 'queued': case 'started': return 2; default: return 3;}\n}";
    let files = |ty: &str| {
        [
            ("type.ts".to_owned(), ty.to_owned()),
            ("choose.ts".to_owned(), code.to_owned()),
        ]
        .into_iter()
        .collect()
    };
    let case = Case {
        base: Some(files("type Phase = 'queued' | 'started' | 'complete';")),
        files: files("type Phase = 'queued' | 'started' | 'complete' | 'archived';"),
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("reach-of-new-value").unwrap();
    let unit = crate::measures::UNITS
        .iter()
        .find(|e| e.unit.name() == row.unit)
        .unwrap()
        .unit;
    let answer = case.judge(row, unit, Beside::NOTHING).unwrap();
    let mut buffer = Vec::new();
    super::json::write(&[(row, &answer)], &catalog, &mut buffer).unwrap();
    let data: serde_json::Value = serde_json::from_slice(&buffer).unwrap();
    let entry = &data["rows"][0];
    assert_eq!(entry["outcome"], "clear");
    assert_eq!(
        entry["covered_by_default"],
        serde_json::json!([{"path":"choose.ts","item":"Phase","lines":[2,2]}])
    );
    assert!(!data.to_string().contains("archived"));
}

#[test]
fn one_new_pair_still_matters_when_another_is_repaired() {
    use crate::parsers::facts::{Beside, Case};
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("state-event-table").unwrap();
    let unit = crate::measures::UNITS
        .iter()
        .find(|e| e.unit.name() == row.unit)
        .unwrap()
        .unit;
    let side = |state: &str| {
        let text = format!(
            "enum State {{Up,Down}}\nenum Event {{Go,Stop}}\nfn step(s: State,e: Event){{match (s,e) {{(State::Up,Event::Go)=>(), (State::Down,Event::Go)=>(), (State::{state},Event::Stop)=>(),_=>()}}}}"
        );
        [("gate.rs".to_owned(), text)].into_iter().collect()
    };
    let case = Case {
        base: Some(side("Up")),
        files: side("Down"),
        ..Case::default()
    };
    let answer = case.judge(row, unit, Beside::NOTHING).unwrap();
    assert_eq!(answer.crossings, [Crossing::Beyond]);
    let mut buffer = Vec::new();
    super::json::write(&[(row, &answer)], &catalog, &mut buffer).unwrap();
    let data: serde_json::Value = serde_json::from_slice(&buffer).unwrap();
    assert_eq!(data["rows"][0]["found"][0]["worse"], "yes");
}

#[test]
fn the_profile_separates_startup_from_evidence_of_real_values() {
    use crate::parsers::facts::{Beside, Case};
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("config-checked-early").unwrap();
    let unit = crate::measures::UNITS
        .iter()
        .find(|e| e.unit.name() == row.unit)
        .unwrap()
        .unit;
    let profile = |code: &str| {
        let case = Case {
            files: [("run.py".to_owned(), code.to_owned())]
                .into_iter()
                .collect(),
            base: Some(std::collections::BTreeMap::new()),
            ..Case::default()
        };
        let answer = case.judge(row, unit, Beside::NOTHING).unwrap();
        let mut buffer = Vec::new();
        super::json::write(&[(row, &answer)], &catalog, &mut buffer).unwrap();
        let data: serde_json::Value = serde_json::from_slice(&buffer).unwrap();
        data["rows"][0].clone()
    };
    let code = "import os\nsize = os.getenv('QUEUE_SIZE','sample-default')\n";
    let safe = profile(code);
    assert_eq!(safe["outcome"], "clear");
    assert_eq!(
        safe["startup"],
        serde_json::json!({"part":1,"whole":1,"real_values":"unknown"})
    );
    let mixed = profile(&format!(
        "{code}def request():return os.getenv('OTHER_SIZE','sample-default')"
    ));
    assert_eq!(mixed["outcome"], "found");
    assert_eq!(
        mixed["startup"],
        serde_json::json!({"part":1,"whole":2,"real_values":"unknown"})
    );
    assert!(!mixed.to_string().contains("sample-default"));
    let unknown = profile("import os\ndef request(key):return os.getenv(key)");
    assert!(unknown.get("startup").is_none());
}

#[test]
fn a_default_only_key_is_counted_separately_from_a_required_key() {
    let catalog = Catalog::load().unwrap();
    for required in [0, 1] {
        let mut hit = Finding::new(place("app.py", 1), "PAGE_SIZE");
        hit.sides = Sides::head(Value::count(required));
        let rows = [judged(
            &catalog,
            "undeclared-config-keys",
            Level::Weak,
            found(vec![(hit, Newness::New)]),
        )];
        assert_eq!(
            made_worse(results(&rows, &catalog)),
            usize::from(required > 0)
        );
    }
}

#[test]
fn database_checks_show_the_denominator_and_leave_empty_shares_undefined() {
    let catalog = Catalog::load().unwrap();
    let mut row = judged(
        &catalog,
        "queries-off-schema",
        Level::Weak,
        unknown(&[Reason::QueryNotChecked], Vec::new()),
    );
    row.test_runs.insert(
        "queries".into(),
        [("readable", 2), ("total", 3), ("broken", 1)].into(),
    );
    let mut rules = judged(
        &catalog,
        "constraint-coverage",
        Level::Weak,
        Outcome::Clear {
            examined: 1,
            origin: Origin::Fresh,
        },
    );
    rules.test_runs.insert(
        "constraints".into(),
        [("covered", 0), ("new", 0), ("unresolved", 0)].into(),
    );
    let seen = page("database_shares", &[row, rules], &catalog);
    for wanted in ["Checked 2 of 3 queries", "1 broken", "No new constraints"] {
        assert!(seen.contains(wanted), "{seen}");
    }
    assert!(!seen.contains("0 of 0"));
    assert!(seen.lines().count() <= 200);
}

#[test]
fn the_loop_bound_and_its_outcome_fit_on_the_page() {
    let catalog = Catalog::load().unwrap();
    let fixture = Fixture::new("loop_bounds");
    let mut row = judged(
        &catalog,
        "bounded-proof",
        Level::Weak,
        unknown(&[Reason::IncompleteLoop], Vec::new()),
    );
    for (name, result) in [("a", "incomplete"), ("b", "completed"), ("c", "refuted")] {
        row.test_runs.insert(name.into(), [(result, 7)].into());
    }
    for i in 0..220 {
        row.test_runs
            .insert(format!("z{i}"), [("completed", 8)].into());
    }
    let done = finish(Some(results(&[row], &catalog)), fixture.root(), Some(&[]));
    assert_eq!(done.profile, Some(fixture.root().join("profile.md")));
    let page = std::fs::read_to_string(fixture.root().join("profile.md")).unwrap();
    for phrase in [
        "a at bound 7, loop unfinished",
        "b at bound 7, check completed",
        "c at bound 7, assertion failed",
    ] {
        assert!(page.contains(phrase), "{phrase}");
    }
    assert!(page.lines().count() <= 200);
}
