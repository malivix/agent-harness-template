//! Changes in which the document itself can stay untouched.

use crate::engine::answer::{Newness, Outcome};
use crate::measures::{Catalog, RunWhen};
use crate::parsers::facts::{Beside, Case};

const LINKS: &str = "dead-document-references";

fn judge(row: &str, base: Option<&[(&str, &str)]>, head: &[(&str, &str)]) -> Outcome {
    let owned = |files: &[(&str, &str)]| {
        files
            .iter()
            .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
            .collect()
    };
    let case = Case {
        base: base.map(owned),
        files: owned(head),
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(row).unwrap();
    case.judge(row, &super::UNIT, Beside::NOTHING)
        .unwrap()
        .outcome
}

#[test]
fn moving_the_destination_breaks_an_unchanged_document() {
    let doc = ("docs/guide.md", "# Guide\n[run](../run.md?raw=1#start)\n");
    let before = [doc, ("run.md", "# Start")];
    let after = [doc, ("start.md", "# Start")];
    let outcome = judge(LINKS, Some(&before), &after);
    let Outcome::Found { rows, .. } = &outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(rows.len(), 1);
    let (finding, when) = &rows[0];
    assert_eq!(*when, Newness::New);
    assert_eq!(finding.place.lines.unwrap().first, 2);
    assert!(finding.text.contains("../run.md"));
    assert!(!finding.text.contains("raw="));
    assert!(matches!(
        judge(LINKS, Some(&after), &before),
        Outcome::Clear { .. }
    ));
}

#[test]
fn an_old_break_stays_old_but_a_second_copy_is_new() {
    let doc = ("README.md", "[how](gone.md)\n");
    let twice = [("README.md", "\n[how](gone.md)\n[again](./gone.md)\n")];
    let outcome = judge(LINKS, Some(&[doc]), &twice);
    let Outcome::Found { rows, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].1, Newness::Old);
    assert_eq!(rows[1].1, Newness::New);
}

