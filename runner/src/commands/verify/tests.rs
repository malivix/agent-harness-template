//! The tests of the `verify` command, in their own file.

use super::builtin::{check_deadline, finish_check};
use super::default_branch::{SCAFFOLD_REASON, TargetBranch, first_run_reason};
use super::*;
use crate::checks::CheckEntry;
use crate::config::gates::PackageFilter;
use crate::exit::ExitCode;
use crate::fixture::Fixture;
use crate::verify::plan::Baseline;

fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

#[test]
fn gate_record_holds_tier_head_lines() {
    let fixture = Fixture::new("gate_record_holds_tier_head_lines");
    let lines = vec!["PASS      fmt: ok".to_owned(), "1 passed".to_owned()];
    let head = Some("b".repeat(40));
    let options = parse_options(&args(&["full", "--staged", "--step", "fmt"])).unwrap();
    gate_record(&options, (head.clone(), false), &lines, ExitCode::Failed)
        .write(fixture.root())
        .unwrap();
    let read = GateRecord::read(fixture.root()).unwrap().unwrap();
    assert_eq!(read.tier, "full");
    assert_eq!(read.head, head);
    assert!(!read.clean);
    assert_eq!(read.code, 1);
    assert_eq!(read.lines, lines);
    assert_eq!(read.steps, ["fmt"]);
    assert!(read.staged);
}

/// R-331: a `--skip` or `--shard` run checks only part of its tier. It records its skipped
/// steps and its shard, so no reader takes it for a whole tier, and it is partial, so it
/// moves no snapshot and writes no step results. A whole run records neither.
#[test]
fn a_skip_or_shard_run_records_itself_as_partial() {
    let lines = vec!["1 passed".to_owned()];
    let skip = parse_options(&args(&["full", "--ci", "--skip", "test-all"])).unwrap();
    let skipped = gate_record(&skip, (None, true), &lines, ExitCode::Success);
    assert!(skip.partial());
    assert_eq!(skipped.skip, ["test-all"]);
    assert_eq!(skipped.shard, None);
    let shard = parse_options(&args(&["full", "--ci", "--shard", "1/2"])).unwrap();
    let sharded = gate_record(&shard, (None, true), &lines, ExitCode::Success);
    assert!(shard.partial());
    assert_eq!(sharded.shard.as_deref(), Some("1/2"));
    let whole = parse_options(&args(&["full", "--ci"])).unwrap();
    let record = gate_record(&whole, (None, true), &lines, ExitCode::Success);
    assert!(!whole.partial());
    assert!(record.skip.is_empty() && record.shard.is_none());
    let text = serde_json::to_string(&record).unwrap();
    assert!(!text.contains("skip") && !text.contains("shard"), "{text}");
}

/// R-336: a `--pre-commit` run checks only part of its tier, so it is partial and its record
/// says so. A whole run leaves the key out.
#[test]
fn a_pre_commit_run_records_itself_as_partial() {
    let lines = vec!["1 passed".to_owned()];
    let quick = parse_options(&args(&["fast", "--staged", "--pre-commit"])).unwrap();
    assert!(quick.selection == Selection::PreCommit && quick.partial());
    let record = gate_record(&quick, (None, true), &lines, ExitCode::Success);
    assert_eq!(record.selection, Some(Selection::PreCommit));
    let text = serde_json::to_string(&record).unwrap();
    assert!(text.contains(r#""selection":"pre-commit""#), "{text}");
    let whole = parse_options(&args(&["fast"])).unwrap();
    assert!(whole.selection == Selection::Tier && !whole.partial());
    let whole_record = gate_record(&whole, (None, true), &lines, ExitCode::Success);
    let whole_text = serde_json::to_string(&whole_record).unwrap();
    assert!(!whole_text.contains("selection"), "{whole_text}");
}

#[test]
fn clean_at_end_sees_mid_run_changes() {
    let fixture = Fixture::new("clean_at_end_sees_mid_run_changes");
    fixture.git_init();
    fixture.write("README.md", "start\n");
    fixture.commit("start");
    let head = git::commit_of(fixture.root(), "HEAD").unwrap();
    assert!(clean_at_end(fixture.root(), (head.as_deref(), true)).unwrap());
    assert!(!clean_at_end(fixture.root(), (head.as_deref(), false)).unwrap());
    fixture.write("README.md", "edited\n");
    assert!(!clean_at_end(fixture.root(), (head.as_deref(), true)).unwrap());
    fixture.commit("mid run");
    assert!(!clean_at_end(fixture.root(), (head.as_deref(), true)).unwrap());
}

#[test]
fn parses_every_flag() {
    let options = parse_options(&args(&[
        "full",
        "--staged",
        "--ci",
        "--step",
        "fmt",
        "--step",
        "test",
        "--all-crates",
        "--report-only",
        "--from-base",
    ]))
    .unwrap();
    assert_eq!(options.tier, Tier::Full);
    assert!(options.staged && options.ci);
    assert_eq!(options.filter, ["fmt", "test"]);
    assert_eq!(options.crates, CrateScope::All);
    assert_eq!(options.rows, Rows::ReportOnly);
    assert_eq!(options.level, Level::FromBase);
    let plain = parse_options(&args(&["fast"])).unwrap();
    assert_eq!((plain.rows, plain.level), (Rows::Gate, Level::Top));
}

#[test]
fn bad_command_lines_are_usage() {
    for words in [
        &["--ci"][..],
        &["test", "--ci"][..],
        &["--shard", "1/2"][..],
        &["--from-base"][..],
        &["--staged", "fast"][..],
        &["fast", "slow"][..],
        &["fast", "--nope"][..],
        &["fast", "--step"][..],
        &["fast", "--step", "--ci"][..],
    ] {
        let error = parse_options(&args(words)).unwrap_err();
        assert_eq!(error.exit_code(), ExitCode::Usage, "{words:?}");
    }
}

/// With no tier, each word is a step of any tier.
#[test]
fn a_command_without_a_tier_names_steps() {
    let whole = parse_options(&[]).unwrap();
    assert!(whole.form == Form::One && !whole.partial() && !whole.names_steps());
    let named = parse_options(&args(&["test", "--rerun", "clippy", "--step", "fast"])).unwrap();
    assert_eq!(named.filter, ["test", "clippy", "fast"]);
    assert!(named.partial() && named.names_steps());
    let tier = parse_options(&args(&["fast", "--step", "test"])).unwrap();
    assert!(tier.form == Form::Tier && !tier.names_steps());
}

/// `--skip` and `--shard` parse; `--step` with `--skip`, a second `--shard` and a shard
/// outside `1..=n` or over 64 are usage errors.
#[test]
fn skip_and_shard_parse_and_refuse_bad_forms() {
    let options = parse_options(&args(&[
        "full", "--ci", "--skip", "test-all", "--skip", "lint", "--shard", "2/3",
    ]))
    .unwrap();
    assert_eq!(options.skip, ["test-all", "lint"]);
    assert_eq!(options.shard, Some((2, 3)));
    assert!(options.partial());
    assert!(!parse_options(&args(&["full"])).unwrap().partial());
    for words in [
        &["full", "--step", "a", "--skip", "b"][..],
        &["full", "--skip"][..],
        &["full", "--shard", "0/2"][..],
        &["full", "--shard", "3/2"][..],
        &["full", "--shard", "1/65"][..],
        &["full", "--shard", "2"][..],
        &["full", "--shard", "1/2", "--shard", "2/2"][..],
    ] {
        let error = parse_options(&args(words)).unwrap_err();
        assert_eq!(error.exit_code(), ExitCode::Usage, "{words:?}");
    }
}

fn shard_step(id: &str, shard_args: &[&str]) -> PlannedStep {
    let mut step = crate::config::gates::GatesFile::from_toml(&format!(
        "version = 1\n[repo]\ndefault_branch = \"main\"\n[[full]]\nid = \"{id}\"\n\
         program = \"cargo\"\nargs = [\"nextest\", \"run\"]\ntimeout_s = 30\n"
    ))
    .unwrap()
    .full
    .pop()
    .unwrap();
    step.shard_args = shard_args.iter().map(|arg| (*arg).to_owned()).collect();
    PlannedStep {
        step,
        verdict: Verdict::Run,
        gate_diff: false,
    }
}

/// A shard run adds each step's `shard_args`, with the shard and count filled in, and leaves
/// a step without them whole. A shard run with no such step is a usage error.
#[test]
fn a_shard_adds_the_shard_arguments() {
    let planned = vec![
        shard_step("test-all", &["--partition", "count:{shard}/{shards}"]),
        shard_step("other", &[]),
    ];
    let sharded = with_shard(planned.clone(), Some((2, 3))).unwrap();
    let args = |entry: &PlannedStep| match &entry.step.action {
        Action::Program { args, .. } => args.clone(),
        Action::Check(_) => Vec::new(),
    };
    assert_eq!(
        args(&sharded[0]),
        ["nextest", "run", "--partition", "count:2/3"]
    );
    assert_eq!(args(&sharded[1]), ["nextest", "run"]);
    assert_eq!(with_shard(planned.clone(), None).unwrap(), planned);
    let error = with_shard(vec![shard_step("other", &[])], Some((1, 2))).unwrap_err();
    assert_eq!(error.exit_code(), ExitCode::Usage);
}

#[test]
fn ci_place_reads_the_event_name() {
    let local = parse_options(&args(&["fast"])).unwrap();
    let ci = parse_options(&args(&["fast", "--ci"])).unwrap();
    assert_eq!(place(&local, Some("pull_request")), Place::Local);
    assert_eq!(place(&ci, Some("pull_request")), Place::CiPullRequest);
    assert_eq!(
        place(&ci, Some("pull_request_review")),
        Place::CiPullRequest
    );
    assert_eq!(place(&ci, Some("push")), Place::Ci);
    assert_eq!(place(&ci, None), Place::Ci);
}

#[test]
fn program_step_without_parser_is_config() {
    let step = Step {
        id: "fmt".to_owned(),
        action: Action::Program {
            program: "cargo".to_owned(),
            args: Vec::new(),
        },
        tool: None,
        env: std::collections::BTreeMap::new(),
        ci_env: std::collections::BTreeMap::new(),
        shard_args: Vec::new(),
        env_passthrough: Vec::new(),
        scope: crate::config::gates::Scope::Workspace,
        packages: PackageFilter::All,
        when_changed: Vec::new(),
        timeout_s: Some(30),
        defer_to_ci: false,
        report_only: false,
        pre_commit: crate::config::gates::PreCommit::Skip,
        reuse: crate::config::gates::PassReuse::Allowed,
        overlap: crate::config::gates::Overlap::Never,
        parse: crate::config::gates::ParseSpec::NONE,
        dir: None,
        uses: Vec::new(),
    };
    let removed = [PlannedStep {
        step: step.clone(),
        verdict: Verdict::Removed,
        gate_diff: true,
    }];
    // A removed step does not run, so the branch may delete its parser with it.
    check_parsers(&removed, &[]).unwrap();
    let planned = [PlannedStep {
        step,
        verdict: Verdict::Defer,
        gate_diff: false,
    }];
    let error = check_parsers(&planned, &[]).unwrap_err();
    assert_eq!(error.exit_code(), ExitCode::Config);
    assert!(
        error.to_string().contains("no parser for step fmt"),
        "{error}"
    );
}

#[test]
fn lib_filter_expands_only_library_crates() {
    let expansion = Expansion {
        packages: vec!["acme".to_owned(), "xtask".to_owned()],
        lib_packages: vec!["xtask".to_owned()],
        ..Expansion::default()
    };
    let words = args(&["test", "--doc", "{packages}"]);
    let lib = step_expansion(&expansion, PackageFilter::Lib);
    assert_eq!(expand(&words, &lib), ["test", "--doc", "-p", "xtask"]);
    let all = step_expansion(&expansion, PackageFilter::All);
    assert_eq!(
        expand(&words, &all),
        ["test", "--doc", "-p", "acme", "-p", "xtask"]
    );
}

#[test]
fn package_arg_renders_names_and_paths() {
    let expansion = Expansion {
        packages: vec!["api".to_owned(), "web".to_owned()],
        package_arg: vec!["--dir".to_owned(), "{path}".to_owned(), "{name}".to_owned()],
        package_dirs: vec![("api".to_owned(), "services/api".to_owned())],
        ..Expansion::default()
    };
    assert_eq!(
        expand(&args(&["lint", "{packages}"]), &expansion),
        [
            "lint",
            "--dir",
            "services/api",
            "api",
            "--dir",
            "web",
            "web"
        ]
    );
}

#[test]
fn changed_units_is_an_alias_of_changed_crates() {
    let file = GatesFile::from_toml(
        "version = 1\n[repo]\ndefault_branch = \"main\"\n[[fast]]\nid = \"t\"\nprogram = \"x\"\n\
         timeout_s = 5\nscope = \"changed-units\"\n",
    )
    .unwrap();
    assert_eq!(
        file.fast[0].scope,
        crate::config::gates::Scope::ChangedCrates
    );
}

#[test]
fn placeholders_expand_as_whole_arguments() {
    let expansion = Expansion {
        packages: vec!["a".to_owned(), "b".to_owned()],
        core_packages: vec!["c".to_owned()],
        diff_file: Some(PathBuf::from("/run/diff.patch")),
        ..Expansion::default()
    };
    let words = args(&["test", "{packages}", "{core_packages}", "{diff_file}"]);
    assert_eq!(
        expand(&words, &expansion),
        ["test", "-p", "a", "-p", "b", "-p", "c", "/run/diff.patch"]
    );
    assert_eq!(
        expand(&args(&["{packages}"]), &Expansion::default()),
        Vec::<String>::new()
    );
}

fn context(root: &Path) -> CheckContext<'_> {
    CheckContext {
        reading: None,
        project: &crate::config::project::DEFAULTS,
        policy: &crate::config::project::DEFAULTS,
        root,
        merge_base: None,
        staged: false,
        ci: false,
        changed_files: &[],
        packages: &[],
        approval: None,
        place: crate::verify::plan::Place::Local,
    }
}

fn input<'a>(
    root: &'a Path,
    planned: &'a [PlannedStep],
    context: &'a CheckContext<'a>,
    quality: &'a QualityFile,
    registry: &'a [CheckEntry],
) -> RunInput<'a> {
    RunInput {
        root,
        tools_root: root,
        run_dir: root,
        planned,
        context,
        quality,
        registry,
        parsers: &[],
        parent_env: &[],
        place: Place::Local,
        expansion: &EMPTY,
        deadline: None,
        started: Instant::now(),
        gate_diff_reason: SCAFFOLD_REASON,
        unpinned: &NO_NOTES,
        report_only: false,
        report_steps: &[],
        reuse: None,
    }
}

