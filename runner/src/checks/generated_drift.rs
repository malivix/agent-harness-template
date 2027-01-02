//! `generated-drift` (QM-96.generated, **Proposed**): each file `harness sync` generates equals
//! what it would write now (design D-2). The examined count is the number of generated files.
//! A file that guards something and was changed by hand is a finding. A file that is only older
//! than its source, or that holds instructions, is a note (`stale-is-no-fault`). A project with no `harness/policy.toml` has not set up
//! `harness sync`, and the step is skipped.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::checks::{CheckContext, CheckOutput};
use crate::exit::HarnessError;
use crate::record::Finding;

/// The measure of a finding.
pub const QM: &str = "QM-96.generated";

/// Runs the check.
///
/// # Errors
///
/// Returns the config error of a bad project or policy file.
pub fn run(ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    if !ctx.root.join(crate::policy::FILE).is_file() {
        return Ok(CheckOutput {
            expected: None,
            unread: Vec::new(),
            examined: 0,
            findings: Vec::new(),
            skipped: Some("no harness/policy.toml, so harness sync is not set up".to_owned()),
            note: None,
        });
    }
    // The trust-bearing keys render from the run's merge base (ruling R-80), so a branch that
    // edits them and regenerates CI or CODEOWNERS from its own copy drifts.
    let rendered = crate::sync::render_held(ctx.root, ctx.merge_base)?;
    let hint = rendered
        .runner_pin
        .as_deref()
        .and_then(crate::commands::revision_hint);
    let outputs = rendered.outputs;
    let mut unsettled = crate::sync::unsettled(ctx.root, &outputs)?;
    let recorded = crate::sync::recorded_in(ctx.root)?;
    let (mut edited, mut stale) = (Vec::new(), Vec::new());
    for path in crate::sync::drift(ctx.root, &outputs) {
        let is_edit = !GUARDS_NOTHING.contains(&path.as_str())
            && (unsettled.contains_key(&path) || !is_untouched(ctx, &path, &recorded)?);
        if is_edit {
            edited.push(path);
        } else {
            stale.push(path);
        }
    }
    let findings = edited
        .into_iter()
        .map(|path| Finding {
            promoted_warning: false,
            test_id: None,
            columns: None,
            qm: QM.to_owned(),
            path: Some(PathBuf::from(&path)),
            line: None,
            value: None,
            limit: None,
            message: drift_words(&path),
            // Sync never writes a file it keeps as the project's own.
            fix: match (&hint, unsettled.remove(&path)) {
                (Some(note), Some(fix)) => format!("{note}. {fix}"),
                (Some(note), None) => note.clone(),
                (None, Some(fix)) => fix,
                (None, None) => "run harness sync, then commit the result".to_owned(),
            },
        })
        .collect();
    let taken = crate::sync::codeowners::taken_away(ctx.root, &outputs)?;
    let stale = (!stale.is_empty()).then(|| {
        let runner = hint.map(|hint| format!("; {hint}"));
        format!(
            "{} {} from what `harness sync` writes. This blocks nothing. Run `harness \
                 sync`, then commit the result{}",
            stale.join(", "),
            if stale.len() == 1 {
                "differs"
            } else {
                "differ"
            },
            runner.unwrap_or_default()
        )
    });
    let notes: Vec<String> = stale.into_iter().chain(taken).collect();
    Ok(CheckOutput {
        expected: Some(outputs.len() as u64),
        unread: Vec::new(),
        examined: outputs.len() as u64,
        findings,
        skipped: None,
        note: (!notes.is_empty()).then(|| notes.join("; ")),
    })
}

/// The generated files with instructions for agents. No program obeys them.
const GUARDS_NOTHING: [&str; 2] = ["AGENTS.md", "CLAUDE.md"];

/// True when nobody changed the file `path` since it was accepted: it is the file of the merge
/// base. Without one, as on the default branch, it is what `harness/harness.lock` says that sync
/// wrote, and a file that never was written is new. A branch can write that lock itself, so there it proves nothing.
fn is_untouched(
    ctx: &CheckContext<'_>,
    path: &str,
    recorded: &BTreeMap<String, String>,
) -> Result<bool, HarnessError> {
    let now = std::fs::read(ctx.root.join(path)).ok();
    let Some(base) = ctx.merge_base else {
        let digest = now.map(|bytes| crate::scaffold::lock::digest(&bytes));
        return Ok(digest.as_ref() == recorded.get(path));
    };
    let before = crate::git::show(ctx.root, base, path)?;
    Ok(now == before.map(String::into_bytes))
}