#[test]
fn a_link_needs_a_base_to_be_new() {
    let outcome = judge(LINKS, None, &[("README.md", "[how](gone.md)")]);
    let Outcome::Found { rows, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(rows.len(), 1);
    assert!(matches!(rows[0].1, Newness::NotKnown(_)));
}

#[test]
fn folders_spaces_and_examples_are_not_broken_paths() {
    let docs = [
        (
            "README.md",
            "[folder](docs/)\n[one](docs/a%20b.md)\n[web](//example.org/page)\n[template](docs/<name>.md)\n[here](#place)\n~~~\n[example](ghost.md)\n~~~\n",
        ),
        ("docs/a b.md", "# Place"),
    ];
    let outcome = judge(LINKS, Some(&[]), &docs);
    assert!(matches!(outcome, Outcome::Clear { .. }), "{outcome:?}");
}

#[test]
fn document_comparison_adds_no_work_to_default_verification() {
    let catalog = Catalog::load().unwrap();
    for id in [
        LINKS,
        "unused-code",
        "orphans-of-change",
        "repair-by-removal",
        "breaking-interface-change",
        "definitions-to-open",
        "card-glass",
        "henry-kafura",
        "half-finished-move",
        "ball-larus-paths",
        "knots",
        "essential-complexity",
        "module-design-complexity",
        "loop-termination",
        "dep-degree",
        "oviedo-data-flow",
        "live-variables-span",
        "chapin-q",
        "tramp-data",
        "slice-cohesion",
        "repeated-check-downward",
        "changeable-state",
        "lock-across-wait",
        "path-coverage",
        "basis-path-coverage",
        "prime-path-coverage",
        "lcsaj-coverage",
        "data-flow-coverage",
        "loop-coverage",
        "boundary-coverage",
        "cell-table",
        "branch-distance",
        "input-partition-coverage",
        "open-path-ledger",
        "condition-coverage",
        "mcdc-unique-cause",
        "mcdc-masking",
        "state-transition-coverage",
        "fallback-looks-like-answer",
        "property-test-growth",
    ] {
        let row = catalog.find(id).unwrap();
        assert!(row.is_built());
        assert_eq!(row.text.run, RunWhen::Schedule);
    }
}

const STALE: &str = "stale-names-in-documents";

#[test]
fn the_guide_still_names_a_function_that_was_renamed() {
    let doc = (
        "docs/guide.md",
        "# Guide\n\nUse `parse_date()` for a date.\n",
    );
    let before = [doc, ("date.py", "def parse_date(): pass\n")];
    let after = [doc, ("date.py", "def read_date(): pass\n")];
    let outcome = judge(STALE, Some(&before), &after);
    let Outcome::Found { rows, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(rows.len(), 1);
    let (finding, when) = &rows[0];
    assert_eq!(*when, Newness::New);
    assert_eq!(finding.place.name.as_deref(), Some("parse_date"));
    assert_eq!(finding.place.lines.unwrap().first, 3);
    assert!(matches!(
        judge(STALE, Some(&after), &after),
        Outcome::Clear { .. }
    ));
}

#[test]
fn an_example_a_release_note_and_a_moved_function_are_not_stale() {
    let old = ("lib.rs", "pub fn old_call() {}\npub fn relocated() {}\n");
    let guide = ("README.md", "Use `relocated`.\n~~~\n`old_call`\n~~~\n");
    let head = [
        guide,
        ("src/lib.rs", "pub fn relocated() {}\n"),
        ("CHANGELOG.md", "Removed `old_call`."),
    ];
    let outcome = judge(STALE, Some(&[old, guide]), &head);
    assert!(matches!(outcome, Outcome::Clear { .. }), "{outcome:?}");
}

#[test]
fn several_old_meanings_leave_a_doubt() {
    let doc = ("README.md", "Call `stop_now`.");
    let before = [
        doc,
        ("a.py", "def stop_now(): pass\n"),
        ("b.py", "def stop_now(): pass\n"),
    ];
    let outcome = judge(STALE, Some(&before), &[doc]);
    assert!(
        matches!(outcome, Outcome::Unknown { ref why, .. } if why.contains(&crate::engine::answer::Reason::UnclearLink)),
        "{outcome:?}"
    );
}

#[test]
fn a_document_needs_history_to_tell_which_name_was_lost() {
    let outcome = judge(STALE, None, &[("README.md", "Call `stop_now`.")]);
    assert!(
        matches!(outcome, Outcome::Unknown { ref why, .. } if why.contains(&crate::engine::answer::Reason::NoMergeBase)),
        "{outcome:?}"
    );
}

#[test]
fn an_unrelated_call_cannot_hide_a_lost_declaration() {
    let doc = ("guide.md", "Call `parse_date`.");
    let other = ("other.py", "def report(worker):\n    worker.flush()\n");
    let before = [doc, other, ("date.py", "def parse_date(): pass\n")];
    let after = [doc, other, ("date.py", "def read_date(): pass\n")];
    let result = judge(STALE, Some(&before), &after);
    assert!(
        matches!(result, Outcome::Found { ref rows, .. } if rows.len()==1 && rows[0].1==Newness::New),
        "{result:?}"
    );
    let unchanged = judge(STALE, Some(&after), &after);
    assert!(matches!(unchanged, Outcome::Clear { .. }), "{unchanged:?}");
}

#[test]
fn an_unread_file_can_hide_the_declaration() {
    let doc = ("guide.md", "Call `parse_date`.");
    let before = [doc, ("date.py", "def parse_date(): pass\n")];
    let after = [
        doc,
        ("date.py", "def read_date(): pass\n"),
        ("hidden.py", "\0\0\0\0"),
    ];
    let outcome = judge(STALE, Some(&before), &after);
    assert!(matches!(outcome, Outcome::Unknown { .. }), "{outcome:?}");
}

#[test]
fn explicit_paths_in_guides_can_lose_their_files() {
    for line in ["Open `../tools/help.txt`.", "The file is ../tools/help.txt"] {
        let doc = ("docs/guide.md", line);
        let outcome = judge(LINKS, Some(&[doc, ("tools/help.txt", "help")]), &[doc]);
        assert!(
            matches!(outcome, Outcome::Found { ref rows, .. } if rows.len()==1 && rows[0].1==Newness::New),
            "{outcome:?}"
        );
    }
}

#[test]
fn link_labels_and_placeholders_are_not_literal_targets() {
    let doc = (
        "README.md",
        "[`./old/a.txt`](current.md)\n\nEdit `./users/<name>.txt`.\n",
    );
    let outcome = judge(
        LINKS,
        Some(&[("old/a.txt", "old")]),
        &[doc, ("current.md", "# Here")],
    );
    assert!(matches!(outcome, Outcome::Clear { .. }), "{outcome:?}");
}

#[test]
fn a_call_can_have_arguments_a_module_or_its_own_example_line() {
    for text in [
        "Use `span(7)`.",
        "Call `shapes.span(1)`.",
        "```python\nspan(2)\n```",
    ] {
        let doc = ("guide.md", text);
        let before = [doc, ("shapes.py", "def span(x): return x\n")];
        let head = [doc, ("shapes.py", "def width(x): return x\n")];
        let outcome = judge(STALE, Some(&before), &head);
        assert!(
            matches!(outcome, Outcome::Found { ref rows, .. } if rows.len()==1 && rows[0].1==Newness::New),
            "{text}: {outcome:?}"
        );
    }
}

#[test]
fn past_names_and_data_labels_are_not_current_calls() {
    for doc in [
        ("docs/releases.md", "Added `span`."),
        ("CHANGELOG.md", "Removed `span`."),
        ("migration.md", "Replace calls to `span` with `width`."),
        ("how.md", "Define a local function named `span`."),
        ("guide.md", "Use the column named `span`."),
        ("guide.md", "Call `another.span(1)`."),
    ] {
        let before = [doc, ("shapes.py", "def span(x): return x\n")];
        let head = [doc, ("shapes.py", "def width(x): return x\n")];
        let outcome = judge(STALE, Some(&before), &head);
        assert!(
            matches!(outcome, Outcome::Clear { .. }),
            "{doc:?}: {outcome:?}"
        );
    }
}

const CLAIMS: &str = "claims-without-change";

fn claim(message: &str, old: &str, new: &str) -> Outcome {
    let files = |body: &str| {
        [
            ("time.py".to_owned(), body.to_owned()),
            ("docs/time.md".to_owned(), String::from("Old guide.")),
        ]
        .into_iter()
        .collect()
    };
    let case = Case {
        base: Some(files(old)),
        files: files(new),
        commits: vec![message.to_owned()],
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(CLAIMS).unwrap();
    case.judge(row, &super::UNIT, Beside::NOTHING)
        .unwrap()
        .outcome
}

#[test]
fn the_claim_points_to_a_known_name_once_and_keeps_the_message_private() {
    let old = "def read_date(): pass\n";
    let new = "def read_date(): pass\ndef read_date_utc(): pass\n";
    let outcome = claim(
        "fix: removed `read_date()` and read_date\n\nRemove unrelated_detail",
        old,
        new,
    );
    let Outcome::Found { rows, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, Newness::New);
    assert_eq!(rows[0].0.place.name.as_deref(), Some("read_date"));
    assert!(!rows[0].0.text.contains("unrelated_detail"));
}

#[test]
fn a_change_inside_the_body_or_either_side_of_a_hunk_backs_the_claim() {
    let before = "def read_date():\n    trim()\n    return 1\n";
    let after = "def read_date():\n    return 1\n";
    let call = "def read_date():\n    return 1\nread_date()\n";
    for (old, new) in [
        (before, after),
        (after, before),
        (after, call),
        (call, after),
        (before, ""),
    ] {
        let outcome = claim("fix: update read_date", old, new);
        assert!(matches!(outcome, Outcome::Clear { .. }), "{outcome:?}");
    }
}

#[test]
fn paths_must_change_but_a_reason_is_not_a_claim() {
    let old = "def read_date(): pass\n";
    let new = "def read_date(): pass\nother = 1\n";
    for message in [
        "fix: update time.py for read_date",
        "fix: change time.py used by read_date",
        "Do not remove read_date",
        "remove unknown_name",
    ] {
        let outcome = claim(message, old, new);
        assert!(!matches!(outcome, Outcome::Found { .. }), "{outcome:?}");
    }
    let outcome = claim("docs: update `docs/time.md`", old, new);
    let Outcome::Found { rows, .. } = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(
        rows[0].0.place.path.as_deref().unwrap(),
        std::path::Path::new("docs/time.md")
    );
}

#[test]
fn the_diff_can_name_a_path_inside_another_file() {
    let outcome = claim("fix: update docs/time.md", "", "source = 'docs/time.md'\n");
    assert!(matches!(outcome, Outcome::Clear { .. }), "{outcome:?}");
}

#[test]
fn a_common_method_name_does_not_identify_which_one_changed() {
    let both = "class A:\n    def run_job(self): pass\nclass B:\n    def run_job(self): pass\n";
    let outcome = claim("fix: remove run_job", both, both);
    assert!(matches!(outcome, Outcome::Unknown { .. }), "{outcome:?}");
}

mod definitions;
mod interface;
mod migration;
mod reach;
mod removal;
mod visibility;