static NO_NOTES: pins::Unpinned = pins::Unpinned::new();

static EMPTY: Expansion = Expansion {
    packages: Vec::new(),
    lib_packages: Vec::new(),
    core_packages: Vec::new(),
    diff_file: None,
    package_arg: Vec::new(),
    package_dirs: Vec::new(),
};

fn check_step(id: &str, verdict: Verdict) -> PlannedStep {
    PlannedStep {
        step: Step {
            id: id.to_owned(),
            action: Action::Check(id.to_owned()),
            tool: None,
            env: std::collections::BTreeMap::new(),
            ci_env: std::collections::BTreeMap::new(),
            shard_args: Vec::new(),
            env_passthrough: Vec::new(),
            scope: crate::config::gates::Scope::Workspace,
            packages: PackageFilter::All,
            when_changed: Vec::new(),
            timeout_s: None,
            defer_to_ci: false,
            report_only: false,
            pre_commit: crate::config::gates::PreCommit::Skip,
            reuse: crate::config::gates::PassReuse::Allowed,
            overlap: crate::config::gates::Overlap::Never,
            parse: crate::config::gates::ParseSpec::NONE,
            dir: None,
            uses: Vec::new(),
        },
        verdict,
        gate_diff: false,
    }
}

#[expect(clippy::unnecessary_wraps, reason = "a CheckFn returns a Result")]
fn two_examined(
    _: &CheckContext<'_>,
    _: &mut crate::checks::CheckRun,
) -> Result<crate::checks::CheckOutput, HarnessError> {
    Ok(crate::checks::CheckOutput {
        examined: 2,
        findings: Vec::new(),
        ..crate::checks::CheckOutput::default()
    })
}

#[test]
fn run_with_every_step_skipped_passes() {
    let fixture = Fixture::new("run_with_every_step_skipped_passes_and_records");
    let quality = QualityFile::from_toml("version = 1\n").unwrap();
    let planned = [
        check_step("a", Verdict::Skip("no merge base".to_owned())),
        check_step("b", Verdict::Skip("no crate changed".to_owned())),
    ];
    let context = context(fixture.root());
    let result = run_steps(&input(fixture.root(), &planned, &context, &quality, &[])).unwrap();
    let (lines, code) = render::render(&result.rows, fixture.root());
    assert_eq!(code, ExitCode::Success);
    let last = lines.last().unwrap();
    assert!(
        last.starts_with("0 passed, 0 failed, 0 unknown, 0 deferred, 2 skipped."),
        "{last}"
    );
    let record = std::fs::read_to_string(fixture.root().join("target/quality/a.json")).unwrap();
    assert!(record.contains("\"skipped\""), "{record}");
}

/// A removed step gets its `GATE-DIFF` row only: it neither runs nor writes a record.
#[test]
fn removed_step_prints_only_its_gate_diff_row() {
    let fixture = Fixture::new("removed_step_prints_only_its_gate_diff_row");
    let quality = QualityFile::from_toml("version = 1\n").unwrap();
    let mut gone = check_step("gone", Verdict::Removed);
    gone.gate_diff = true;
    let planned = [gone];
    let context = context(fixture.root());
    // The registry is empty, so running the step would be a config error.
    let result = run_steps(&input(fixture.root(), &planned, &context, &quality, &[])).unwrap();
    let kinds: Vec<RowKind> = result.rows.iter().map(|row| row.kind).collect();
    assert_eq!(kinds, [RowKind::GateDiff]);
    assert_eq!(result.walls, []);
    assert!(!fixture.root().join("target/quality/gone.json").exists());
}

#[test]
fn report_only_rows_never_fail() {
    let row = |kind: RowKind, summary: &str| Row {
        report_findings: None,
        did_not_finish: false,
        id: "demo".to_owned(),
        kind,
        lines: vec![summary.to_owned(), "detail".to_owned()],
    };
    let rows = as_reports(vec![
        row(RowKind::Fail, "exited with 1"),
        row(RowKind::Unknown, "examined nothing"),
        row(RowKind::Report, "2 findings"),
    ]);
    let kinds: Vec<RowKind> = rows.iter().map(|each| each.kind).collect();
    assert_eq!(kinds, [RowKind::Report; 3]);
    assert_eq!(rows[0].lines, ["was FAIL: exited with 1"]);
    assert_eq!(rows[1].lines, ["was UNKNOWN: examined nothing"]);
    assert_eq!(rows[2].lines, ["2 findings", "detail"]);
    assert_eq!(
        render::render(&rows, Path::new("logs")).1,
        ExitCode::Success
    );
}

#[test]
fn reviews_are_read_only_for_approval_checks() {
    assert!(reads_approval(&[check_step(
        "protected-diff",
        Verdict::Run
    )]));
    assert!(reads_approval(&[
        check_step("layers", Verdict::Run),
        check_step("protected-diff", Verdict::Run),
    ]));
    assert!(!reads_approval(&[check_step("layers", Verdict::Run)]));
    // `commits` ends its range at the checked pull request head, not GitHub's test merge.
    assert!(reads_approval(&[check_step("commits", Verdict::Run)]));
    assert!(!reads_approval(&[check_step(
        "protected-diff",
        Verdict::Defer
    )]));
    assert!(!reads_approval(&[check_step(
        "protected-diff",
        Verdict::Skip("no merge base".to_owned())
    )]));
    assert!(!reads_approval(&[check_step(
        "test-integrity",
        Verdict::Run
    )]));
}

#[test]
fn github_is_read_only_for_review_checks() {
    // `commits` needs only the checked head, which git and the event file give.
    assert!(!needs_github(&[check_step("commits", Verdict::Run)]));
    assert!(!needs_github(&[
        check_step("commits", Verdict::Run),
        check_step("protected-diff", Verdict::Defer),
        check_step("test-integrity", Verdict::Run),
    ]));
    assert!(needs_github(&[
        check_step("commits", Verdict::Run),
        check_step("protected-diff", Verdict::Run),
    ]));
}

/// The vars of a pull request run checked out at `sha`, with the event file at `event` and a
/// repository that `gh` cannot read.
fn pull_run_vars(sha: &str, event: &Path) -> Vec<(OsString, OsString)> {
    [
        ("GITHUB_REF", OsString::from("refs/pull/7/merge")),
        (
            "GITHUB_REPOSITORY",
            OsString::from("example-owner.invalid/no-such-repo"),
        ),
        ("GITHUB_SHA", OsString::from(sha)),
        ("GITHUB_EVENT_PATH", event.as_os_str().to_owned()),
    ]
    .into_iter()
    .map(|(key, value)| (OsString::from(key), value))
    .collect()
}

