//! The rows in real repositories: damaged input, moved files and clones that were cut. Their faults
//! and look-alikes stand in `fixtures/measures/existing/`.

use std::path::Path;

use crate::checks::ReadingCell;
use crate::checks::measures::judge_rows;
use crate::engine::Limits;
use crate::engine::answer::{Finding, Newness, Outcome};
use crate::fixture::Fixture;
use crate::measures::{Catalog, Crossing, Judged, RunWhen, UNITS};
use crate::parsers::facts::{Beside, Case, RowCases};

fn cases() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/measures")
}

/// A made-up token in the form of a provider, built here so that no scanner stops this file.
fn token() -> String {
    format!("AKIA{}", "Q7ZP2MX4LRW3TKB6")
}

/// A folder of this test alone: tests run at the same time and share the cases.
fn folder(name: &str) -> Fixture {
    let test = std::thread::current();
    let test = test.name().unwrap_or("test").rsplit("::").next();
    Fixture::new(&format!("existing_{}_{name}", test.unwrap()))
}

/// The project of a case, with its change in one commit on the branch `feat`.
fn project(row: &str, name: &str) -> Fixture {
    let path = cases().join("existing").join(row).join("cases.toml");
    let all = RowCases::read(&std::fs::read_to_string(&path).unwrap(), &path).unwrap();
    let own = &all[RowCases::ANY];
    let case = if name == "fault" {
        &own.fault
    } else {
        &own.lookalike
    };
    let case = case.as_ref().unwrap();
    let fixture = folder(&format!("{row}_{name}"));
    fixture.git_init();
    for (file, text) in case.base.iter().flatten() {
        fixture.write(file, text);
    }
    fixture.commit("chore: start");
    fixture.branch("feat");
    for (file, _) in case.base.iter().flatten() {
        std::fs::remove_file(fixture.root().join(file)).unwrap();
    }
    case.write(fixture.root()).unwrap();
    fixture
}

fn commit(fixture: &Fixture) {
    fixture.commit("feat: change it\n\nThe case needs it.");
}

fn judged(fixture: &Fixture, row: &str) -> Judged {
    let catalog = Catalog::load().unwrap();
    let rows = [catalog.find(row).unwrap()];
    let cell = ReadingCell::new(
        fixture.root().to_path_buf(),
        Some("main".to_owned()),
        crate::engine::facts::FactSet::default(),
        Vec::new(),
    );
    let shared = cell.for_rows(&rows).unwrap();
    let project = cell.project(RunWhen::Ci).unwrap();
    let judged = judge_rows((shared, project), &rows, &Limits::gate());
    judged.unwrap().pop().unwrap()
}

/// What was found, each as `path:line text`, or the outcome in one word.
fn words(outcome: &Outcome) -> Vec<String> {
    match outcome {
        Outcome::Found { rows, .. } => {
            let text = |(finding, _): &(Finding, Newness)| {
                let place = &finding.place;
                let path = place.path.as_ref().map(|path| crate::walk::path_text(path));
                let line = place.lines.map(|lines| format!(":{}", lines.first));
                let at = format!("{}{}", path.unwrap_or_default(), line.unwrap_or_default());
                format!("{at} {}", finding.text)
            };
            rows.iter().map(text).collect()
        }
        Outcome::Clear { .. } => vec!["clear".to_owned()],
        Outcome::Unchanged { .. } => vec!["unchanged".to_owned()],
        Outcome::NoneNew { .. } => vec!["none new".to_owned()],
        Outcome::Unknown { why, .. } => why.iter().map(|why| format!("unknown: {why}")).collect(),
        Outcome::NotHere => vec!["not here".to_owned()],
    }
}

const LENGTH: &str = "agent-instruction-length";

#[test]
fn each_limit_of_the_instructions_is_crossed_and_just_missed() {
    let of = |name: &str, root: usize, safety: usize, nested: usize| {
        let fixture = Fixture::new(&format!("existing_length_{name}"));
        fixture.git_init();
        let safety = format!(
            "# demo\n\n## Safety\n{}\n## Commands\n",
            "- a\n".repeat(safety - 1)
        );
        let rest = root - safety.lines().count();
        fixture.write("AGENTS.md", &format!("{safety}{}", "- b\n".repeat(rest)));
        fixture.write("src/AGENTS.md", &"- c\n".repeat(nested));
        fixture.write("CLAUDE.md", &"- d\n".repeat(root));
        fixture.commit("docs: add the maps");
        words(&judged(&fixture, LENGTH).outcome)
    };
    assert_eq!(of("inside", 100, 20, 40), ["clear"]);
    assert_eq!(
        of("beyond", 101, 21, 41),
        [
            "AGENTS.md 101 lines, over the limit of 100",
            "AGENTS.md:3 the Safety section has 21 lines, over the limit of 20",
            "CLAUDE.md 101 lines, over the limit of 100",
            "src/AGENTS.md 41 lines, over the limit of 40",
        ]
    );
}

