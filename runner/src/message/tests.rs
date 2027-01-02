//! Whole outputs of a run that no check could start, byte for byte, and the rules for all of them.

use std::path::Path;

use super::*;
use crate::exit::{ExitCode, HarnessError};
use crate::fixture::Fixture;

const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/output");

/// The whole output as a file of `tests/data/output/` has it, for a project whose runner is
/// `harness`.
pub(crate) fn golden(lines: &[String], code: ExitCode) -> String {
    let text = lines.join("\n").replace("cargo xtask", "harness");
    format!("{text}\nexit code: {}\n", code as u8)
}

/// Compares every byte of `text` with the file `name`.
#[track_caller]
pub(crate) fn assert_golden(name: &str, text: &str) {
    let path = format!("{FOLDER}/{name}.txt");
    let wanted = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(text, wanted, "{path} differs; the new text is:\n{text}");
}

fn stop(name: &str, error: &HarnessError, root: Option<&Path>) {
    let lines = stopped(error, root).lines();
    assert_golden(name, &golden(&lines, error.exit_code()));
}

#[test]
fn an_unknown_key_in_the_settings() {
    let fixture = Fixture::new("message_unknown_key");
    let text = "version = 1\n\n[[fast]]\nid = \"typo\"\nprogam = \"bash\"\n";
    fixture.write("harness/gates.toml", text);
    let path = fixture.root().join("harness/gates.toml");
    let error = crate::config::gates::GatesFile::load(fixture.root()).unwrap_err();
    assert!(
        matches!(&error, HarnessError::Config { path: own, .. } if own.ends_with(&path)
        || path.ends_with(own))
    );
    stop("07", &error, Some(fixture.root()));
}

#[test]
fn a_wrong_command_line() {
    let text = wrong_command(
        "no such check: `py-tset`",
        &[
            "a check with a similar name exists: `cargo xtask verify py-test`".to_owned(),
            "see all checks of this project: `cargo xtask verify --list`".to_owned(),
        ],
    );
    assert_golden("09", &golden(&[text], ExitCode::Usage));
}

#[test]
fn protected_changes_keep_every_distinct_action_in_view() {
    let mut files: Vec<_> = (0..7)
        .map(|i| {
            Problem::new("protected-diff", "a protected file changed")
                .at(Some(Place::new(Path::new(&format!("file-{i}.md")), None)))
                .help("ask an owner to review the change")
        })
        .collect();
    files.push(
        Problem::new("protected-diff", "a local file is in the change")
            .at(Some(Place::new(Path::new("local.txt"), None)))
            .help("remove the local file"),
    );
    let text = Block::error(files).lines(shape::Shape::Full).join("\n");
    for wanted in [
        "file-0.md",
        "local.txt",
        "ask an owner",
        "remove the local file",
    ] {
        assert_eq!(text.matches(wanted).count(), 1, "{text}");
    }
}

#[test]
fn protected_changes_with_the_same_action_print_it_once() {
    let problem = |name| {
        Problem::new("protected-diff", "a protected file changed")
            .at(Some(Place::new(Path::new(name), None)))
            .help("ask an owner to review the change")
    };
    let block = Block::error(vec![problem("a.md"), problem("b.md")]);
    let lines = block.lines(shape::Shape::Full);
    assert_eq!(
        lines,
        [
            "error[protected-diff]: a protected file changed in 2 places",
            "  --> a.md",
            "  --> b.md",
            "  = help: ask an owner to review the change",
        ]
    );
}

#[test]
fn an_environment_that_is_not_there() {
    let error = HarnessError::Environment {
        what: "cannot run git: No such file or directory (os error 2)".to_owned(),
        install: "install Git, then run the command again".to_owned(),
    };
    stop("no-git", &error, None);
}