#[test]
fn fast_ci_run_reads_the_head_without_github() {
    let fixture = Fixture::new("fast_ci_run_reads_the_head_without_github");
    fixture.write("a.txt", "a\n");
    fixture.git_init();
    fixture.commit("base");
    let head = fixture.git(&["rev-parse", "HEAD"]).trim().to_owned();
    fixture.write(
        "event.json",
        &format!("{{\"pull_request\": {{\"number\": 7, \"head\": {{\"sha\": \"{head}\"}}}}}}"),
    );
    let vars = pull_run_vars(&head, &fixture.root().join("event.json"));
    let commits = [check_step("commits", Verdict::Run)];
    let expected = checks::Approval {
        reviews: Vec::new(),
        owners: crate::github::CodeOwners::default(),
        head: Ok(head),
    };
    let options = parse_options(&args(&["fast", "--ci"])).unwrap();
    // Only the head read can give this offline: the full read asks `gh` for the reviews first.
    assert_eq!(
        approval_of(fixture.root(), &vars, None, &commits, &options).unwrap(),
        Some(expected)
    );
    let layers = [check_step("layers", Verdict::Run)];
    assert_eq!(
        approval_of(fixture.root(), &vars, None, &layers, &options).unwrap(),
        None
    );
}

#[test]
fn check_step_runs_in_process() {
    let fixture = Fixture::new("check_step_runs_in_process_with_a_log_and_gate_diff_row");
    let quality = QualityFile::from_toml("version = 1\n").unwrap();
    let registry = [CheckEntry {
        id: "demo",
        run: two_examined,
        harness: true,
        needs_merge_base: false,
    }];
    let mut planned = [check_step("demo", Verdict::Run)];
    planned[0].gate_diff = true;
    let context = context(fixture.root());
    let run = input(fixture.root(), &planned, &context, &quality, &registry);
    let result = run_steps(&run).unwrap();
    let kinds: Vec<RowKind> = result.rows.iter().map(|row| row.kind).collect();
    assert_eq!(kinds, [RowKind::Pass, RowKind::GateDiff]);
    assert!(fixture.root().join("demo.log").exists());
    assert_eq!(
        render::render(&result.rows, fixture.root()).1,
        ExitCode::Success
    );
}

fn sleeping(
    _: &CheckContext<'_>,
    check: &mut checks::CheckRun,
) -> Result<crate::checks::CheckOutput, HarnessError> {
    std::thread::sleep(Duration::from_millis(1300));
    two_examined(&context(Path::new(".")), check)
}

#[test]
fn check_past_the_deadline_fails_with_timeout() {
    let fixture = Fixture::new("check_past_the_deadline_fails_with_timeout");
    let quality = QualityFile::from_toml("version = 1\n").unwrap();
    let registry = [CheckEntry {
        id: "slow",
        run: sleeping,
        harness: false,
        needs_merge_base: false,
    }];
    let planned = [check_step("slow", Verdict::Run)];
    let context = context(fixture.root());
    let mut run = input(fixture.root(), &planned, &context, &quality, &registry);
    run.deadline = Some(Duration::from_secs(1));
    let result = run_steps(&run).unwrap();
    assert_eq!(result.rows[0].kind, RowKind::Fail);
    assert!(
        result.rows[0].lines[0].contains("timeout"),
        "{:?}",
        result.rows[0].lines
    );
}

#[test]
fn deferred_step_writes_a_skipped_record() {
    let fixture = Fixture::new("deferred_step_writes_a_skipped_record");
    let quality = QualityFile::from_toml("version = 1\n").unwrap();
    let planned = [check_step("later", Verdict::Defer)];
    let context = context(fixture.root());
    run_steps(&input(fixture.root(), &planned, &context, &quality, &[])).unwrap();
    let record = std::fs::read_to_string(fixture.root().join("target/quality/later.json")).unwrap();
    assert!(record.contains("\"skipped\""), "{record}");
}

#[test]
fn no_merge_base_selects_every_crate() {
    let workspace = [
        crates::Crate {
            name: "a".to_owned(),
            dir: PathBuf::from("a"),
            deps: Vec::new(),
            has_lib: true,
        },
        crates::Crate {
            name: "b".to_owned(),
            dir: PathBuf::from("b"),
            deps: Vec::new(),
            has_lib: true,
        },
    ];
    let changed = [PathBuf::from("a/src/lib.rs")];
    assert_eq!(
        select_packages(
            (Path::new("."), &workspace[..]),
            CrateScope::Changed,
            None,
            &changed,
            &crate::config::project::DEFAULTS
        ),
        ["a", "b"]
    );
    assert_eq!(
        select_packages(
            (Path::new("."), &workspace[..]),
            CrateScope::Changed,
            Some("abc"),
            &changed,
            &crate::config::project::DEFAULTS
        ),
        ["a"]
    );
    assert_eq!(
        select_packages(
            (Path::new("."), &workspace[..]),
            CrateScope::All,
            Some("abc"),
            &[],
            &crate::config::project::DEFAULTS
        ),
        ["a", "b"]
    );
}

const GATES: &str = "version = 1\n[repo]\ndefault_branch = \"main\"\n\
                     [[fast]]\nid = \"fmt\"\nprogram = \"cargo\"\ntimeout_s = 30\n";

/// A repository with `harness/` files on `main` and a feature branch.
fn repository(name: &str, gates: &str) -> Fixture {
    let fixture = Fixture::new(name);
    fixture.git_init();
    fixture.write("harness/gates.toml", gates);
    fixture.write("harness/quality.toml", "version = 1\n");
    fixture.commit("base");
    fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
    fixture.write("README.md", "change\n");
    fixture.commit("change");
    fixture
}

fn vars(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
    pairs
        .iter()
        .map(|(name, value)| (OsString::from(name), OsString::from(value)))
        .collect()
}

#[test]
fn shallow_clone_with_ci_is_config() {
    let source = repository("shallow_clone_with_ci_is_config_source", GATES);
    let clone = Fixture::new("shallow_clone_with_ci_is_config_clone");
    let url = format!("file://{}", source.root().display());
    clone.git(&[
        "clone", "--quiet", "--depth", "1", "--branch", "feat/x", &url, ".",
    ]);
    let options = parse_options(&args(&["fast", "--ci"])).unwrap();
    let event = vars(&[
        ("GITHUB_EVENT_NAME", "pull_request"),
        ("GITHUB_BASE_REF", "main"),
    ]);
    let error = run_in(clone.root(), &options, &event, Instant::now()).unwrap_err();
    assert_eq!(error.exit_code(), ExitCode::Config, "{error}");
    assert!(
        error.to_string().contains("fetch the full history"),
        "{error}"
    );
}

fn local_reason(root: &Path, name: &str) -> Result<Option<String>, HarnessError> {
    let target = default_name(root, name, Place::Local, &[])?;
    let commit = git::branch_tip(root, target.name())?;
    first_run_reason(root, &target, commit.as_ref())
}

#[test]
fn default_branch_from_origin_head_may_be_checked_out() {
    let source = repository("default_branch_from_origin_head_source", GATES);
    source.git(&["switch", "--quiet", "main"]);
    let clone = Fixture::new("default_branch_from_origin_head_clone");
    let url = format!("file://{}", source.root().display());
    clone.git(&["clone", "--quiet", &url, "."]);
    assert_eq!(clone.git(&["symbolic-ref", "--short", "HEAD"]), "main");
    assert_eq!(
        default_name(clone.root(), "main", Place::Local, &[])
            .unwrap()
            .name(),
        "main"
    );
    clone.git(&["switch", "--quiet", "--detach", "HEAD"]);
    assert_eq!(
        default_name(clone.root(), "main", Place::Local, &[])
            .unwrap()
            .name(),
        "main"
    );
}

/// Ruling R-16: a local run whose default branch is the current branch is a first run
/// against an empty base, where it used to be a config error.
#[test]
fn default_branch_equal_to_current_branch_is_a_first_run() {
    let fixture = repository("default_branch_equal_to_current_branch_is_config", GATES);
    fixture.git(&["switch", "--quiet", "main"]);
    assert_eq!(
        default_name(fixture.root(), "main", Place::Local, &[])
            .unwrap()
            .name(),
        "main"
    );
    let reason = local_reason(fixture.root(), "main").unwrap();
    let reason = reason.expect("a first run");
    assert!(reason.contains("current branch"), "{reason}");
    assert_eq!(
        default_name(fixture.root(), "trunk", Place::Local, &[])
            .unwrap()
            .name(),
        "trunk"
    );
    assert_eq!(local_reason(fixture.root(), "trunk").unwrap(), None);
}

fn policy_at(root: &Path, name: &str) -> DefaultPolicy {
    DefaultPolicy::load(root, name.to_owned(), git::branch_tip(root, name).unwrap()).unwrap()
}

#[test]
fn default_copy_names_its_kind() {
    let fixture = repository("default_copy_names_its_kind", GATES);
    match policy_at(fixture.root(), "main").copy {
        DefaultCopy::Found(file) => assert_eq!(file.fast[0].id, "fmt"),
        copy @ (DefaultCopy::Mismatch(_) | DefaultCopy::Scaffold | DefaultCopy::NoRef) => {
            panic!("expected the default copy, got {copy:?}")
        }
    }
    assert!(matches!(
        policy_at(fixture.root(), "trunk").copy,
        DefaultCopy::NoRef
    ));
    let other = repository(
        "default_copy_names_its_kind_mismatch",
        &GATES.replace("\"main\"", "\"trunk\""),
    );
    let copy = policy_at(other.root(), "main").copy;
    assert!(matches!(copy, DefaultCopy::Mismatch(_)), "{copy:?}");
    assert!(
        copy.reason("main").contains("trunk"),
        "{}",
        copy.reason("main")
    );
    let bare = Fixture::new("default_copy_names_its_kind_scaffold");
    bare.git_init();
    bare.write("README.md", "x\n");
    bare.commit("base");
    assert!(matches!(
        policy_at(bare.root(), "main").copy,
        DefaultCopy::Scaffold
    ));
}

/// A branch may delete a check and its step, so the default copy may name a check this build
/// lacks. It still loads, and the step shows as removed.
#[test]
fn default_copy_may_name_a_deleted_check() {
    let gates = format!("{GATES}[[fast]]\nid = \"gone\"\ncheck = \"acme-deleted-check\"\n");
    let fixture = repository("default_copy_may_name_a_deleted_check", &gates);
    match policy_at(fixture.root(), "main").copy {
        DefaultCopy::Found(file) => assert_eq!(file.fast[1].id, "gone"),
        copy @ (DefaultCopy::Mismatch(_) | DefaultCopy::Scaffold | DefaultCopy::NoRef) => {
            panic!("expected the default copy, got {copy:?}")
        }
    }
}

/// The repository of [`repository`], detached at the tip of `feat/x`, whose own gates file
/// names `feat/x` as the default branch.
fn self_naming(name: &str) -> Fixture {
    let fixture = repository(name, GATES);
    fixture.write(
        "harness/gates.toml",
        &GATES.replace("\"main\"", "\"feat/x\""),
    );
    fixture.commit("name itself");
    fixture.git(&["switch", "--quiet", "--detach", "HEAD"]);
    fixture
}