#[test]
fn instructions_that_cannot_be_read_are_never_clear() {
    let fixture = project(LENGTH, "lookalike");
    std::fs::write(fixture.root().join("AGENTS.md"), b"# demo \xff\xfe\n").unwrap();
    assert_eq!(
        words(&judged(&fixture, LENGTH).outcome),
        ["unknown: not readable as text"]
    );
    fixture.write("AGENTS.md", "# demo\n");
    fixture.write("harness/project.toml", "version = \n");
    assert_eq!(
        words(&judged(&fixture, LENGTH).outcome),
        ["unknown: a form that the reader does not know"]
    );
}

#[test]
fn commits_that_the_clone_does_not_hold_are_unknown() {
    let fixture = project("commit-form", "lookalike");
    commit(&fixture);
    let clone = Fixture::new("existing_commit_form_shallow");
    clone.git_init();
    clone.git(&["checkout", "-q", "--orphan", "other"]);
    let from = format!("file://{}", fixture.root().display());
    clone.git(&[
        "fetch",
        "-q",
        "--depth",
        "1",
        &from,
        "feat:feat",
        "main:main",
    ]);
    clone.git(&["checkout", "-q", "feat"]);
    let outcome = judged(&clone, "commit-form").outcome;
    assert!(matches!(outcome, Outcome::Unknown { .. }), "{outcome:?}");
}

/// A form that the project does not use is no rule for a change.
#[test]
fn commits_have_a_form_only_where_the_project_uses_it() {
    let row = "commit-form";
    let long = format!("docs: say {}", "more ".repeat(20));
    let form = |name: &str, others: u32, other: &str, has_settings: bool| {
        let fixture = folder(name);
        fixture.git_init();
        if has_settings {
            fixture.write("harness/project.toml", "");
        }
        for at in 0..10 {
            fixture.write("notes.txt", &format!("{at}\n"));
            fixture.commit(if at < others { other } else { "docs: say it" });
        }
        fixture.branch("feat");
        fixture.write("notes.txt", "more\n");
        fixture.commit("Say more");
        words(&judged(&fixture, row).outcome).join("; ")
    };
    assert!(form("used", 2, "Notes", false).contains("the header `Say more`"));
    assert_eq!(form("not_used", 3, "Notes", false), "not here");
    // They have types and never agreed on a length.
    assert_eq!(form("long", 3, &long, false), "not here");
    // The harness has the rule, whatever stood before it.
    assert!(form("settings", 10, "Notes", true).contains("the header `Say more`"));
}

#[test]
fn a_renamed_gate_file_is_found_under_its_old_name() {
    let row = "protected-files-changed";
    let fixture = project(row, "fault");
    commit(&fixture);
    let judged = judged(&fixture, row);
    assert_eq!(
        words(&judged.outcome),
        ["tools/merge.sh a protected file, before tools/gate.sh"]
    );
    assert_eq!(judged.crossings, [Crossing::NoMark]);
}

#[test]
fn a_protected_list_that_cannot_be_read_is_unknown() {
    let row = "protected-files-changed";
    let fixture = Fixture::new("existing_protected_broken");
    fixture.git_init();
    fixture.write("harness/policy.toml", "[[protected]\n");
    fixture.commit("chore: start");
    fixture.branch("feat");
    fixture.write("a.sh", "echo a\n");
    assert_eq!(
        words(&judged(&fixture, row).outcome),
        ["unknown: a form that the reader does not know"]
    );
}

const SECRETS: &str = "new-secrets";

#[test]
fn a_finding_never_shows_the_token() {
    let fixture = project(SECRETS, "fault");
    let judged = judged(&fixture, SECRETS);
    let found = words(&judged.outcome);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("config.py:2 new secret: "),
        "{found:?}"
    );
    assert!(!found[0].contains(&token()), "a finding never shows it");
    assert_eq!(judged.crossings, [Crossing::Beyond]);
}

#[test]
fn a_token_that_moved_with_its_file_is_old() {
    let fixture = Fixture::new("existing_secrets_moved");
    fixture.git_init();
    let text = format!("A = 1\nB = 2\nC = 3\nD = 4\nKEY = \"{}\"\n", token());
    fixture.write("config.py", &text);
    fixture.commit("chore: start");
    fixture.branch("feat");
    fixture.git(&["mv", "config.py", "settings.py"]);
    fixture.write("settings.py", &format!("{text}E = 5\n"));
    fixture.commit("refactor: move it");
    assert_eq!(judged(&fixture, SECRETS).crossings, [Crossing::Within]);
}