/// The folder of the caller is in the text, so no file can hold all of it.
#[test]
fn a_folder_outside_a_repository() {
    let error = HarnessError::Environment {
        what: "git rev-parse failed: fatal: not a git repository".to_owned(),
        install: "run it in a repository".to_owned(),
    };
    let lines = stopped(&error, None).lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("error: verify did not run: "));
    assert!(lines[0].ends_with(" is not in a Git repository"));
    assert!(lines[1].starts_with("help: go to your project, or make this folder one: `git init`"));
}

/// The words that only a developer of the harness knows (plan of the output, section 3.3).
#[test]
fn no_output_has_a_word_of_the_old_form() {
    const OLD: [&str; 21] = [
        "FAIL ",
        "PASS",
        "REPORT",
        "UNKNOWN",
        "SKIP",
        "INCOMPLETE",
        "BLOCKER",
        "DEFER",
        "GATE",
        "merge base",
        "merge-base",
        "first run",
        "core step",
        "examined",
        "fix: ",
        "xtask",
        " step",
        " tier",
        "QM-",
        " 0 failed",
        "do not gate",
    ];
    let mut read = 0;
    for entry in std::fs::read_dir(FOLDER).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        for word in OLD {
            assert!(!text.contains(word), "{} has `{word}`", path.display());
        }
        read += 1;
    }
    assert!(read >= 15, "only {read} files");
}

/// A terminal has more commands than colours: links, titles, character sets, and marks that turn
/// the reading direction around.
#[test]
fn no_command_for_a_terminal_is_left() {
    for (text, wanted) in [
        ("\u{1b}[1;31mred\u{1b}[0m", "red"),
        (
            "\u{1b}]8;;http://a.example\u{1b}\\link\u{1b}]8;;\u{1b}\\",
            "link",
        ),
        ("\u{1b}]0;title\u{7}text", "text"),
        ("\u{1b}(Bhide\u{1b}[?25l", "hide"),
        ("open\u{1b}]0;never ends", "open"),
        ("a\u{202e}b\u{2066}c", "a?b?c"),
        ("10%\r20%\rdone\r", "10% 20% done"),
        ("a\u{7}b\u{9b}c", "a?b?c"),
        ("end\u{1b}", "end"),
    ] {
        assert_eq!(plain(text), wanted, "{text:?}");
    }
}

/// The log of a CI run can be public.
#[test]
fn no_known_token_is_on_the_screen() {
    let token = format!("gh{}_{}", 'p', "a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8");
    let key = format!("-----BEGIN {} KEY-----", "PRIVATE");
    let body = "MC4CAQAwBQYDK2VwBCIEIJ8qk3vYx0sTn5bWm2LrPzQeUaHd";
    let mut problem = Problem::new("test", format!("refused {token}"));
    problem.quote = vec![
        format!("token={token}"),
        // The cut must not leave a part of it.
        format!("{}{token}", " x".repeat(190)),
        key,
        body.to_owned(),
        "after it".to_owned(),
    ];
    let text = RunText {
        blocks: vec![Block::error(vec![problem])],
        ..RunText::default()
    };
    let text = text.lines().join("\n");
    assert!(!text.contains(&token[..20]), "{text}");
    assert!(!text.contains(&body[..20]), "{text}");
    assert!(text.contains("  | token=[hidden: GitHub token]"), "{text}");
    assert!(text.contains("[hidden: private key]"), "{text}");
    assert!(text.contains("after it"), "{text}");
}

#[test]
fn streamed_facts_reserve_bytes_for_non_ascii_text() {
    let mut run = RunText::default();
    let mut prefix = Prefix::default();
    for (index, fact) in ["é".repeat(300), "界".repeat(400), "界".repeat(400)]
        .into_iter()
        .enumerate()
    {
        let id = format!("check-{index}");
        run.verdict.failed.push((id.clone(), "failed".into()));
        let one = Problem::new(&id, fact).at(Some(Place::new(Path::new("one.txt"), Some(1))));
        let block = Block::error(vec![one; if index == 0 { 6 } else { 1 }]);
        prefix
            .send(
                &block,
                2_usize.saturating_sub(index),
                &run.verdict.failed[index..],
                |_| Ok(()),
            )
            .unwrap();
    }
    let lines = run.with_prefix(&prefix);
    assert!(
        shape::Shape::fits(&lines),
        "{} bytes",
        lines.join("\n").len()
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains(&"界".repeat(400)))
            .count(),
        2
    );
}