fn config_text(result: Result<TargetBranch, HarnessError>) -> String {
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), ExitCode::Config, "{error}");
    error.to_string()
}

#[test]
fn ci_pull_request_without_base_ref_is_config() {
    let fixture = self_naming("ci_pull_request_without_base_ref_is_config");
    let text = config_text(default_name(
        fixture.root(),
        "feat/x",
        Place::CiPullRequest,
        &[],
    ));
    assert!(text.contains("GITHUB_BASE_REF"), "{text}");
}

#[test]
fn ci_pull_request_uses_base_ref() {
    let fixture = self_naming("ci_pull_request_uses_base_ref");
    let name = default_name(
        fixture.root(),
        "feat/x",
        Place::CiPullRequest,
        &[("GITHUB_BASE_REF".into(), "main".into())],
    );
    assert_eq!(name.unwrap().name(), "main");
}

#[test]
fn ci_push_without_origin_head_is_config() {
    let fixture = repository("ci_push_without_origin_head_is_config", GATES);
    let text = config_text(default_name(fixture.root(), "main", Place::Ci, &[]));
    assert!(text.contains("no default branch"), "{text}");
}

/// Ruling R-16: a self-naming file makes a local run a first run, which trusts no default
/// copy, where it used to be a config error.
#[test]
fn local_detached_self_naming_file_is_a_first_run() {
    let fixture = self_naming("local_detached_self_naming_file_is_config");
    let reason = local_reason(fixture.root(), "feat/x").unwrap();
    let text = reason.expect("a first run");
    assert!(text.contains("HEAD"), "{text}");
}

/// Ruling R-16, as above, for a default branch at `HEAD`'s second parent.
#[test]
fn file_name_at_head_second_parent_is_a_first_run() {
    let fixture = repository("file_name_at_head_second_parent_is_config", GATES);
    fixture.git(&["switch", "--quiet", "-c", "side"]);
    fixture.write("side.md", "side\n");
    fixture.commit("side");
    fixture.git(&["switch", "--quiet", "feat/x"]);
    fixture.git(&["merge", "--quiet", "--no-ff", "--no-edit", "side"]);
    let reason = local_reason(fixture.root(), "side").unwrap();
    let text = reason.expect("a first run");
    assert!(text.contains("second parent"), "{text}");
}

#[test]
fn run_on_the_default_branch_checks_every_crate() {
    let source = repository("run_on_the_default_branch_source", GATES);
    source.git(&["switch", "--quiet", "main"]);
    source.write("main.md", "second\n");
    source.commit("second on main");
    let clone = Fixture::new("run_on_the_default_branch_clone");
    let url = format!("file://{}", source.root().display());
    clone.git(&["clone", "--quiet", &url, "."]);
    let name = default_name(clone.root(), "main", Place::Local, &[]).unwrap();
    let found = git::merge_base(clone.root(), name.name()).unwrap();
    assert!(found.is_some(), "main shares its own tip");
    let merge_base = effective_merge_base(clone.root(), found, None).unwrap();
    assert_eq!(merge_base, None);
    let workspace = [
        crates::Crate {
            name: "a".to_owned(),
            dir: PathBuf::from("a"),
            deps: Vec::new(),
            has_lib: true,
        },
        crates::Crate {
            name: "b".to_owned(),
            dir: PathBuf::from("b"),
            deps: Vec::new(),
            has_lib: true,
        },
    ];
    let packages = select_packages(
        (Path::new("."), &workspace[..]),
        CrateScope::Changed,
        merge_base.as_deref(),
        &[],
        &crate::config::project::DEFAULTS,
    );
    assert_eq!(packages, ["a", "b"]);
    let gates = GatesFile::from_toml(
        "version = 1\n[repo]\ndefault_branch = \"main\"\n[[fast]]\nid = \"test\"\n\
         program = \"cargo\"\nscope = \"changed-crates\"\nwhen_changed = [\"docs/**\"]\n\
         timeout_s = 60\n",
    )
    .unwrap();
    let planned = plan::plan(&PlanInput {
        root: Path::new("."),
        uses_base: None,
        tier: Tier::Fast,
        branch: &gates,
        baseline: Baseline::Default(&gates),
        registry: &[],
        filter: &[],
        skip: &[],
        selection: crate::verify::plan::Selection::Tier,
        changed_files: &[],
        packages: &packages,
        lib_packages: &packages,
        merge_base: merge_base.as_deref(),
        history: History::DefaultTip,
        crates: CrateScope::Changed,
        place: Place::Local,
    })
    .unwrap();
    assert_eq!(planned[0].verdict, Verdict::Run);
}

/// The shipped quality file, the default-branch copy of the stage tests.
const SHIPPED_QUALITY: &str = include_str!("../../../tests/data/roundtrip/harness/quality.toml");

/// The shipped quality file with the row of `qm` set to `stage = "report"`.
fn demoted(qm: &str) -> String {
    let at = SHIPPED_QUALITY.find(&format!("qm = \"{qm}\"\n")).unwrap();
    let (head, tail) = SHIPPED_QUALITY.split_at(at);
    format!(
        "{head}{}",
        tail.replacen("stage = \"gate\"", "stage = \"report\"", 1)
    )
}

#[expect(clippy::unnecessary_wraps, reason = "a CheckFn returns a Result")]
fn qm_108_finding(
    _: &CheckContext<'_>,
    _: &mut crate::checks::CheckRun,
) -> Result<crate::checks::CheckOutput, HarnessError> {
    Ok(one_finding("QM-108"))
}

fn one_finding(qm: &str) -> crate::checks::CheckOutput {
    crate::checks::CheckOutput {
        examined: 1,
        findings: vec![crate::record::Finding {
            qm: qm.to_owned(),
            path: Some(PathBuf::from("harness/quality.toml")),
            line: None,
            value: None,
            limit: None,
            message: "the stage differs".to_owned(),
            fix: "restore the stage".to_owned(),
        }],
        ..crate::checks::CheckOutput::default()
    }
}

/// Runs the check `step`, whose one finding is on `qm`, in a repository whose branch demotes
/// that row of the default-branch quality file to a report, and returns the row kind.
fn demoted_row(test: &str, qm: &str, step: &'static str, run: crate::checks::CheckFn) -> RowKind {
    let fixture = Fixture::new(test);
    fixture.git_init();
    fixture.write("harness/gates.toml", GATES);
    fixture.write("harness/quality.toml", SHIPPED_QUALITY);
    fixture.commit("base");
    fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
    fixture.write("harness/quality.toml", &demoted(qm));
    fixture.commit("demote a gate row");
    let policy = policy_at(fixture.root(), "main");
    let branch = QualityFile::load(fixture.root()).unwrap();
    let quality = policy.effective_quality(fixture.root(), branch).unwrap();
    let registry = [CheckEntry {
        id: step,
        run,
        harness: false,
        needs_merge_base: false,
    }];
    let planned = [check_step(step, Verdict::Run)];
    let context = context(fixture.root());
    let result = run_steps(&input(
        fixture.root(),
        &planned,
        &context,
        &quality,
        &registry,
    ))
    .unwrap();
    result.rows[0].kind
}

#[test]
fn target_move_after_first_run_check_requires_a_retry() {
    let fixture = repository("target_move_after_first_run_check_requires_a_retry", GATES);
    let root = fixture.root();
    let head = fixture.git(&["rev-parse", "HEAD"]);
    let target = default_name(root, "main", Place::Local, &[]).unwrap();
    let commit = git::branch_tip(root, target.name()).unwrap();
    let reason = first_run_reason(root, &target, commit.as_ref()).unwrap();
    assert_eq!(reason, None);
    fixture.git(&["update-ref", "refs/remotes/origin/main", &head]);
    let policy = DefaultPolicy::load(root, target.name().to_owned(), commit).unwrap();
    assert_target_retry(&policy, root);
}

#[test]
fn temporary_target_move_keeps_the_original_merge_base() {
    let fixture = repository("temporary_target_move_keeps_the_original_merge_base", GATES);
    let root = fixture.root();
    let policy = policy_at(root, "main");
    let options = parse_options(&args(&["fast"])).unwrap();
    let base = fixture.git(&["rev-parse", "main"]);
    let head = fixture.git(&["rev-parse", "HEAD"]);
    fixture.git(&["update-ref", "refs/heads/main", &head, &base]);
    let found = merge_base_of(root, &options, Place::Local, &policy, &mut None).unwrap();
    fixture.git(&["update-ref", "refs/heads/main", &base, &head]);
    assert_eq!(policy.matching_tip(root).unwrap(), None);
    assert_eq!(found, Some(base));
}

#[test]
fn moved_target_cannot_make_the_checkout_a_trusted_tip() {
    let fixture = repository("moved_target_cannot_make_the_checkout_a_trusted_tip", GATES);
    let root = fixture.root();
    let policy = policy_at(root, "main");
    assert!(matches!(policy.copy, DefaultCopy::Found(_)));
    let head = fixture.git(&["rev-parse", "HEAD"]);
    fixture.git(&["update-ref", "refs/remotes/origin/main", &head]);
    assert_target_retry(&policy, root);
}

fn assert_target_retry(policy: &DefaultPolicy, root: &Path) {
    let error = policy.matching_tip(root).unwrap_err();
    let HarnessError::Environment { what, install } = error else {
        panic!("expected a retry error, got {error}");
    };
    assert!(what.contains("target branch main changed"), "{what}");
    assert!(install.contains("run verification again"), "{install}");
}

#[test]
fn quality_uses_the_gate_commit_when_the_target_moves() {
    let fixture = Fixture::new("quality_uses_the_gate_commit_when_the_target_moves");
    fixture.git_init();
    fixture.write("harness/gates.toml", GATES);
    fixture.write("harness/quality.toml", SHIPPED_QUALITY);
    let base = fixture.commit("strict target");
    fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
    fixture.write("harness/quality.toml", &demoted("QM-108"));
    let later = fixture.commit("report one row");
    let root = fixture.root();
    let branch = QualityFile::load(root).unwrap();
    let stage = |quality: &QualityFile| {
        quality
            .rows
            .iter()
            .find(|row| row.qm == "QM-108")
            .unwrap()
            .stage
    };
    assert_eq!(stage(&branch), crate::config::quality::Stage::Report);

    let policy = policy_at(root, "main");
    fixture.git(&["update-ref", "refs/heads/main", &later, &base]);
    let first = policy.effective_quality(root, branch.clone()).unwrap();
    assert_eq!(stage(&first), crate::config::quality::Stage::Gate);

    let fresh = policy_at(root, "main");
    let next = fresh.effective_quality(root, branch.clone()).unwrap();
    assert_eq!(stage(&next), crate::config::quality::Stage::Report);
    assert_eq!(next, branch);
}

