//! `test-lists` (QM-40): tests that a language's own test lister reports at the merge base and
//! no longer reports at the head. It is the language-neutral half of `test-integrity`: each
//! `[[test_list]]` of `harness/project.toml` names a command whose output lines are test names
//! (`pytest --collect-only -q`, `vitest list`, `go test -list .`).
//!
//! The check runs each command in its unit folder at the head and, at the same time, in a scratch
//! worktree at the merge base. A list that fails is made once more, with nothing beside it. A name
//! the merge base lists and the head does not is a finding. A unit folder the merge base does not
//! have is new and is skipped. `examined` is the count of names at the head. With no `[[test_list]]` or no merge base the step is skipped. So is a lister
//! that is not installed (but not one the change took out of `package.json`), or that cannot list the merge base, such as one whose code needs a
//! dependency the head dropped; the run then goes on, and the row says what was not compared.
//! Findings and a completed head count of zero take precedence over a skip.
//! The header keeps the reasons for any missing comparisons.
//!
//! A lister runs the copy a step runs: the project's own in `.venv` or `node_modules`, else
//! the pinned one, else the one on `PATH`. At the merge base it is the head's copy too.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use regex::Regex;

use crate::checks::inventory_checkout::{BaseCheckout, checkout};
use crate::checks::{CheckContext, CheckOutput};
use crate::config::project::TestList;
use crate::exit::HarnessError;
use crate::git;
use crate::record::Finding;
use crate::together;
use crate::verify::run_step::{Deadline, Listing};
use crate::verify::{run_step, uses};

/// The measure of a finding.
pub const QM: &str = "QM-40";

/// Runs the check.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a lister cannot run or fails, or git fails, and
/// [`HarnessError::Config`] for a bad `pattern`.
pub fn run(
    ctx: &CheckContext<'_>,
    check: &mut super::CheckRun,
) -> Result<CheckOutput, HarnessError> {
    // The trusted copy's lists (ruling R-28): a branch must not drop or narrow the lister
    // that grades it.
    let lists = &ctx.policy.test_list;
    if lists.is_empty() {
        return Ok(skipped("harness/project.toml has no [[test_list]]"));
    }
    let Some(base) = ctx.merge_base else {
        return Ok(skipped("no merge base to compare with"));
    };
    let commands = ListCommands::new(ctx.root, check)?;
    let Sides {
        head: at_head,
        base: at_base,
    } = Sides::list(&commands, lists, base, check.checkout.take());
    let (dir, at_base) = match at_base {
        Ok((dir, sides)) => (Ok(dir), sides),
        Err(error) => (Err(error), Vec::new()),
    };
    let own = dir.as_ref().ok().cloned();
    let output = compare(ctx, check, (&commands, base), (at_head, dir, at_base));
    let removed = own.map_or(Ok(()), |own| git::remove_checkout(ctx.root, &own));
    let output = output?;
    removed?;
    Ok(output)
}

/// What the lister of one side gave, `None` when it did not run.
type Side = Option<Result<Listed, HarnessError>>;

/// The lists of both sides. They are made at the same time, because each side has its own folder.
struct Sides {
    head: Vec<Side>,
    /// The checkout of the merge base and its lists.
    base: Result<(PathBuf, Vec<Side>), HarnessError>,
}

impl Sides {
    fn list(
        commands: &ListCommands<'_>,
        lists: &[TestList],
        base: &str,
        ready: Option<BaseCheckout>,
    ) -> Self {
        let side = |root: &Path| -> Vec<Side> {
            let folders = lists.iter().map(|list| (list, root.join(&list.path)));
            folders
                .map(|(list, folder)| folder.is_dir().then(|| names(commands, list, &folder)))
                .collect()
        };
        let at_base = || {
            let ready = ready.and_then(|ready| ready.take(base));
            let dir = ready.map_or_else(|| checkout(commands.root, base), Ok)?;
            let sides = side(&dir);
            Ok((dir, sides))
        };
        let (head, at_base) = together::both(|| side(commands.root), at_base);
        Self {
            head,
            base: at_base,
        }
    }
}