#[test]
fn streamed_groups_leave_space_for_later_locations_and_the_verdict() {
    for (checks, size) in [(10, 4), (10, 380), (19, 4)] {
        let mut run = RunText {
            folder: Some("runs/1".into()),
            ..RunText::default()
        };
        for index in 0..checks {
            let id = format!("check-{index}");
            let problem = Problem::new(&id, "x".repeat(size))
                .at(Some(Place::new(Path::new("one.txt"), Some(1))));
            let count = if index == 0 { 6 } else { 8 };
            run.blocks.push(Block::error(vec![problem; count]));
            run.verdict.failed.push((id, "failed".into()));
        }
        let mut printed = Prefix::default();
        for (index, block) in run.blocks.drain(..).enumerate() {
            printed
                .send(
                    &block,
                    checks - index - 1,
                    &run.verdict.failed[index..=index],
                    |_| Ok(()),
                )
                .unwrap();
        }
        let lines = run.with_prefix(&printed);
        assert!(
            shape::Shape::fits(&lines),
            "{} lines, {} bytes",
            lines.len(),
            lines.join("\n").len()
        );
        let verdict = lines.last().unwrap();
        for index in 0..checks {
            assert!(verdict.contains(&format!("check-{index} (")));
            let label = format!("error[check-{index}]:");
            let at = lines
                .iter()
                .position(|line| line.starts_with(&label))
                .unwrap();
            assert!(lines[at + 1].contains("one.txt:1"));
        }
    }
}

#[test]
fn streamed_failures_keep_a_path_to_hidden_findings() {
    let run = RunText {
        folder: Some("runs/1".into()),
        verdict: Verdict {
            failed: vec![("lint".into(), "2 findings".into())],
            ..Verdict::default()
        },
        ..RunText::default()
    };
    let mut block = Block::error(vec![Problem::new("lint", "bad name"); 2]);
    block.log = Some("runs/1/lint.log".into());
    let mut prefix = Prefix::default();
    prefix
        .send(&block, 3, &run.verdict.failed, |_| Ok(()))
        .unwrap();
    let lines = run.with_prefix(&prefix);
    assert!(
        lines.iter().any(|line| line.contains("runs/1/")),
        "{lines:?}"
    );
    assert!(lines.last().unwrap().contains("lint (2 findings)"));
}

#[test]
fn streamed_reports_reserve_the_names_already_owed_in_the_verdict() {
    let mut run = RunText {
        folder: Some("runs/1".into()),
        ..RunText::default()
    };
    let mut prefix = Prefix::default();
    for index in 0..26 {
        let id = format!("check-{index:03}");
        let (fact, count, label) = if index < 25 {
            ("x".to_owned(), 1, "1 finding")
        } else {
            ("é".repeat(400), 6, "6 findings")
        };
        let block = Block::error(vec![Problem::new(&id, fact); count]);
        run.verdict.failed.push((id, label.into()));
        prefix
            .send(&block, 25 - index, &run.verdict.failed[index..], |_| Ok(()))
            .unwrap();
    }
    let lines = run.with_prefix(&prefix);
    assert!(
        shape::Shape::fits(&lines),
        "{} bytes",
        lines.join("\n").len() + 1
    );
    let verdict = lines.last().unwrap();
    for (id, label) in &run.verdict.failed {
        assert!(verdict.contains(&format!("{id} ({label})")));
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with(&format!("error[{id}]:")))
        );
    }
}