#[test]
fn planted_protected_diff_self_demoted() {
    let kind = demoted_row(
        "planted_protected_diff_self_demoted",
        "QM-108",
        "protected-diff",
        qm_108_finding,
    );
    assert_eq!(kind, RowKind::Fail);
}

#[test]
fn scaffold_reads_the_branch_quality_file() {
    let fixture = Fixture::new("scaffold_reads_the_branch_quality_file");
    fixture.git_init();
    fixture.write("README.md", "x\n");
    fixture.commit("base");
    let branch = QualityFile::from_toml(&demoted("QM-108")).unwrap();
    let policy = policy_at(fixture.root(), "main");
    assert!(matches!(policy.copy, DefaultCopy::Scaffold));
    let quality = policy
        .effective_quality(fixture.root(), branch.clone())
        .unwrap();
    assert_eq!(quality, branch);
}

/// A clone of a one-crate workspace whose only branch is `main`, checked out at its tip, so
/// its merge base with `origin/HEAD` is `HEAD` itself.
fn default_tip_clone(name: &str) -> Fixture {
    let source = Fixture::new(&format!("{name}_source"));
    source.git_init();
    source.write("harness/gates.toml", GATES);
    source.write("harness/quality.toml", "version = 1\n");
    source.write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"a\"]\nresolver = \"3\"\n",
    );
    source.write(
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"0.0.0\"\n",
    );
    source.write(
        "a/Cargo.toml",
        "[package]\nname = \"a\"\nedition = \"2024\"\n",
    );
    source.write("a/src/lib.rs", "\n");
    source.commit("base");
    source.write("README.md", "second\n");
    source.commit("second on main");
    let clone = Fixture::new(&format!("{name}_clone"));
    let url = format!("file://{}", source.root().display());
    clone.git(&["clone", "--quiet", &url, "."]);
    clone
}

fn input_removal(name: &str, commits: usize) -> Fixture {
    let repo = Fixture::new(name);
    repo.git_init();
    repo.write(
        "harness/gates.toml",
        &format!("{GATES}uses = [\"active.cfg\"]\n"),
    );
    repo.write("harness/quality.toml", "version = 1\n");
    repo.write("active.cfg", "selected\n");
    for n in 1..=commits {
        repo.commit(&format!("base {n}"));
    }
    repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    repo.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/main",
    ]);
    repo.git(&["switch", "--quiet", "-c", "feat/change"]);
    repo.git(&["rm", "--quiet", "active.cfg"]);
    repo
}

fn input_step(repo: &Fixture, flags: &[&str]) -> PlannedStep {
    let options = parse_options(&args(flags)).unwrap();
    let inputs = read_inputs(
        repo.root(),
        &options,
        &vars(&[("GITHUB_EVENT_NAME", "push")]),
    )
    .unwrap();
    assert_eq!(inputs.merge_base, None);
    let steps = plan_run(repo.root(), &inputs, &options, &options.filter).unwrap();
    assert_eq!(steps.len(), 1);
    steps.into_iter().next().unwrap()
}

#[test]
fn tip_input_removal_is_lost_before_the_first_branch_commit() {
    let repo = input_removal("tip_input_removal_staged", 2);
    let verdict = input_step(&repo, &["fast", "--staged", "--step", "fmt"]).verdict;
    assert!(
        matches!(verdict, Verdict::Lost(ref reason) if reason.contains("active.cfg")),
        "{verdict:?}"
    );
}

#[test]
fn tip_input_removal_is_lost_at_a_root_commit() {
    let repo = input_removal("tip_input_removal_root", 1);
    repo.git(&["restore", "--staged", "active.cfg"]);
    let step = input_step(&repo, &["fast", "--step", "fmt"]);
    assert!(matches!(step.verdict, Verdict::Lost(_)));
    let row = render::verdict_row(&step).unwrap();
    assert_eq!(row.kind, RowKind::Unknown);
    assert_eq!(row.lines.len(), 2);
    assert_eq!(row.lines[0], "missing step input `active.cfg`");
    assert!(row.lines[1].starts_with("fix: restore"));
    assert!(row.lines[1].contains("`harness/gates.toml`"));
    assert!(!row.lines[1].contains("merge base"));
    assert!(!row.lines[1].ends_with('.'));
}

#[test]
fn tip_input_removal_needs_a_trusted_default() {
    let repo = input_removal("tip_input_removal_first_run", 2);
    repo.git(&["symbolic-ref", "--delete", "refs/remotes/origin/HEAD"]);
    let verdict = input_step(&repo, &["fast", "--staged", "--step", "fmt"]).verdict;
    assert!(matches!(verdict, Verdict::Skip(_)), "{verdict:?}");
}

#[test]
fn tip_input_removal_accepts_a_restored_input() {
    let repo = input_removal("tip_input_removal_restore", 2);
    repo.git(&["restore", "--staged", "--worktree", "active.cfg"]);
    let verdict = input_step(&repo, &["fast", "--staged", "--step", "fmt"]).verdict;
    assert_eq!(verdict, Verdict::Run);
}

#[test]
fn ci_run_on_the_default_branch_tip_plans_every_crate() {
    let clone = default_tip_clone("ci_run_on_the_default_branch_tip");
    for tier in ["fast", "scheduled"] {
        let options = parse_options(&args(&[tier, "--ci"])).unwrap();
        let inputs = read_inputs(
            clone.root(),
            &options,
            &vars(&[("GITHUB_EVENT_NAME", "push")]),
        )
        .unwrap();
        assert_eq!(inputs.place, Place::Ci);
        assert_eq!(inputs.merge_base, None);
        assert_eq!(inputs.packages, ["a"]);
        plan_run(Path::new("."), &inputs, &options, &options.filter).unwrap();
    }
}

#[test]
fn unpinned_opt_out_rejects_the_legacy_name() {
    let on = vars(&[("ACME_ALLOW_UNPINNED_TOOLS", "1")]);
    let local = parse_options(&args(&["fast"])).unwrap();
    let ci = parse_options(&args(&["fast", "--ci"])).unwrap();
    assert_eq!(pin_policy(&local, &on), pins::Policy::Pinned);
    assert_eq!(pin_policy(&ci, &on), pins::Policy::Pinned);
    let other = vars(&[("ACME_ALLOW_UNPINNED_TOOLS", "yes")]);
    assert_eq!(pin_policy(&local, &other), pins::Policy::Pinned);
    assert_eq!(pin_policy(&local, &[]), pins::Policy::Pinned);
}

#[test]
fn unpinned_opt_out_takes_the_harness_name() {
    let on = vars(&[("HARNESS_ALLOW_UNPINNED_TOOLS", "1")]);
    let local = parse_options(&args(&["fast"])).unwrap();
    let ci = parse_options(&args(&["fast", "--ci"])).unwrap();
    assert_eq!(pin_policy(&local, &on), pins::Policy::AllowUnpinned);
    assert_eq!(pin_policy(&ci, &on), pins::Policy::Pinned);
    let other = vars(&[("HARNESS_ALLOW_UNPINNED_TOOLS", "yes")]);
    assert_eq!(pin_policy(&local, &other), pins::Policy::Pinned);
    let runner = vars(&[("HARNESS_ALLOW_UNPINNED_TOOLS", "1"), ("CI", "true")]);
    assert_eq!(pin_policy(&local, &runner), pins::Policy::Pinned);
}

#[test]
fn unpinned_opt_out_is_refused_on_a_ci_runner() {
    let local = parse_options(&args(&["fast"])).unwrap();
    for runner in ["GITHUB_ACTIONS", "CI"] {
        let on = vars(&[("ACME_ALLOW_UNPINNED_TOOLS", "1"), (runner, "true")]);
        assert_eq!(pin_policy(&local, &on), pins::Policy::Pinned, "{runner}");
        let current = vars(&[("HARNESS_ALLOW_UNPINNED_TOOLS", "1"), (runner, "true")]);
        assert_eq!(
            pin_policy(&local, &current),
            pins::Policy::Pinned,
            "{runner}"
        );
    }
}

#[test]
fn unpinned_step_row_says_so() {
    let fixture = Fixture::new("unpinned_step_row_says_so");
    let quality = QualityFile::from_toml("version = 1\n").unwrap();
    let registry = [CheckEntry {
        id: "demo",
        run: two_examined,
        harness: false,
        needs_merge_base: false,
    }];
    let planned = [check_step("demo", Verdict::Run)];
    let context = context(fixture.root());
    let notes = pins::Unpinned::from([("demo".to_owned(), "UNPINNED fake 1.2.3".to_owned())]);
    let mut run = input(fixture.root(), &planned, &context, &quality, &registry);
    run.unpinned = &notes;
    let result = run_steps(&run).unwrap();
    assert!(
        result.rows[0].lines[0].starts_with("UNPINNED fake 1.2.3; "),
        "{:?}",
        result.rows[0].lines
    );
}

/// A repository with one crate and a fast `fmt` step that runs the pinned tool `fake`.
fn crate_repository(name: &str, gates: &str) -> Fixture {
    let fixture = repository(name, gates);
    fixture.write(
        ".gitignore",
        "target/\n.artifacts/\n.harness/\n.worktrees/\n",
    );
    fixture.write(
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[workspace]\n",
    );
    fixture.write(
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    );
    fixture.write("src/lib.rs", "");
    fixture.commit("add a crate");
    fixture
}

#[cfg(unix)]
#[test]
fn worktree_runs_the_tools_of_the_main_checkout() {
    use std::os::unix::fs::PermissionsExt;
    let gates = "version = 1\n[repo]\ndefault_branch = \"main\"\n\
                 [[fast]]\nid = \"fmt\"\nprogram = \"fake\"\ntool = \"fake\"\ntimeout_s = 30\n";
    let fixture = crate_repository("worktree_runs_the_tools_of_the_main_checkout", gates);
    fixture.write(
        "harness/tools.toml",
        "[tool.fake]\nversion = \"1.2.3\"\nsource = \"https://x\"\n",
    );
    fixture.commit("pin fake");
    let fake = crate::config::tools::binary_path(fixture.root(), "fake");
    std::fs::create_dir_all(fake.parent().unwrap()).unwrap();
    // The step prints what `cargo fmt -- -v` prints for one clean file.
    let script = "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'fake 1.2.3'; exit 0; fi\n\
                  echo 'Formatting src/lib.rs'\n\
                  echo 'Spent 0.000s in the formatting phase'\n";
    std::fs::write(&fake, script).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    fixture.git(&["worktree", "add", "--quiet", "-b", "feat/y", ".worktrees/y"]);
    let worktree = fixture.root().join(".worktrees").join("y");
    assert!(!worktree.join(".harness").exists());
    let path = std::env::var_os("PATH").unwrap_or_default();
    let env = vec![(OsString::from("PATH"), path)];
    let options = parse_options(&args(&["fast", "--all-crates", "--step", "fmt"])).unwrap();
    let report = run_in(&worktree, &options, &env, Instant::now()).unwrap();
    assert_eq!(report.code, ExitCode::Success, "{:?}", report.lines);
    assert!(!worktree.join(".harness").join("tools").exists());
}