/// The words for a file that somebody edited. The row `generated-equal-source` has the same ones,
/// so a run says it once.
pub(crate) fn drift_words(path: &str) -> String {
    format!("{path} differs from what `harness sync` writes")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::project::DEFAULTS;
    use crate::fixture::Fixture;

    const PROJECT: &str = "version = 1\n[project]\nname = \"demo\"\n[owner]\nlogin = \"owner\"\n\
                           [workspace]\nvcs = \"git\"\ndefault_branch = \"main\"\n\
                           [forge]\nkind = \"github\"\n[ci]\nsetup = []\n";

    #[test]
    fn wrong_build_preserves_drift_and_reports_the_render_pin() {
        let fixture = Fixture::new("generated_drift_revision");
        let pin = "b".repeat(64);
        let text = format!("{PROJECT}\n[harness]\nrunner_rev = '{pin}'\n");
        fixture.write(crate::config::project::FILE, &text);
        fixture.write(
            crate::policy::FILE,
            include_str!("../../../template/harness/policy.toml"),
        );
        fixture.git_init();
        let base = fixture.commit("pin the installer");
        fixture.write(".github/workflows/ci.yml", "on: push\n");
        fixture.write(
            crate::config::project::FILE,
            &text.replace(&pin, &"a".repeat(64)),
        );
        let output = run(&CheckContext {
            reading: None,
            project: &DEFAULTS,
            policy: &DEFAULTS,
            root: fixture.root(),
            merge_base: Some(&base),
            staged: false,
            ci: false,
            changed_files: &[],
            packages: &[],
            approval: None,
            place: crate::verify::plan::Place::Local,
        })
        .unwrap();
        let issue = output
            .findings
            .iter()
            .find(|f| f.path.as_deref() == Some(std::path::Path::new(".github/workflows/ci.yml")))
            .unwrap();
        assert!(
            issue.fix.contains(&"a".repeat(64)) && issue.fix.contains("runner"),
            "{}",
            issue.fix
        );
        let report =
            crate::commands::sync::run_in(fixture.root(), crate::commands::sync::Mode::Check)
                .unwrap();
        assert_eq!(report.code, crate::exit::ExitCode::Failed);
        assert!(
            report.lines().first().unwrap().contains(&"a".repeat(64)),
            "{:?}",
            report.lines().first()
        );
    }

    /// R-333: when the trusted copy sets `[ci] one_pr_changes`, a branch that edits `[ci]
    /// setup` and syncs passes in the same pull request, so the default branch has no gap
    /// between the key and the workflow. The repository of the runner stays held.
    #[test]
    fn one_pr_changes_render_the_branch_setup() {
        let fixture = Fixture::new("generated_drift_one_pr");
        let project = PROJECT.replace("setup = []", "setup = []\none_pr_changes = true");
        fixture.write(crate::config::project::FILE, &project);
        fixture.write(
            crate::policy::FILE,
            include_str!("../../../template/harness/policy.toml"),
        );
        fixture.git_init();
        fixture.commit("base");
        crate::sync::write(
            fixture.root(),
            &crate::sync::render(fixture.root()).unwrap(),
        )
        .unwrap();
        let base = fixture.commit("sync");
        fixture.branch("feat/x");
        let edited = project.replace("setup = []", "setup = [\"echo branch\"]");
        fixture.write(crate::config::project::FILE, &edited);
        let rendered = crate::sync::render(fixture.root()).unwrap();
        crate::sync::write(fixture.root(), &rendered).unwrap();
        let ci = std::fs::read_to_string(fixture.root().join(".github/workflows/ci.yml")).unwrap();
        assert!(ci.contains("      - run: \"echo branch\"\n"), "{ci}");
        fixture.commit("edit the CI setup and sync in one change");
        let context = |root| CheckContext {
            reading: None,
            project: &DEFAULTS,
            policy: &DEFAULTS,
            root,
            merge_base: Some(&base),
            staged: false,
            ci: true,
            changed_files: &[],
            packages: &[],
            approval: None,
            place: crate::verify::plan::Place::CiPullRequest,
        };
        let output = run(&context(fixture.root())).unwrap();
        assert!(output.findings.is_empty(), "{:?}", output.findings);
        // A branch can choose the version of the runner, never where it comes from.
        let evil = format!(
            "{edited}[harness]\ntemplate_repo = \"https://example.test/other\"\nrunner_rev = \"{}\"\n",
            "a".repeat(40)
        );
        fixture.write(crate::config::project::FILE, &evil);
        let held = crate::sync::render(fixture.root()).unwrap();
        let workflow = &held
            .iter()
            .find(|file| file.path == ".github/workflows/ci.yml")
            .unwrap()
            .text;
        assert!(!workflow.contains("example.test/other"), "{workflow}");
    }

    /// A branch that edits `[ci] setup` and writes the CI workflow from its own copy drifts
    /// from the render of the merge base's trusted keys (ruling R-80), even when the branch
    /// also repoints `[workspace] default_branch` at itself.
    #[test]
    fn ci_written_from_the_branch_keys_drifts() {
        let fixture = Fixture::new("generated_drift_trusted_keys");
        fixture.write(crate::config::project::FILE, PROJECT);
        fixture.write(
            crate::policy::FILE,
            include_str!("../../../template/harness/policy.toml"),
        );
        fixture.git_init();
        fixture.commit("base");
        crate::sync::write(
            fixture.root(),
            &crate::sync::render(fixture.root()).unwrap(),
        )
        .unwrap();
        let base = fixture.commit("sync");
        fixture.branch("feat/x");
        let edited = PROJECT
            .replace("setup = []", "setup = [\"echo branch\"]")
            .replace("default_branch = \"main\"", "default_branch = \"feat/x\"");
        fixture.write(crate::config::project::FILE, &edited);
        let ci = std::fs::read_to_string(fixture.root().join(".github/workflows/ci.yml"))
            .unwrap()
            .replace(
                "      - run: harness tools install",
                "      - run: \"echo branch\"\n      - run: harness tools install",
            );
        fixture.write(".github/workflows/ci.yml", &ci);
        fixture.commit("edit the CI setup on the branch");
        let output = run(&CheckContext {
            reading: None,
            project: &DEFAULTS,
            policy: &DEFAULTS,
            root: fixture.root(),
            merge_base: Some(&base),
            staged: false,
            ci: true,
            changed_files: &[],
            packages: &[],
            approval: None,
            place: crate::verify::plan::Place::CiPullRequest,
        })
        .unwrap();
        let paths: Vec<_> = output
            .findings
            .iter()
            .filter_map(|found| found.path.clone())
            .collect();
        assert_eq!(paths, [PathBuf::from(".github/workflows/ci.yml")]);
    }

    const DENY: &str = ".claude/settings.json";

    /// A synced project on `feat/x`, and the commit it left the default branch at.
    fn synced(name: &str) -> (Fixture, String) {
        let fixture = Fixture::new(name);
        fixture.write(crate::config::project::FILE, PROJECT);
        fixture.write(
            crate::policy::FILE,
            include_str!("../../../template/harness/policy.toml"),
        );
        fixture.git_init();
        fixture.commit("base");
        let outputs = crate::sync::render(fixture.root()).unwrap();
        crate::sync::write(fixture.root(), &outputs).unwrap();
        let mut lock = crate::scaffold::lock::Lock {
            version: 1,
            template_version: "0.0.0".to_owned(),
            packs: Vec::new(),
            files: Vec::new(),
        };
        for output in &outputs {
            lock.set(crate::scaffold::upgrade::generated(
                &output.path,
                &output.text,
            ));
        }
        lock.write(fixture.root()).unwrap();
        let base = fixture.commit("sync");
        fixture.branch("feat/x");
        (fixture, base)
    }

    fn judged(fixture: &Fixture, merge_base: Option<&str>) -> (Vec<String>, String) {
        let output = run(&CheckContext {
            reading: None,
            project: &DEFAULTS,
            policy: &DEFAULTS,
            root: fixture.root(),
            merge_base,
            staged: false,
            ci: true,
            changed_files: &[],
            packages: &[],
            approval: None,
            place: crate::verify::plan::Place::CiPullRequest,
        })
        .unwrap();
        let paths = output.findings.iter().filter_map(|own| own.path.clone());
        let paths = paths.map(|path| path.display().to_string()).collect();
        (paths, output.note.unwrap_or_default())
    }

    fn edit(fixture: &Fixture, path: &str, from: &str, to: &str) {
        let text = std::fs::read_to_string(fixture.root().join(path)).unwrap();
        assert!(text.contains(from), "{path}: {text}");
        fixture.write(path, &text.replacen(from, to, 1));
    }

    /// The source changed and nobody ran `harness sync`: the file still guards what it guarded.
    #[test]
    fn a_file_that_is_older_than_its_source_is_named_and_fails_nothing() {
        let (fixture, base) = synced("generated_drift_stale");
        edit(&fixture, crate::policy::FILE, "\"pkill|", "\"pkill-other|");
        for merge_base in [Some(base.as_str()), None] {
            let (failed, note) = judged(&fixture, merge_base);
            assert_eq!(failed, [""; 0], "{note}");
            assert!(
                note.contains(DENY) && note.contains("Run `harness sync`"),
                "{note}"
            );
        }
    }

    /// A new version of the harness can write one file more.
    #[test]
    fn a_file_that_never_was_there_is_named_and_fails_nothing() {
        let (fixture, _) = synced("generated_drift_new");
        std::fs::remove_file(fixture.root().join(DENY)).unwrap();
        let mut lock = crate::scaffold::lock::Lock::load(fixture.root())
            .unwrap()
            .unwrap();
        lock.files.retain(|entry| entry.path != DENY);
        lock.write(fixture.root()).unwrap();
        let without = fixture.commit("before that file");
        for merge_base in [Some(without.as_str()), None] {
            let (failed, note) = judged(&fixture, merge_base);
            assert_eq!(failed, [""; 0], "{note}");
            assert!(note.contains(DENY), "{note}");
        }
    }

    /// The last line that fits decides, so a line below the block can undo a line in it.
    #[test]
    fn a_line_below_the_owners_that_takes_a_path_away_is_named() {
        const OWNERS: &str = ".github/CODEOWNERS";
        let (fixture, base) = synced("generated_drift_owners");
        let text = std::fs::read_to_string(fixture.root().join(OWNERS)).unwrap();
        let note = |own: &str| {
            fixture.write(OWNERS, &format!("{text}{own}"));
            let (failed, note) = judged(&fixture, Some(&base));
            assert_eq!(failed, [""; 0], "{note}");
            note
        };
        for quiet in [
            "",
            "# a comment\n",
            "/guide/ @writer\n",
            "/harness/ @writer @owner\n",
        ] {
            assert_eq!(note(quiet), "", "{quiet:?}");
        }
        let taken = note("/guide/ @writer\n/harness/policy.toml @writer\n");
        assert_eq!(
            taken,
            "`/harness/policy.toml @writer` in .github/CODEOWNERS takes harness/policy.toml from \
             @owner: the last line that fits decides. Move it above the block of `harness sync`"
        );
        // Without an owner nobody has to agree. A path can be protected before a file is there.
        let all = note("/harness/\n*.yml @org/team\n");
        assert!(
            all.contains("`/harness/` in .github/CODEOWNERS takes harness/"),
            "{all}"
        );
        assert!(all.contains("`*.yml @org/team`"), "{all}");
        let nobody = note("/CODEOWNERS @writer\n");
        assert!(nobody.contains("takes CODEOWNERS from @owner"), "{nobody}");
    }

    /// Instructions guard nothing that a program holds, so also an edit by hand is only named.
    #[test]
    fn an_edit_of_the_instructions_is_named_and_fails_nothing() {
        let (fixture, base) = synced("generated_drift_text");
        edit(&fixture, "CLAUDE.md", "@AGENTS.md", "@OTHER.md");
        let (failed, note) = judged(&fixture, Some(&base));
        assert_eq!(failed, [""; 0], "{note}");
        assert!(
            note.contains("CLAUDE.md differs from what"),
            "one file: {note}"
        );
        edit(&fixture, crate::policy::FILE, "\"pkill|", "\"pkill-other|");
        let (_, several) = judged(&fixture, Some(&base));
        assert!(several.contains(" differ from what"), "{several}");
    }

    /// Neither a new digest in the lock nor a stale source hides an edit of a file that guards.
    #[test]
    fn an_edit_by_hand_of_a_file_that_guards_fails() {
        let (fixture, base) = synced("generated_drift_hand");
        edit(&fixture, crate::policy::FILE, "\"pkill|", "\"pkill-other|");
        edit(&fixture, DENY, "killall", "nothing");
        std::fs::remove_file(fixture.root().join(".github/workflows/ci.yml")).unwrap();
        let guards = [DENY, ".github/workflows/ci.yml"];
        for merge_base in [Some(base.as_str()), None] {
            let (failed, _) = judged(&fixture, merge_base);
            assert!(
                guards
                    .iter()
                    .all(|path| failed.iter().any(|own| own == path)),
                "{failed:?}"
            );
        }
        let edited = std::fs::read_to_string(fixture.root().join(DENY)).unwrap();
        let mut lock = crate::scaffold::lock::Lock::load(fixture.root())
            .unwrap()
            .unwrap();
        lock.set(crate::scaffold::upgrade::generated(DENY, &edited));
        lock.write(fixture.root()).unwrap();
        let (failed, _) = judged(&fixture, Some(&base));
        assert!(failed.iter().any(|own| own == DENY), "{failed:?}");
    }
}