/// The first answer of a lister, or a second one when the first is a failure. The two sides ran at
/// the same time and can both use one thing outside, such as a port. Now nothing runs beside it.
fn settled(
    first: Side,
    again: impl FnOnce() -> Result<Listed, HarnessError>,
) -> Result<Listed, HarnessError> {
    match first {
        Some(Ok(listed @ (Listed::Names(_) | Listed::Missing))) => Ok(listed),
        Some(Ok(Listed::Failed(_)) | Err(_)) | None => again(),
    }
}

/// Compares the lists of both sides.
fn compare(
    ctx: &CheckContext<'_>,
    check: &mut super::CheckRun,
    (commands, base): (&ListCommands<'_>, &str),
    (at_head, dir, at_base): (Vec<Side>, Result<PathBuf, HarnessError>, Vec<Side>),
) -> Result<CheckOutput, HarnessError> {
    let deadline = check.deadline;
    let lists = &ctx.policy.test_list;
    let mut head = Vec::new();
    let mut skips = Vec::new();
    let mut findings = Vec::new();
    // Without a checkout of the merge base there is no list of it either.
    let at_base = at_base.into_iter().chain(std::iter::repeat_with(|| None));
    for ((list, first), before) in lists.iter().zip(at_head).zip(at_base) {
        let again = || names(commands, list, &ctx.root.join(&list.path));
        match settled(first, again)? {
            Listed::Names(names) => head.push((list, names, before)),
            Listed::Missing => skips.push(missing_head(
                ctx.root,
                base,
                list,
                lists.len(),
                &mut findings,
            )?),
            Listed::Failed(text) => {
                skips.push(format!(
                    "{} not compared, head list failed",
                    label(&list.unit)
                ));
                findings.push(not_listed(list, text));
            }
        }
    }
    if !findings.is_empty() {
        check.incomplete = Some("head test collection failed");
    }
    if head.is_empty() {
        return Ok(list_result(None, findings, &skips));
    }
    if let Some(limit) = deadline {
        limit.check()?;
    }
    let examined = head.iter().map(|(_, set, _)| set.len() as u64).sum();
    findings.extend(gone_names(commands, head, &dir?, &mut skips)?);
    Ok(list_result(Some(examined), findings, &skips))
}

/// Keep names short and on one line. Do not copy paths, arguments or command output.
fn label(name: &str) -> &str {
    if (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.@".contains(&c))
    {
        name
    } else {
        "[unnamed]"
    }
}

fn missing_head(
    root: &Path,
    base: &str,
    list: &TestList,
    count: usize,
    findings: &mut Vec<Finding>,
) -> Result<String, HarnessError> {
    let unit = label(&list.unit);
    if let Some(gone) = taken_out(root, base, list)? {
        findings.push(not_listed(
            list,
            format!("this change takes out {gone}, which lists the tests"),
        ));
        return Ok(format!("{unit} not compared, head tool removed"));
    }
    let missing = format!("{} is not installed", label(program(list)));
    if count == 1 {
        return Ok(missing);
    }
    Ok(format!("{unit} not compared, {missing}"))
}

/// No comparison (`None`) differs from a completed head list with zero names (HAR-09).
/// Keep the reason beside any finding or empty count so a skip cannot clear that verdict.
fn list_result(examined: Option<u64>, findings: Vec<Finding>, skips: &[String]) -> CheckOutput {
    let mut output = CheckOutput {
        examined: examined.unwrap_or_default(),
        findings,
        ..CheckOutput::default()
    };
    if !skips.is_empty() {
        let shown = skips.len().min(crate::verify::render::REPORT_SHOWN);
        let mut reason = skips[..shown].join("; ");
        if skips.len() > shown {
            reason = format!("{reason}; {} more not compared", skips.len() - shown);
        }
        if examined == Some(0) || !output.findings.is_empty() {
            output.note = Some(format!("partial lists: {reason}"));
        } else {
            output.skipped = Some(reason);
        }
    }
    output
}

/// The finding of a list that the head does not give.
fn not_listed(list: &TestList, message: String) -> Finding {
    Finding {
        promoted_warning: false,
        test_id: None,
        columns: None,
        qm: QM.to_owned(),
        path: Some(PathBuf::from(&list.path)),
        line: None,
        value: None,
        limit: None,
        message,
        fix: "fix the test collection, or change the [[test_list]] in harness/project.toml, \
              which the owner approves"
            .to_owned(),
    }
}

/// The entries of `package.json` that held the lister at `base` and hold it no more.
fn taken_out(root: &Path, base: &str, list: &TestList) -> Result<Option<String>, HarnessError> {
    let entries: Vec<String> = ["devDependencies", "dependencies"]
        .iter()
        .map(|table| format!("package.json#{table}.{}", program(list)))
        .collect();
    let now = std::fs::read_to_string(root.join(&list.path).join("package.json"));
    if now.is_ok_and(|text| text.contains(&format!("\"{}\"", program(list)))) {
        return Ok(None);
    }
    uses::lost(root, base, Some(&list.path), &entries)
}

/// The first word of the lister's `argv`.
fn program(list: &TestList) -> &str {
    list.argv.first().map_or("", String::as_str)
}

/// What a lister gave.
#[derive(Debug)]
enum Listed {
    /// The test names.
    Names(BTreeSet<String>),
    /// The program is not installed.
    Missing,
    /// It ran and failed; the text says how.
    Failed(String),
}

fn skipped(reason: &str) -> CheckOutput {
    CheckOutput {
        expected: None,
        unread: Vec::new(),
        examined: 0,
        findings: Vec::new(),
        skipped: Some(reason.to_owned()),
        note: None,
    }
}

/// The findings for each name the merge-base checkout at `base_dir` lists and `head` does not. Each
/// entry of `head` comes with the first answer at the merge base.
fn gone_names(
    commands: &ListCommands<'_>,
    head: Vec<(&TestList, BTreeSet<String>, Side)>,
    base_dir: &Path,
    skips: &mut Vec<String>,
) -> Result<Vec<Finding>, HarnessError> {
    let mut findings = Vec::new();
    for (list, now, before) in head {
        let folder = base_dir.join(&list.path);
        if !folder.is_dir() {
            skips.push(format!(
                "{} not compared, no unit folder at merge base",
                label(&list.unit)
            ));
            continue;
        }
        let before = match settled(before, || names(commands, list, &folder))? {
            Listed::Names(before) => before,
            Listed::Missing => {
                skips.push(format!(
                    "{} not compared, {} unavailable at merge base",
                    label(&list.unit),
                    label(program(list))
                ));
                continue;
            }
            Listed::Failed(text) => {
                skips.push(format!(
                    "{} not compared, the merge base does not list: {text}",
                    label(&list.unit)
                ));
                continue;
            }
        };
        for name in before.difference(&now) {
            findings.push(Finding {
                promoted_warning: false,
                test_id: None,
                columns: None,
                qm: QM.to_owned(),
                path: Some(PathBuf::from(&list.path)),
                line: None,
                value: None,
                limit: None,
                message: format!(
                    "test `{name}` of unit `{}` is listed at the merge base and not at the head",
                    list.unit
                ),
                fix: "restore the test, or say in a `Test-change:` trailer why it went. This row stays: the review decides"
                    .to_owned(),
            });
        }
    }
    Ok(findings)
}

/// The test names `list` prints in `folder`, with the programs of the checkout at `root`.
fn names(
    commands: &ListCommands<'_>,
    list: &TestList,
    folder: &Path,
) -> Result<Listed, HarnessError> {
    let pattern = match &list.pattern {
        Some(text) => Some(Regex::new(text).map_err(|error| HarnessError::Config {
            path: PathBuf::from("harness/project.toml"),
            line: None,
            message: format!("[[test_list]] `{}`: bad pattern: {error}", list.unit),
        })?),
        None => None,
    };
    let Some((program, args)) = list.argv.split_first() else {
        return Err(HarnessError::Config {
            path: PathBuf::from("harness/project.toml"),
            line: None,
            message: format!("[[test_list]] `{}` has an empty `argv`", list.unit),
        });
    };
    let path = run_step::project_bins_before(
        commands.env.clone(),
        (commands.root, &commands.root.join(&list.path)),
        program,
        commands.deadline,
    )?;
    let output = run_step::list_output(
        Command::new(run_step::resolve_program(program, &path))
            .args(args)
            .envs(&path)
            .env_remove("GH_TOKEN")
            .current_dir(folder),
        commands.deadline,
    )?;
    let output = match output {
        Listing::Output(output) => output,
        Listing::StartError(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Listed::Missing);
        }
        Listing::StartError(error) => {
            return Ok(Listed::Failed(format!(
                "{} did not run: {}",
                label(program),
                error.kind()
            )));
        }
    };
    if output.status != Some(0) {
        let cause = match output.status {
            Some(code) => format!("exit {code}"),
            None => "signal".to_owned(),
        };
        return Ok(Listed::Failed(format!(
            "{} failed ({cause})",
            label(program)
        )));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let found = text
        .lines()
        .filter_map(|line| match &pattern {
            Some(regex) => regex
                .captures(line)
                .and_then(|found| found.name("name"))
                .map(|name| name.as_str().to_owned()),
            None => Some(line.trim().to_owned()).filter(|name| !name.is_empty()),
        })
        .collect();
    Ok(Listed::Names(found))
}

/// The head checkout and pinned tool path stay the same for one comparison.
/// Resolve the unit directories and program again for each command.
struct ListCommands<'a> {
    root: &'a Path,
    env: run_step::Env,
    deadline: Option<Deadline>,
}

impl<'a> ListCommands<'a> {
    fn new(root: &'a Path, check: &super::CheckRun) -> Result<Self, HarnessError> {
        let tail = std::env::var_os("PATH").unwrap_or_default();
        let resolved;
        let tools_root = if let Some(main) = &check.tools_root {
            main
        } else {
            resolved = git::main_checkout_of(root)?;
            &resolved
        };
        let path = crate::config::tools::pinned_path(tools_root, &tail)?;
        Ok(Self {
            root,
            env: run_step::Env::from([("PATH".into(), path)]),
            deadline: check.deadline,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::project::{DEFAULTS, Project};
    use crate::fixture::Fixture;

    fn project() -> Project {
        let mut project = DEFAULTS.clone();
        project.test_list = vec![TestList {
            unit: "app".to_owned(),
            path: ".".to_owned(),
            argv: vec!["cat".to_owned(), "tests.txt".to_owned()],
            pattern: Some("^test (?P<name>\\S+)$".to_owned()),
        }];
        project
    }

    fn check(fixture: &Fixture, project: &Project, base: Option<&str>) -> CheckOutput {
        let context = CheckContext {
            reading: None,
            project,
            policy: project,
            root: fixture.root(),
            merge_base: base,
            staged: false,
            ci: false,
            changed_files: &[],
            packages: &[],
            approval: None,
            place: crate::verify::plan::Place::Local,
        };
        run(&context, &mut crate::checks::CheckRun::default()).unwrap()
    }

    #[test]
    fn inventory_preserves_a_language_checkout_in_use() {
        let fixture = Fixture::new("test_lists_active");
        fixture.git_init();
        fixture.write("tests.txt", "test a\ntest b\n");
        let base = fixture.commit("test: add a and b");
        fixture.write("tests.txt", "test a\n");
        let parent = fixture.root().join("target/harness-test-lists");
        let active = parent.join(&base);
        git::worktree_add(fixture.root(), &active, &base).unwrap();
        let marker = active.join("in-progress");
        std::fs::write(&marker, "other job").unwrap();
        let before = fixture.git(&["worktree", "list", "--porcelain"]);
        let output = check(&fixture, &project(), Some(&base));
        assert_eq!(output.findings.len(), 1);
        assert!(output.findings[0].message.contains("`b`"));
        assert_eq!(std::fs::read_to_string(marker).unwrap(), "other job");
        assert_eq!(fixture.git(&["worktree", "list", "--porcelain"]), before);
        assert_eq!(std::fs::read_dir(parent).unwrap().count(), 1);
    }

    #[test]
    fn a_test_the_head_no_longer_lists_is_a_finding() {
        let fixture = Fixture::new("test_lists_gone");
        fixture.git_init();
        fixture.write("tests.txt", "test a\ntest b\nnoise\n");
        let base = fixture.commit("test: add a and b");
        fixture.write("tests.txt", "test a\ntest c\n");
        let output = check(&fixture, &project(), Some(&base));
        assert_eq!(output.examined, 2);
        assert_eq!(output.findings.len(), 1);
        assert!(
            output.findings[0].message.contains("`b`"),
            "{:?}",
            output.findings
        );
    }

    /// The lists come from the trusted copy (ruling R-28): a branch that deletes its
    /// `[[test_list]]` is still checked against the merge base's lists.
    #[test]
    fn a_branch_that_deletes_its_test_list_is_still_checked() {
        let fixture = Fixture::new("test_lists_trusted");
        fixture.git_init();
        fixture.write("tests.txt", "test a\ntest b\n");
        let base = fixture.commit("test: add a and b");
        fixture.write("tests.txt", "test a\n");
        let trusted = project();
        let context = CheckContext {
            reading: None,
            project: &DEFAULTS,
            policy: &trusted,
            root: fixture.root(),
            merge_base: Some(&base),
            staged: false,
            ci: false,
            changed_files: &[],
            packages: &[],
            approval: None,
            place: crate::verify::plan::Place::Local,
        };
        let output = run(&context, &mut crate::checks::CheckRun::default()).unwrap();
        assert!(output.skipped.is_none(), "{:?}", output.skipped);
        assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
    }

    /// `test-lists` runs the pinned copy, not only one on `PATH`, and the project's own first.
    #[cfg(unix)]
    #[test]
    fn a_lister_is_found_where_a_step_finds_it() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = Fixture::new("test_lists_pinned");
        fixture.git_init();
        fixture.write("a.txt", "x\n");
        let base = fixture.commit("test: add a");
        let mut project = project();
        project.test_list[0].argv = vec!["fake-lister".to_owned()];
        assert_eq!(
            check(&fixture, &project, Some(&base)).skipped.as_deref(),
            Some("fake-lister is not installed")
        );
        for (folder, lister, names) in [
            (".harness/tools/bin", "fake-lister", "test a"),
            (".harness/tools/bin", "pytest", "test a"),
            (".venv/bin", "pytest", "test a\ntest b"),
        ] {
            project.test_list[0].argv = vec![lister.to_owned()];
            let path = format!("{folder}/{lister}");
            fixture.write(&path, &format!("#!/bin/sh\nprintf '{names}\\n'\n"));
            let full = fixture.root().join(&path);
            std::fs::set_permissions(full, std::fs::Permissions::from_mode(0o755)).unwrap();
            let output = check(&fixture, &project, Some(&base));
            assert_eq!(output.examined, names.lines().count() as u64);
            assert_eq!((output.findings, output.skipped), (Vec::new(), None));
        }
    }

    /// A change that takes the lister out of `package.json` is not a skip.
    #[test]
    fn a_lister_the_change_took_out_is_a_finding() {
        let fixture = Fixture::new("test_lists_taken_out");
        fixture.git_init();
        fixture.write("package.json", r#"{"devDependencies":{"fake-lister":"1"}}"#);
        let base = fixture.commit("feat: start");
        let mut project = project();
        project.test_list[0].argv = vec!["fake-lister".to_owned()];
        let before = check(&fixture, &project, Some(&base));
        assert!(before.skipped.is_some());
        fixture.write("package.json", "{}");
        let after = check(&fixture, &project, Some(&base));
        assert_eq!((after.examined, after.skipped), (0, None));
        assert!(after.findings[0].message.contains("package.json"));
    }

    /// A lister that fails does not stop the run: at the head it is a finding, and at the merge
    /// base the row is skipped with the reason.
    #[test]
    fn a_lister_that_fails_is_reported_and_not_an_abort() {
        let fixture = Fixture::new("test_lists_fails");
        fixture.git_init();
        fixture.write("a.txt", "x\n");
        let base = fixture.commit("test: add a");
        fixture.write("tests.txt", "test a\n");
        let reason = check(&fixture, &project(), Some(&base)).skipped.unwrap();
        assert!(reason.contains("merge base does not list"), "{reason}");
        std::fs::remove_file(fixture.root().join("tests.txt")).unwrap();
        let output = check(&fixture, &project(), Some(&base));
        assert_eq!((output.findings.len(), output.skipped), (1, None));
        assert_eq!(output.examined, 0, "nothing was compared");
    }

    /// Each list waits for the other one, so one after the other they would not end.
    #[test]
    fn both_sides_are_listed_at_the_same_time() {
        let fixture = Fixture::new("test_lists_both_sides");
        fixture.git_init();
        fixture.write("tests.txt", "test a\n");
        let base = fixture.commit("test: add a");
        let mut project = project();
        let on = fixture.root().join("target/on");
        std::fs::create_dir_all(&on).unwrap();
        let meet = format!(
            "touch '{0}'/$$; n=0; while [ $n -lt 400 ]; do \
             [ $(ls '{0}' | wc -l) = 2 ] && exec cat tests.txt; \
             n=$((n+1)); sleep 0.05; done; exit 1",
            on.display()
        );
        project.test_list[0].argv = ["sh", "-c", &meet].map(str::to_owned).to_vec();
        let output = check(&fixture, &project, Some(&base));
        assert_eq!((output.examined, output.findings), (1, Vec::new()));
        assert_eq!(output.skipped, None);
    }

    /// Only one of two copies gets a thing outside of both folders. That is no failure.
    #[test]
    fn a_list_that_fails_beside_the_other_one_is_made_again() {
        let fixture = Fixture::new("test_lists_again");
        fixture.git_init();
        fixture.write("tests.txt", "test a\ntest b\n");
        let base = fixture.commit("test: add a and b");
        fixture.write("tests.txt", "test a\n");
        let lock = fixture.root().join("target/port");
        std::fs::create_dir_all(fixture.root().join("target")).unwrap();
        let alone = format!(
            "mkdir '{0}' || exit 1; sleep 1; rmdir '{0}'; cat tests.txt",
            lock.display()
        );
        let mut project = project();
        project.test_list[0].argv = ["sh", "-c", &alone].map(str::to_owned).to_vec();
        let output = check(&fixture, &project, Some(&base));
        assert_eq!((output.examined, output.skipped), (1, None));
        assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
        assert!(output.findings[0].message.contains("`b`"));
        let left = fixture.root().join("target/harness-test-lists");
        assert_eq!(std::fs::read_dir(left).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn missing_base_lister_reports_the_uncompared_unit() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = Fixture::new("test_lists_missing_base");
        fixture.git_init();
        fixture.write("tests.txt", "test a\n");
        let base = fixture.commit("test: add a");
        let mut project = project();
        project.test_list[0].argv = vec!["once-lister".to_owned()];
        let path = ".harness/tools/bin/once-lister";
        // Its interpreter stands only in the folder of the head, so it cannot start elsewhere.
        fixture.write(path, "#!own/sh\ncat tests.txt\n");
        std::fs::create_dir(fixture.root().join("own")).unwrap();
        std::os::unix::fs::symlink("/bin/sh", fixture.root().join("own/sh")).unwrap();
        std::fs::set_permissions(
            fixture.root().join(path),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        let output = check(&fixture, &project, Some(&base));
        assert_eq!(output.examined, 1);
        assert_eq!(output.findings, Vec::new());
        let reason = output.skipped.expect("missing base list must not pass");
        assert!(
            reason.contains("app")
                && reason.contains("once-lister")
                && reason.contains("merge base"),
            "{reason}"
        );
    }

    #[test]
    fn failed_head_list_keeps_the_other_units_missing_tool() {
        let fixture = Fixture::new("test_lists_missing_head");
        fixture.git_init();
        fixture.write("package.json", "{}");
        let base = fixture.commit("test: start");
        let mut lists = project();
        lists.test_list.push(TestList {
            unit: "web".to_owned(),
            argv: vec!["missing-web-tool".to_owned()],
            ..lists.test_list[0].clone()
        });
        let output = check(&fixture, &lists, Some(&base));
        assert_eq!(output.examined, 0);
        assert_eq!(output.findings.len(), 1);
        let reason = output.note.expect("missing tool must stay visible");
        assert!(
            reason.contains("web not compared") && reason.contains("missing-web-tool"),
            "{reason}"
        );
    }

    #[test]
    fn new_unit_lists_the_head_without_claiming_a_base_comparison() {
        let fixture = Fixture::new("test_lists_new_unit");
        fixture.git_init();
        fixture.write("README.md", "old project");
        let base = fixture.commit("test: start");
        fixture.write("app/tests.txt", "test a\n");
        let mut lists = project();
        lists.test_list[0].path = "app".to_owned();
        let output = check(&fixture, &lists, Some(&base));
        assert_eq!(output.examined, 1);
        assert_eq!(output.findings, Vec::new());
        let reason = output.skipped.expect("no base unit to compare");
        assert!(
            reason.contains("app not compared") && reason.contains("folder"),
            "{reason}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn list_gap_summary_excludes_arguments_output_and_control_characters() {
        let fixture = Fixture::new("test_lists_private_report");
        fixture.git_init();
        fixture.write("tests.txt", "test keep\ntest gone\n");
        fixture.write(
            "diagnostic",
            &format!("\x1b[31m{}PRIVATE-LINE", "x".repeat(65536)),
        );
        let base = fixture.commit("test: start");
        fixture.write("tests.txt", "test keep\n");
        fixture.write("head", "now");
        let mut lists = project();
        lists.test_list.push(TestList {
            unit: "web\n\x1b[31mPRIVATE-UNIT".to_owned(),
            argv: [
                "sh",
                "-c",
                "if test -f head; then echo 'test web'; else cat diagnostic >&2; exit 4; fi",
                "PRIVATE-ARG",
            ]
            .map(str::to_owned)
            .to_vec(),
            ..lists.test_list[0].clone()
        });
        let result = check(&fixture, &lists, Some(&base));
        assert_eq!(result.findings.len(), 1);
        let note = result.note.unwrap();
        assert!(note.len() < 200);
        assert!(
            note.contains("merge base") && note.contains("exit 4"),
            "{note}"
        );
        assert!(!note.contains("PRIVATE") && !note.chars().any(char::is_control));
    }

    #[test]
    fn list_gaps_limit_the_header_and_count_the_remaining_units() {
        let fixture = Fixture::new("test_lists_many_gaps");
        fixture.git_init();
        fixture.write("package.json", "{}");
        let base = fixture.commit("test: start");
        let mut lists = project();
        lists.test_list = (0..13)
            .map(|id| TestList {
                unit: format!("unit-{id}"),
                argv: vec![format!("missing-{id}")],
                ..lists.test_list[0].clone()
            })
            .collect();
        let reason = check(&fixture, &lists, Some(&base)).skipped.unwrap();
        assert!(
            reason.contains("unit-9 not compared") && reason.ends_with("3 more not compared"),
            "{reason}"
        );
        assert!(!reason.contains("unit-10"));
    }

    #[test]
    fn no_list_or_no_merge_base_skips() {
        let fixture = Fixture::new("test_lists_skip");
        assert!(check(&fixture, &DEFAULTS, Some("abc")).skipped.is_some());
        assert!(check(&fixture, &project(), None).skipped.is_some());
    }
}