#[test]
fn mid_run_edit_marks_the_measured_head_dirty() {
    let gates = "version = 1\n[repo]\ndefault_branch = \"main\"\n\
                 [[fast]]\nid = \"fmt\"\nprogram = \"sh\"\n\
                 args = [\"-c\", \"echo edited > README.md\"]\ntimeout_s = 30\n";
    let fixture = repository("mid_run_edit_marks_the_measured_head_dirty", gates);
    fixture.write(".gitignore", "target/\n.artifacts/\n");
    fixture.write(
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[workspace]\n",
    );
    fixture.write(
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    );
    fixture.write("src/lib.rs", "");
    fixture.commit("add a crate");
    let path = std::env::var_os("PATH").unwrap_or_default();
    let env = vec![(OsString::from("PATH"), path)];
    let options = parse_options(&args(&["fast", "--all-crates", "--step", "fmt"])).unwrap();
    run_in(fixture.root(), &options, &env, Instant::now()).unwrap();
    fixture.git(&["checkout", "--quiet", "--", "README.md"]);
    assert_eq!(fixture.git(&["status", "--porcelain"]), "");
    let head = logs::read_head(fixture.root()).unwrap();
    assert!(!head.clean, "a mid-run edit left {head:?}");
}

#[test]
fn report_pass_keeps_the_measured_head() {
    let gates = "version = 1\n[repo]\ndefault_branch = \"main\"\n\
                 [[fast]]\nid = \"fmt\"\nprogram = \"sh\"\n\
                 args = [\"-c\", \"true\"]\ntimeout_s = 30\n";
    let fixture = repository("report_pass_keeps_the_measured_head", gates);
    fixture.write(".gitignore", "target/\n.artifacts/\n");
    fixture.write(
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[workspace]\n",
    );
    fixture.write(
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    );
    fixture.write("src/lib.rs", "");
    fixture.commit("add a crate");
    // The gate records in `target/quality/` measured another commit, and the file says so.
    let other = logs::MeasuredHead {
        commit: "0".repeat(40),
        clean: true,
    };
    logs::write_head(fixture.root(), Some(&other)).unwrap();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let env = vec![(OsString::from("PATH"), path)];
    let options = parse_options(&args(&[
        "fast",
        "--all-crates",
        "--report-only",
        "--step",
        "fmt",
    ]))
    .unwrap();
    run_in(fixture.root(), &options, &env, Instant::now()).unwrap();
    assert_eq!(logs::read_head(fixture.root()), Some(other));
}

#[test]
fn direct_run_steps_respects_the_checkout_scratch_folder() {
    let fixture = Fixture::new("direct_run_steps_scratch");
    fixture.write("harness/project.toml", "[paths]\nscratch = \"custom\"\n");
    let root = fixture.root();
    let context = context(root);
    let quality = QualityFile::from_toml("version = 1\n").unwrap();
    let planned = [check_step("deferred", Verdict::Defer)];
    let run = input(root, &planned, &context, &quality, &[]);
    let result = run_steps(&run).unwrap();
    assert_eq!(result.rows[0].kind, RowKind::Defer);
    assert!(root.join("custom/quality/deferred.json").is_file());
    let report = RunInput {
        report_only: true,
        ..run
    };
    run_steps(&report).unwrap();
    assert!(root.join("custom/quality-report/deferred.json").is_file());
}

/// The branch pass after a merge-base run: its core rows report, and their records go to
/// `target/quality-report/`, so the merge-base record in `target/quality/` stays.
#[test]
fn branch_pass_keeps_the_merge_base_core_records() {
    let fixture = Fixture::new("branch_pass_keeps_the_merge_base_core_records");
    fixture.git_init();
    fixture.commit("base");
    let base_record = fixture.root().join("target/quality/commits.json");
    fixture.write(
        "target/quality/commits.json",
        "{\"from\": \"merge base\"}\n",
    );
    let mut options = parse_options(&args(&["fast", "--ci"])).unwrap();
    options.core_reports = vec!["commits".to_owned()];
    let paths = RecordPaths::new(fixture.root(), &crate::config::project::DEFAULTS);
    start_records(&paths, &options, crate::config::project::Vcs::Git).unwrap();
    assert!(base_record.exists(), "the merge-base record was cleared");
    let quality = QualityFile::from_toml("version = 1\n").unwrap();
    let planned = [
        check_step("commits", Verdict::Run),
        check_step("a", Verdict::Run),
    ];
    let registry = [
        CheckEntry {
            id: "commits",
            run: two_examined,
            harness: false,
            needs_merge_base: false,
        },
        CheckEntry {
            id: "a",
            run: two_examined,
            harness: false,
            needs_merge_base: false,
        },
    ];
    let context = context(fixture.root());
    let run = RunInput {
        report_steps: &options.core_reports,
        reuse: None,
        ..input(fixture.root(), &planned, &context, &quality, &registry)
    };
    let result = run_steps(&run).unwrap();
    let text = std::fs::read_to_string(&base_record).unwrap();
    assert_eq!(text, "{\"from\": \"merge base\"}\n");
    let report = fixture.root().join("target/quality-report/commits.json");
    assert!(report.exists(), "no report record for commits");
    assert!(fixture.root().join("target/quality/a.json").exists());
    let mut rows = result.rows;
    rows.push(render::gate_diff_row("commits", "changed"));
    let kinds: Vec<RowKind> = core_as_reports(rows, &options.core_reports)
        .iter()
        .map(|row| row.kind)
        .collect();
    assert_eq!(kinds, [RowKind::Report, RowKind::Pass, RowKind::GateDiff]);
    // A plain gate run still clears the folder.
    start_records(
        &paths,
        &parse_options(&args(&["fast"])).unwrap(),
        crate::config::project::Vcs::Git,
    )
    .unwrap();
    assert!(!base_record.exists());
}

/// A git project on a branch, whose `main` holds `files` and the fast `step`.
fn branch_project(name: &str, step: &str, files: &[(&str, &str)]) -> Fixture {
    let fixture = Fixture::new(name);
    fixture.git_init();
    fixture.write(
        "harness/gates.toml",
        &format!("version = 1\n[repo]\ndefault_branch = \"main\"\n{step}"),
    );
    fixture.write(
        "harness/quality.toml",
        "version = 1\n[[row]]\nqm = \"QM-38\"\nstep = \"t\"\ntier = \"fast\"\n\
         mode = \"gate\"\nstage = \"gate\"\nthreshold = \"0\"\ndirection = \"down\"\n\
         tool = \"t\"\n",
    );
    fixture.write(
        "harness/project.toml",
        "version = 1\n[project]\nname = \"x\"\n",
    );
    fixture.write(".gitignore", ".artifacts/\ntarget/\n");
    for (path, text) in files {
        fixture.write(path, text);
    }
    fixture.commit("feat: start");
    fixture.git(&["checkout", "-q", "-b", "feat/x"]);
    fixture.write("notes.txt", "x\n");
    fixture.commit("docs: add notes");
    fixture
}

fn fast(fixture: &Fixture) -> Report {
    let options = parse_options(&args(&["fast", "--step", "t"])).unwrap();
    let vars: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(name, _)| !name.to_string_lossy().starts_with("GITHUB_") && name != "CI")
        .collect();
    run_in(fixture.root(), &options, &vars, Instant::now()).unwrap()
}

/// A new worktree has no environment yet: the failing step says so and names the one fix.
#[test]
fn a_failing_step_names_the_missing_environment() {
    let step = "[[fast]]\nid = \"t\"\nprogram = \"pytest\"\nparser = \"exit-code\"\n\
                measure = \"QM-38\"\ntimeout_s = 9\n";
    let fixture = branch_project("verify_no_environment", step, &[("uv.lock", "")]);
    let text = fast(&fixture).lines.join("\n");
    assert!(
        text.contains("\nenvironment not installed; run uv sync --quiet\n"),
        "{text}"
    );
    assert!(!text.contains("fix: install pytest"), "{text}");
    fixture.write(".venv/pyvenv.cfg", "");
    let installed = fast(&fixture).lines.join("\n");
    assert!(!installed.contains("not installed;"), "{installed}");
}

/// A change cannot turn a step off by deleting the file or script it needs, or by making the
/// script do nothing. Editing the step itself can, and that file is protected.
#[test]
fn a_change_cannot_drop_what_a_step_needs() {
    let step = "[[fast]]\nid = \"t\"\nprogram = \"true\"\nparser = \"exit-code\"\n\
                measure = \"QM-38\"\nuses = [\"package.json#scripts.test\"]\ntimeout_s = 9\n";
    let held = r#"{"scripts":{"test":"node --test"}}"#;
    let fixture = branch_project("verify_lost_step", step, &[("package.json", held)]);
    assert_eq!(fast(&fixture).code, ExitCode::Success);
    for now in [
        r#"{"scripts":{}}"#,
        r#"{"scripts":{"test":""}}"#,
        r#"{"scripts":{"test":"true"}}"#,
        r#"{"scripts":{"test":"exit 0"}}"#,
        r#"{"scripts":{"test":"echo ok"}}"#,
        r#"{"scripts":{"test":"node --test || true"}}"#,
        "{",
    ] {
        fixture.write("package.json", now);
        let report = fast(&fixture);
        let text = report.lines.join("\n");
        assert_eq!(report.code, ExitCode::Failed, "{now}: {text}");
        assert!(text.contains("UNKNOWN   t: "), "{now}: {text}");
        assert!(text.contains("package.json#scripts.test"), "{now}: {text}");
        assert!(text.contains("harness/gates.toml"), "{now}: {text}");
    }
    std::fs::remove_file(fixture.root().join("package.json")).unwrap();
    assert_eq!(fast(&fixture).code, ExitCode::Failed);
    // The way to drop the check: the step goes, in a file that the owner approves.
    fixture.write(
        "harness/gates.toml",
        "version = 1\n[repo]\ndefault_branch = \"main\"\n",
    );
    let options = parse_options(&args(&["fast"])).unwrap();
    let inputs = read_inputs(fixture.root(), &options, &[]).unwrap();
    let planned = plan_run(fixture.root(), &inputs, &options, &options.filter).unwrap();
    let gone = planned
        .iter()
        .find(|planned| planned.step.id == "t")
        .unwrap();
    assert_eq!((&gone.verdict, gone.gate_diff), (&Verdict::Removed, true));
}