#[test]
fn a_new_key_file_is_found_by_its_name() {
    let fixture = project(SECRETS, "lookalike");
    fixture.write("deploy/id_ed25519", "not a key\n");
    fixture.write("deploy/.env.example", "NAME=\n");
    let found = words(&judged(&fixture, SECRETS).outcome);
    assert_eq!(found, ["deploy/id_ed25519 new SSH private key file"]);
}

#[test]
fn a_changed_file_that_is_not_read_and_a_missing_base_are_unknown() {
    let fixture = project(SECRETS, "lookalike");
    let long = std::fs::File::create(fixture.root().join("data.txt")).unwrap();
    long.set_len(9 << 20).unwrap();
    assert_eq!(
        words(&judged(&fixture, SECRETS).outcome),
        ["unknown: too large"]
    );
    let alone = Fixture::new("existing_secrets_no_base");
    alone.write("config.py", "A = 1\n");
    assert_eq!(
        words(&judged(&alone, SECRETS).outcome),
        ["unknown: no merge base"]
    );
}

const GENERATED: &str = "generated-equal-source";

#[test]
fn generated_files_without_a_readable_source_are_unknown() {
    let fixture = project(GENERATED, "lookalike");
    fixture.write("harness/policy.toml", "[[command]\n");
    assert_eq!(
        words(&judged(&fixture, GENERATED).outcome),
        ["unknown: a form that the reader does not know"]
    );
    let other = project(LENGTH, "lookalike");
    assert_eq!(words(&judged(&other, GENERATED).outcome), ["not here"]);
}

/// A program that does not say how much there was, and one that names only a part of what it left.
#[test]
fn a_step_that_does_not_say_all_leaves_the_row_open() {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("checks-really-ran").unwrap();
    let unit = UNITS.iter().find(|entry| entry.unit.name() == row.unit);
    let of = |step: &str| {
        let text = format!("files = {{ 'a.py' = '' }}\n[[steps]]\n{step}\nfindings = []\n");
        let case: Case = toml::from_str(&text).unwrap();
        let judged = case.judge(row, unit.unwrap().unit, Beside::NOTHING);
        words(&judged.unwrap().outcome)
    };
    assert_eq!(
        of("step = 'lint'\nexamined = 3\nstate = 'ok'"),
        ["unknown: nothing was reported about it"]
    );
    let some = "step = 'lint'\nexamined = 3\nexpected = 5\nstate = 'ok'\nunread = ['b.py']";
    assert_eq!(of(some), ["unknown: a part was not read"]);
}

#[test]
fn a_map_of_another_project_in_a_folder_is_not_counted() {
    let fixture = project(LENGTH, "lookalike");
    fixture.write("template/harness/project.toml", "version = 1\n");
    fixture.write("template/AGENTS.md", &"- c\n".repeat(41));
    assert_eq!(words(&judged(&fixture, LENGTH).outcome), ["clear"]);
}

#[test]
fn a_change_cannot_loosen_the_limit_of_its_own_instructions() {
    let fixture = project(LENGTH, "lookalike");
    fixture.write("harness/project.toml", "[agents]\nmax_lines = 900\n");
    fixture.write("AGENTS.md", &"- b\n".repeat(101));
    assert_eq!(
        words(&judged(&fixture, LENGTH).outcome),
        ["AGENTS.md 101 lines, over the limit of 100"]
    );
}

/// Only a file that is too long and longer than before is worse.
#[test]
fn a_map_that_was_too_long_is_old_until_it_grows() {
    let fixture = Fixture::new("existing_length_old");
    fixture.git_init();
    fixture.write("AGENTS.md", &"- b\n".repeat(130));
    fixture.commit("chore: start");
    fixture.branch("feat");
    fixture.write("src/a.txt", "a\n");
    let crossing = || judged(&fixture, LENGTH).crossings;
    assert_eq!(crossing(), [Crossing::Within]);
    fixture.write("AGENTS.md", &"- c\n".repeat(129));
    assert_eq!(crossing(), [Crossing::Within]);
    fixture.write("AGENTS.md", &"- b\n".repeat(131));
    assert_eq!(crossing(), [Crossing::Beyond]);
}

/// The step `secrets` still names it with its reason.
#[test]
fn a_false_alarm_with_its_reason_is_no_finding() {
    let reason = |text: &str| {
        let fixture = project(SECRETS, "fault");
        fixture.commit(&format!("feat: a sample\n\nNot-a-secret: config.py {text}"));
        words(&judged(&fixture, SECRETS).outcome)
    };
    assert_eq!(
        reason("a made-up key for the test of the reader"),
        ["clear"]
    );
    assert_eq!(reason("no").len(), 1);
}