/// A project that never set the step up skips it, also on a branch.
#[test]
fn a_step_never_set_up_is_skipped_on_a_branch() {
    let step = "[[fast]]\nid = \"t\"\nprogram = \"true\"\nparser = \"exit-code\"\n\
                measure = \"QM-38\"\nuses = [\"package.json#scripts.test\"]\ntimeout_s = 9\n";
    let fixture = branch_project("verify_never_set_up", step, &[]);
    let report = fast(&fixture);
    assert_eq!(report.code, ExitCode::Success, "{:?}", report.lines);
}

#[cfg(unix)]
#[test]
fn cargo_lock_does_not_treat_an_unreadable_directory_as_absent() {
    let fixture = Fixture::new("lock_directory_loop");
    std::os::unix::fs::symlink("app", fixture.root().join("app")).unwrap();
    let deadline = run_step::Deadline {
        start: Instant::now(),
        limit: Duration::from_secs(30),
        place: Place::Local,
    };
    let error = BaseLocks::new(fixture.root(), None)
        .arguments(Some("app"), "cargo", args(&["check", "--locked"]), deadline)
        .unwrap_err();
    assert!(matches!(error, HarnessError::Environment { .. }));
    assert!(error.to_string().contains("cargo-lock:"), "{error}");
}

#[test]
fn cargo_lock_rechecks_local_files_after_a_cached_miss() {
    let fixture = Fixture::new("verify_new_lock");
    fixture.git_init();
    fixture.write("app [1]/Cargo.lock", "version = 4\n");
    let base = fixture.commit("feat: nested lock");
    std::fs::remove_file(fixture.root().join("app [1]/Cargo.lock")).unwrap();
    let mut locks = BaseLocks::new(fixture.root(), Some(&base));
    let deadline = run_step::Deadline {
        start: Instant::now(),
        limit: Duration::from_secs(30),
        place: Place::Local,
    };
    let mut build = |dir| {
        locks
            .arguments(
                dir,
                "cargo",
                args(&["check", "--locked", "--", "--locked"]),
                deadline,
            )
            .unwrap()
    };
    assert_eq!(build(None), ["check", "--", "--locked"]);
    assert_eq!(
        build(Some("app [1]")),
        ["check", "--locked", "--", "--locked"]
    );
    fixture.write("Cargo.lock", "version = 4\n");
    assert_eq!(build(None), ["check", "--locked", "--", "--locked"]);
}

/// `--locked` goes only where the project never had a `Cargo.lock`.
#[test]
fn a_deleted_cargo_lock_keeps_locked() {
    let fixture = Fixture::new("verify_deleted_lock");
    fixture.git_init();
    fixture.write("a.txt", "x\n");
    let without = fixture.commit("feat: start");
    fixture.write("Cargo.lock", "version = 4\n");
    let with = fixture.commit("feat: lock");
    std::fs::remove_file(fixture.root().join("Cargo.lock")).unwrap();
    let args = || vec!["test".to_owned(), "--locked".to_owned()];
    let deadline = run_step::Deadline {
        start: Instant::now(),
        limit: Duration::from_secs(30),
        place: Place::Local,
    };
    let run = |base: Option<&str>| {
        BaseLocks::new(fixture.root(), base)
            .arguments(None, "cargo", args(), deadline)
            .unwrap()
    };
    assert_eq!(run(Some(&with)), ["test", "--locked"]);
    assert_eq!(run(Some(&without)), ["test"]);
    assert_eq!(run(None), ["test"]);
    // A step of a folder reads the lock of that folder.
    fixture.write("backend/Cargo.lock", "version = 4\n");
    assert_eq!(
        BaseLocks::new(fixture.root(), None)
            .arguments(Some("backend"), "cargo", args(), deadline)
            .unwrap(),
        ["test", "--locked"]
    );
}

#[test]
fn check_uses_the_first_deadline_without_resetting_it() {
    let start = Instant::now();
    let later = start + Duration::from_secs(8);
    let tier = Some(Duration::from_secs(10));
    let deadline = |own| check_deadline((start, tier), (later, own), Place::Ci).unwrap();
    assert_eq!(deadline(Some(5)).start, start);
    assert_eq!(deadline(Some(5)).limit, Duration::from_secs(10));
    assert_eq!(deadline(None).start, start);
    assert_eq!(deadline(Some(1)).start, later);
    assert_eq!(deadline(Some(1)).limit, Duration::from_secs(1));
}

#[test]
fn late_builtin_success_becomes_a_timeout_without_a_tier_limit() {
    let fixture = Fixture::new("late-builtin");
    let start = Instant::now();
    let log = fixture.root().join("demo.log");
    let mut check = checks::CheckRun {
        deadline: check_deadline((start, None), (start, Some(1)), Place::Local),
        ..Default::default()
    };
    let output = two_examined(&context(fixture.root()), &mut check);
    let result =
        finish_check(&log, "demo", &check, output, start + Duration::from_secs(2)).unwrap();
    assert!(matches!(result, Ending::TimedOut{limit} if limit==Duration::from_secs(1)));
    assert!(std::fs::read_to_string(log).unwrap().contains("timeout"));
}

#[test]
fn deadline_before_start_reports_no_tool_run_and_keeps_failures() {
    let fixture = Fixture::new("deadline_before_start_reports_no_tool_run");
    let root = fixture.root();
    let quality = QualityFile::from_toml("version = 1\n").unwrap();
    let mut program = check_step("lint", Verdict::Run);
    program.step.action = Action::Program {
        program: "never".to_owned(),
        args: Vec::new(),
    };
    let planned = [program, check_step("inventory", Verdict::Run)];
    let context = context(root);
    let mut run = input(root, &planned, &context, &quality, &[]);
    run.started = Instant::now().checked_sub(Duration::from_secs(2)).unwrap();
    run.deadline = Some(Duration::from_secs(1));
    let result = run_steps(&run).unwrap();
    assert_eq!(result.rows.len(), 2);
    for row in &result.rows {
        assert_eq!(row.kind, RowKind::Fail);
        assert!(row.lines[0].contains("not started"), "{:?}", row.lines);
        assert!(!row.lines.join(" ").contains("timeout after"));
        let path = root.join(format!("target/quality/{}.json", row.id));
        let record: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(record["state"], "fail");
        assert_eq!(record["examined"], 0);
    }
    write_timing(root, Tier::Fast, &result).unwrap();
    let timing: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("timing.json")).unwrap()).unwrap();
    let steps = timing["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 2);
    for step in steps {
        assert_eq!(step["deadline_before_start"], true);
        assert_eq!(step["wall_ms"], 0);
    }
}

fn waiting_step() -> StepTime {
    StepTime {
        step: "lint".to_owned(),
        wall_ms: 0,
        reused: false,
        deadline_before_start: true,
    }
}

#[test]
fn budget_note_fits_a_full_failure_report_and_keeps_the_log_path() {
    let mut lines = vec!["FAIL      lint: timeout".to_owned(); render::RUN_MAX - 1];
    let last = "0 passed, 46 failed, 0 unknown, 0 deferred, 0 skipped. Logs: run";
    lines.push(last.to_owned());
    let report = Report {
        lines,
        code: ExitCode::Failed,
    };
    let report = notes(
        report,
        None,
        Some(budget_note(600, 480, "lint 2 x 300 s")),
        &vec![waiting_step(); 45],
    );
    assert_eq!(report.lines.len(), render::RUN_MAX);
    assert!(report.lines[0].contains("600 s"));
    assert!(report.lines[0].contains("Largest: lint 2 x 300 s."));
    assert!(report.lines[0].starts_with("FAIL      lint: timeout"));
    assert!(report.lines[0].contains("45 did not start"));
    assert_eq!(report.lines.last().unwrap(), last);
}

#[test]
fn budget_note_names_the_two_largest_totals_in_plan_order() {
    let fixture = Fixture::new("budget_note_names_the_two_largest_totals_in_plan_order");
    let quality = QualityFile::from_toml("version = 1\n").unwrap();
    let mut planned = [
        check_step("fmt", Verdict::Run),
        check_step("lint", Verdict::Run),
        check_step("build", Verdict::Run),
        check_step("test", Verdict::Run),
    ];
    for (entry, timeout) in planned.iter_mut().zip([200, 300, 400, 300]) {
        entry.step.timeout_s = Some(timeout);
    }
    // Two units run `fmt`, so its total equals the single `build` limit.
    planned[0].step.scope = crate::config::gates::Scope::ChangedCrates;
    planned[0].step.action = Action::Program {
        program: "fmt".to_owned(),
        args: args(&["{packages}"]),
    };
    let mut project = Project::default();
    project.workspace.layout = crate::config::project::Layout::Monorepo;
    let mut context = context(fixture.root());
    context.project = &project;
    let expansion = Expansion {
        packages: args(&["api", "web"]),
        ..Expansion::default()
    };
    let mut run = input(fixture.root(), &planned, &context, &quality, &[]);
    run.expansion = &expansion;
    let note = over_budget(Some(Duration::from_secs(480)), &per_unit::split(&run)).unwrap();
    assert_eq!(
        note,
        "budget: the planned fast steps allow 1400 s, over the 480 s deadline. \
         Largest: fmt 2 x 200 s, build 1 x 400 s. Check actual step times in timing.json."
    );
}

#[test]
fn an_expired_tier_can_have_no_configured_overrun() {
    let report = Report {
        lines: args(&["failed"]),
        code: ExitCode::Failed,
    };
    let report = notes(report, None, None, &[waiting_step()]);
    assert!(report.lines[0].contains("1 did not start"));
    assert!(!report.lines[0].contains("budget:"));
}

#[test]
fn full_failure_keeps_the_codex_note_and_unit_budget() {
    let fixture = Fixture::new("full_failure_keeps_the_codex_note_and_unit_budget");
    fixture.write(
        "harness/project.toml",
        "version = 1\n[agents]\ntools = [\"codex\"]\n",
    );
    fixture.write(
        "harness/policy.toml",
        include_str!("../../../../template/harness/policy.toml"),
    );
    fixture.write(".codex/config.toml", "sandbox_mode = \"read-only\"\n");
    let planned = [check_step("generated-drift", Verdict::Run)];
    let mut lines = vec!["FAIL      lint: timeout".to_owned(); render::RUN_MAX - 2];
    lines.extend(args(&["fix: run lint", "log: run/lint.log"]));
    let report = Report {
        lines,
        code: ExitCode::Failed,
    };
    let report = with_key_notes(fixture.root(), report, &planned);
    let report = notes(
        report,
        None,
        Some(budget_note(600, 480, "lint 2 x 300 s")),
        &[],
    );
    let text = report.lines.join("\n");
    assert!(
        text.contains("sandbox_mode") && text.contains("600 s"),
        "{text}"
    );
    assert!(text.ends_with("fix: run lint\nlog: run/lint.log"));
    assert_eq!(report.lines.len(), render::RUN_MAX);
}

#[test]
fn package_templates_do_not_expand_text_supplied_by_a_unit() {
    let expansion = Expansion {
        packages: args(&["{path}"]),
        package_arg: args(&["--unit={name}:{path}:{name}"]),
        package_dirs: vec![("{path}".to_owned(), "lib/{name}".to_owned())],
        ..Expansion::default()
    };
    assert_eq!(
        expand(&args(&["{packages}"]), &expansion),
        ["--unit={path}:lib/{name}:{path}"]
    );
}

#[test]
fn ready_programs_keep_library_selection_and_literal_paths_in_both_layouts() {
    use crate::config::project::Layout;

    let quality = QualityFile::from_toml("version = 1\n").unwrap();
    let mut entry = check_step("lint", Verdict::Run);
    entry.step.scope = crate::config::gates::Scope::ChangedCrates;
    entry.step.packages = PackageFilter::Lib;
    entry.step.action = Action::Program {
        program: "lint".to_owned(),
        args: args(&["{packages}", "{core_packages}", "{diff_file}"]),
    };
    entry.gate_diff = true;
    let planned = [entry];
    let expansion = Expansion {
        packages: args(&["app", "left", "right"]),
        lib_packages: args(&["left", "right"]),
        core_packages: args(&["app"]),
        package_arg: args(&["{path}"]),
        package_dirs: vec![
            ("left".to_owned(), "lib path".to_owned()),
            ("right".to_owned(), "{diff_file}".to_owned()),
        ],
        diff_file: Some("changes.patch".into()),
    };
    let root = Path::new(".");
    let folders = expansion.folders();
    let plan = |layout, one_run| {
        let mut project = Project::default();
        project.workspace.layout = layout;
        project.repo.one_run_per_step = one_run;
        let mut ctx = context(root);
        ctx.project = &project;
        let mut run = input(root, &planned, &ctx, &quality, &[]);
        run.expansion = &expansion;
        per_unit::split(&run)
            .into_iter()
            .map(|invocation| {
                let Action::Program { args, .. } = &invocation.planned.step.action else {
                    panic!("expected a lint program");
                };
                let (words, report) = invocation.arguments(&run, &folders, args.clone()).unwrap();
                assert_eq!(report, None);
                (
                    invocation.planned.step.id,
                    words,
                    invocation.planned.gate_diff,
                )
            })
            .collect::<Vec<_>>()
    };
    let row = |id: &str, words: &[&str], mark| (id.to_owned(), args(words), mark);
    assert_eq!(
        plan(Layout::Repo, false),
        [row(
            "lint",
            &["lib path", "{diff_file}", "app", "changes.patch"],
            true
        )]
    );
    assert_eq!(
        plan(Layout::Monorepo, false),
        [
            row("lint@left", &["lib path", "app", "changes.patch"], false),
            row("lint@right", &["{diff_file}", "app", "changes.patch"], true),
        ]
    );
    // R-332: `[repo] one_run_per_step` gives a monorepo one run with every unit.
    assert_eq!(plan(Layout::Monorepo, true), plan(Layout::Repo, false));
}

fn elapsed_step(id: &str, wall_ms: u128) -> StepTime {
    StepTime {
        step: id.to_owned(),
        wall_ms,
        reused: false,
        deadline_before_start: false,
    }
}

fn timed_report(steps: &[StepTime]) -> Vec<String> {
    let ci = parse_options(&args(&["fast", "--ci"])).unwrap();
    let report = Report {
        lines: vec!["totals".to_owned()],
        code: ExitCode::Success,
    };
    step_time::with_slowest(report, &ci, steps).lines
}

#[test]
fn slowest_steps_keep_ties_in_plan_order() {
    let steps = [
        elapsed_step("first", 10),
        elapsed_step("second", 10),
        elapsed_step("longest", 77),
        elapsed_step("last", 10),
        elapsed_step("short", 0),
    ];
    assert_eq!(
        timed_report(&steps),
        ["Slowest steps (ms) longest=77 first=10 second=10", "totals"]
    );
}

#[test]
fn slowest_steps_distinguish_zero_time_from_unstarted_work() {
    assert_eq!(
        timed_report(&[waiting_step(), elapsed_step("tiny", 0)]),
        ["Slowest steps (ms) tiny=0", "totals"]
    );
    assert_eq!(timed_report(&[waiting_step()]), ["totals"]);
}

#[test]
fn slowest_steps_replace_unit_names_and_long_ids_with_positions() {
    let steps = [
        elapsed_step("build@private\nname", 8),
        elapsed_step(&"x".repeat(200), 3),
        elapsed_step("test@api", 6),
    ];
    assert_eq!(
        timed_report(&steps),
        ["Slowest steps (ms) build@#1=8 test@#3=6 #2=3", "totals"]
    );
}

#[test]
fn slowest_steps_need_a_spare_line_before_the_totals() {
    let ci = parse_options(&args(&["full", "--ci"])).unwrap();
    let run = |lines| {
        let report = Report {
            lines,
            code: ExitCode::Success,
        };
        step_time::with_slowest(report, &ci, &[elapsed_step("build", 1)]).lines
    };
    let mut full = vec!["detail".to_owned(); render::PASS_MAX - 1];
    full.push("totals".to_owned());
    assert_eq!(run(full.clone()), full);
    let spare = full[1..].to_vec();
    full[render::PASS_MAX - 2] = "Slowest steps (ms) build=1".to_owned();
    assert_eq!(run(spare), full);
}

#[test]
fn slowest_steps_only_show_for_successful_top_level_ci_gates() {
    let run = |words: &[&str], code| {
        let options = parse_options(&args(words)).unwrap();
        let report = Report {
            lines: vec!["totals".to_owned()],
            code,
        };
        step_time::with_slowest(report, &options, &[elapsed_step("lint", 5)]).lines
    };
    let ci = &["full", "--ci"];
    assert_eq!(
        run(ci, ExitCode::Success),
        ["Slowest steps (ms) lint=5", "totals"]
    );
    assert_eq!(run(ci, ExitCode::Failed), ["totals"]);
    assert_eq!(run(&["full"], ExitCode::Success), ["totals"]);
    assert_eq!(
        run(&["full", "--ci", "--from-base"], ExitCode::Success),
        ["totals"]
    );
}

/// Cargo quotes the manifest, which a branch can place outside the project.
#[test]
fn the_ledger_keeps_no_text_that_cargo_quotes() {
    let fixture = Fixture::new("ledger_cargo_text");
    let error = HarnessError::Environment {
        what: "cargo metadata failed: --> Cargo.toml:3:1 | 3 | password SECRET".to_owned(),
        install: "run cargo metadata".to_owned(),
    };
    ledger_rows::record_error(fixture.root(), None, Tier::Fast, &error, &[]);
    let path = fixture.root().join(".harness/ledger/verify.jsonl");
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains("cargo metadata failed"), "{text}");
    assert!(!text.contains("SECRET"), "{text}");
}

#[test]
fn ledger_failures_and_summary_share_one_lock_budget() {
    let fixture = Fixture::new("ledger_wait_budget");
    let root = fixture.root();
    let context = context(root);
    let quality = QualityFile::from_toml("version = 1\n").unwrap();
    let records = RecordPaths::new(root, context.project);
    let run = input(root, &[], &context, &quality, &[]);
    // Give the report a distinct clock origin. No real wait or clock resolution assumption.
    let started = Instant::now() + Duration::from_secs(60);
    let facts = ledger_rows::RunFacts {
        paths: &records,
        tier: "fast",
        run: &run,
        now: 0,
        wall: Some(Duration::from_millis(1500)),
        started,
    };
    let rows = [RowKind::Fail, RowKind::Unknown].map(|kind| Row {
        report_findings: None,
        did_not_finish: false,
        id: format!("check-{kind:?}"),
        kind,
        lines: vec!["failed".to_owned()],
    });
    let mut writes = Vec::new();
    ledger_rows::record(&facts, &rows, |dir, entry, start| {
        writes.push((entry.kind.clone(), start));
        assert_eq!(entry.wall_ms, (entry.kind == "run").then_some(1500));
        crate::ledger::append_from(dir, entry, start)
    });
    assert_eq!(
        writes,
        ["verify", "verify", "run"].map(|kind| (kind.to_owned(), started))
    );
}

/// The first line of a check only counts its findings. A record needs the cause.
#[test]
fn a_failure_record_holds_the_first_finding() {
    let fixture = Fixture::new("ledger_cause");
    let root = fixture.root();
    let context = context(root);
    let quality = QualityFile::from_toml("version = 1\n").unwrap();
    let records = RecordPaths::new(root, context.project);
    let facts = ledger_rows::RunFacts {
        paths: &records,
        tier: "fast",
        run: &input(root, &[], &context, &quality, &[]),
        now: 0,
        wall: None,
        started: Instant::now(),
    };
    let rows = [
        &[
            "2 failing findings",
            "note: another pytest ran",
            "a.md:3: links: no such path",
            "fix: x",
        ][..],
        &["the program exited with 1", "log: x"][..],
    ]
    .map(|lines| Row {
        report_findings: None,
        did_not_finish: false,
        id: "step".to_owned(),
        kind: RowKind::Fail,
        lines: lines.iter().map(|line| (*line).to_owned()).collect(),
    });
    let mut causes = Vec::new();
    ledger_rows::record(&facts, &rows, |_, entry, _| {
        causes.push(entry.summary.clone());
        Ok(())
    });
    assert_eq!(
        causes[..2],
        ["a.md:3: links: no such path", "the program exited with 1"]
    );
}

#[cfg(unix)]
mod link_locations;

#[test]
fn staged_deadline_at_the_default_tip_uses_the_committed_limit() {
    let repo = Fixture::new("tip_deadline");
    repo.git_init();
    repo.write(
        "harness/gates.toml",
        r#"version = 1
[repo]
default_branch = "main"
[[fast]]
id = "fmt"
program = "true"
parser = "exit-code"
measure = "QM-01"
timeout_s = 600
"#,
    );
    repo.write("harness/quality.toml", "version = 1\n");
    repo.write(".gitignore", "/.artifacts/\n/target/\n/.harness/\n");
    let file = "harness/project.toml";
    repo.write(file, "[repo]\nfast_deadline_s = 550\n");
    repo.commit("base");
    repo.commit("tip");
    repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    repo.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/main",
    ]);
    repo.git(&["switch", "--quiet", "-c", "feat/change"]);
    repo.write(file, "[repo]\nfast_deadline_s = 900\n");
    repo.git(&["add", file]);
    let opts = parse_options(&args(&["fast", "--staged", "--step", "fmt"])).unwrap();
    let env = vec![(OsString::from("PATH"), std::env::var_os("PATH").unwrap())];
    let report = run_in(repo.root(), &opts, &env, Instant::now()).unwrap();
    assert_eq!(report.code, ExitCode::Success, "{:?}", report.lines);
    assert!(
        report.lines.join("\n").contains("over the 550 s deadline"),
        "{:?}",
        report.lines
    );
}
