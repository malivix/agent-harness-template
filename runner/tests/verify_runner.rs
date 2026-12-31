//! Runs the `step-probe` helper through the verify step runner.

/// The helpers sit in a test module, so the test allowances of `clippy.toml` cover them.
#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use harness_runner::checks::{CheckOutput, ParseContext, ProgramOutput};
    use harness_runner::config::gates::{Action, PackageFilter, Scope, Step};
    use harness_runner::config::quality::QualityFile;
    use harness_runner::exit::HarnessError;
    use harness_runner::verify::plan::Place;
    use harness_runner::verify::render::{self, RowKind, StepEnd};
    use harness_runner::verify::run_step::{self, ProgramRun, ProgramSpec};

    /// A fresh folder under `target/xtask-fixtures/verify-runner/<name>/`.
    fn folder(name: &str) -> PathBuf {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("xtask-fixtures")
            .join("verify-runner")
            .join(name);
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        std::fs::create_dir_all(&root).unwrap();
        root.canonicalize().unwrap()
    }

    fn probe() -> PathBuf {
        PathBuf::from(env!("CARGO_BIN_EXE_step-probe"))
    }

    fn spec(root: &Path, program: PathBuf, args: &[&str]) -> ProgramSpec {
        ProgramSpec {
            program,
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            env: BTreeMap::new(),
            cwd: root.to_path_buf(),
            timeout: Duration::from_secs(20),
            log: root.join("probe.log"),
        }
    }

    fn step(id: &str) -> Step {
        Step {
            id: id.to_owned(),
            action: Action::Program {
                program: "step-probe".to_owned(),
                args: Vec::new(),
            },
            tool: None,
            env: BTreeMap::new(),
            ci_env: BTreeMap::new(),
            shard_args: Vec::new(),
            env_passthrough: Vec::new(),
            scope: Scope::Workspace,
            packages: PackageFilter::All,
            when_changed: Vec::new(),
            timeout_s: Some(1),
            defer_to_ci: false,
            report_only: false,
            pre_commit: harness_runner::config::gates::PreCommit::Skip,
            reuse: harness_runner::config::gates::PassReuse::Allowed,
            overlap: harness_runner::config::gates::Overlap::Never,
            parse: harness_runner::config::gates::ParseSpec::NONE,
            dir: None,
            uses: Vec::new(),
        }
    }

    #[expect(clippy::unnecessary_wraps, reason = "a ParserFn returns a Result")]
    fn counting_parser(
        _: &ProgramOutput,
        _: &ParseContext<'_>,
    ) -> Result<CheckOutput, HarnessError> {
        Ok(CheckOutput {
            examined: 1,
            findings: Vec::new(),
            ..CheckOutput::default()
        })
    }

    fn parse_context(root: &Path) -> ParseContext<'_> {
        static NONE: harness_runner::config::gates::ParseSpec =
            harness_runner::config::gates::ParseSpec::NONE;
        ParseContext {
            spec: &NONE,
            root,
            folder: root,
            started: std::time::SystemTime::now(),
            old: None,
            merge_base: None,
            question: None,
        }
    }

    /// The row of a probe run, as `verify` builds it.
    fn row_of(root: &Path, run: &ProgramRun) -> render::Row {
        let quality = QualityFile::from_toml("version = 1\n").unwrap();
        let step = step("probe");
        let log = root.join("probe.log");
        let ending = render::program_ending(
            run,
            Duration::from_secs(1),
            counting_parser,
            &parse_context(root),
        );
        let end = StepEnd {
            step: &step,
            ending: &ending,
            wall: run.wall,
            quality: &quality,
            log: &log,
            tail: &[],
        };
        render::step_row(&end).0
    }

    fn log_text(root: &Path) -> String {
        std::fs::read_to_string(root.join("probe.log")).unwrap()
    }

    fn source(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
            .collect()
    }

    #[test]
    fn timeout_kills_the_step() {
        let root = folder("timeout_kills_the_step");
        let mut spec = spec(&root, probe(), &["sleep", "30000"]);
        spec.timeout = Duration::from_secs(1);
        let run = run_step::run_program(&spec);
        assert!(run.timed_out);
        assert!(run.wall < Duration::from_secs(5), "{:?}", run.wall);
        let row = row_of(&root, &run);
        assert_eq!(row.kind, RowKind::Fail);
        assert!(row.lines[0].contains("timeout"), "{:?}", row.lines);
        assert!(log_text(&root).contains("may still run"));
    }

    #[test]
    fn exit_code_is_recorded() {
        let root = folder("exit_code_is_recorded");
        let run = run_step::run_program(&spec(&root, probe(), &["exit", "3"]));
        assert!(!run.timed_out);
        assert_eq!(run.output.status, Some(3));
        assert_eq!(row_of(&root, &run).kind, RowKind::Fail);
    }

    #[test]
    fn environment_is_cleared() {
        let root = folder("environment_is_cleared");
        let parent = source(&[
            ("ACME_LEAK", "1"),
            ("HOME", "/home/probe"),
            ("PATH", "/usr/bin"),
        ]);
        let mut spec = spec(&root, probe(), &["exit", "0"]);
        spec.env = run_step::step_env(&parent, &root, Place::Local, &BTreeMap::new()).unwrap();
        let run = run_step::run_program(&spec);
        assert_eq!(run.output.status, Some(0));
        let log = log_text(&root);
        assert!(!log.contains("ACME_LEAK"), "{log}");
        // cargo sets these on the test process. Only a cleared env keeps them from the child.
        assert!(!log.contains("CARGO_MANIFEST_DIR="), "{log}");
        assert!(!log.contains("CARGO_PKG_NAME="), "{log}");
        assert!(log.contains("HOME=/home/probe"), "{log}");
        let stdout = String::from_utf8_lossy(&run.output.stdout);
        assert!(stdout.contains("HOME=/home/probe"), "{stdout}");
    }

    #[test]
    fn cargo_build_folders_reach_steps_without_compiler_overrides() {
        let root = folder("cargo_build_folders");
        for place in [Place::Local, Place::Ci] {
            for target in ["CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR"] {
                let parent = source(&[
                    (target, "fresh target"),
                    ("CARGO_BUILD_BUILD_DIR", "fresh intermediates"),
                    ("CARGO_BUILD_RUSTC_WRAPPER", "compiler"),
                    ("RUSTC_WRAPPER", "compiler"),
                ]);
                let mut spec = spec(&root, probe(), &["exit", "0"]);
                spec.env = run_step::step_env(&parent, &root, place, &BTreeMap::new()).unwrap();
                let run = run_step::run_program(&spec);
                assert_eq!(run.output.status, Some(0));
                let stdout = String::from_utf8_lossy(&run.output.stdout);
                for line in [
                    format!("{target}=fresh target"),
                    "CARGO_BUILD_BUILD_DIR=fresh intermediates".to_owned(),
                ] {
                    assert!(stdout.lines().any(|entry| entry == line), "missing {line}");
                }
                assert!(!stdout.contains("RUSTC_WRAPPER="));
            }
        }
    }

    #[test]
    fn tools_bin_is_first_on_path() {
        let root = folder("tools_bin_is_first_on_path");
        let parent = source(&[("PATH", "/usr/bin"), ("GITHUB_SHA", "abc")]);
        let mut spec = spec(&root, probe(), &["exit", "0"]);
        spec.env = run_step::step_env(&parent, &root, Place::Local, &BTreeMap::new()).unwrap();
        let run = run_step::run_program(&spec);
        assert_eq!(run.output.status, Some(0));
        let log = log_text(&root);
        let path = log
            .lines()
            .find_map(|line| line.strip_prefix("PATH="))
            .unwrap();
        let bin = root.join(".harness").join("tools").join("bin");
        assert!(path.starts_with(bin.to_str().unwrap()), "{path}");
        assert!(path.ends_with("/usr/bin"), "{path}");
        assert!(!log.contains("GITHUB_SHA"), "{log}");
    }

    #[test]
    fn program_that_cannot_start_is_fail() {
        let root = folder("program_that_cannot_start_is_fail");
        let missing = root.join("no-such-program");
        let run = run_step::run_program(&spec(&root, missing, &[]));
        let row = row_of(&root, &run);
        assert_eq!(row.kind, RowKind::Fail);
        assert!(row.lines[0].contains("could not start"), "{:?}", row.lines);
    }

    fn sleeper(id: &str) -> harness_runner::verify::plan::PlannedStep {
        let mut slow = step(id);
        slow.action = Action::Program {
            program: "step-probe".to_owned(),
            args: vec!["sleep".to_owned(), "30000".to_owned()],
        };
        slow.timeout_s = Some(60);
        harness_runner::verify::plan::PlannedStep {
            step: slow,
            verdict: harness_runner::verify::plan::Verdict::Run,
            gate_diff: false,
        }
    }

    #[test]
    fn fast_tier_deadline_fails_remaining_steps() {
        use harness_runner::checks::CheckContext;
        use harness_runner::commands::verify::{Expansion, RunInput, Unpinned, run_steps};

        let root = folder("fast_tier_deadline_fails_remaining_steps");
        let bin = root.join(".harness").join("tools").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let name = format!("step-probe{}", std::env::consts::EXE_SUFFIX);
        // A concurrent fork can still hold the copy open for writing at launch (ETXTBSY).
        std::os::unix::fs::symlink(probe(), bin.join(name)).unwrap();
        let run_dir = root.join("run");
        std::fs::create_dir_all(&run_dir).unwrap();
        let planned = [sleeper("slow-a"), sleeper("slow-b")];
        let quality = QualityFile::from_toml("version = 1\n").unwrap();
        let context = CheckContext {
            reading: None,
            project: &harness_runner::config::project::DEFAULTS,
            policy: &harness_runner::config::project::DEFAULTS,
            root: &root,
            merge_base: None,
            staged: false,
            ci: false,
            changed_files: &[],
            packages: &[],
            approval: None,
            place: harness_runner::verify::plan::Place::Local,
        };
        let parsers: [(&str, harness_runner::checks::ParserFn); 2] =
            [("slow-a", counting_parser), ("slow-b", counting_parser)];
        let started = std::time::Instant::now();
        let result = run_steps(&RunInput {
            root: &root,
            tools_root: &root,
            run_dir: &run_dir,
            planned: &planned,
            context: &context,
            quality: &quality,
            registry: &[],
            parsers: &parsers,
            parent_env: &[],
            place: Place::Local,
            expansion: &Expansion::default(),
            deadline: Some(Duration::from_secs(1)),
            started,
            gate_diff_reason: "",
            unpinned: &Unpinned::new(),
            report_only: false,
            report_steps: &[],
            reuse: None,
            reports: None,
            at_head: None,
            tries: harness_runner::mutants::Tries::Change,
        })
        .unwrap();
        assert!(started.elapsed() < Duration::from_secs(10));
        let kinds: Vec<RowKind> = result.rows.iter().map(|row| row.kind).collect();
        assert_eq!(kinds, [RowKind::Fail, RowKind::Fail]);
        let said = ["timeout", "not started: the time of the run was over"];
        for (row, words) in result.rows.iter().zip(said) {
            assert!(row.lines[0].contains(words), "{:?}", row.lines);
        }
        assert!(run_dir.join("slow-a.log").exists());
        assert!(run_dir.join("slow-b.log").exists());
    }

    #[test]
    fn project_patterns_do_not_forward_the_review_token() {
        let root = folder("review_token");
        let parent = source(&[("GH_TOKEN", "marker"), ("GH_MODE", "test")]);
        for place in [Place::Local, Place::CiPullRequest] {
            let env = run_step::step_env_with(
                &parent,
                &root,
                place,
                &BTreeMap::new(),
                &["GH_*".to_owned()],
            )
            .unwrap();
            assert_eq!(
                env.get(&OsString::from("GH_MODE")),
                Some(&OsString::from("test"))
            );
            assert!(!env.contains_key(&OsString::from("GH_TOKEN")));
        }
    }

    #[test]
    fn ci_run_passes_github_variables_only_with_ci() {
        let root = folder("ci_run_passes_github_variables_only_with_ci");
        let parent = source(&[("GITHUB_SHA", "abc"), ("GH_TOKEN", "t"), ("ACME_LEAK", "1")]);
        let env = run_step::step_env(&parent, &root, Place::Ci, &BTreeMap::new()).unwrap();
        assert!(env.contains_key(&OsString::from("GITHUB_SHA")));
        // Only xtask itself reads the reviews, so no step sees the token, in CI or not.
        assert!(!env.contains_key(&OsString::from("GH_TOKEN")));
        assert!(!env.contains_key(&OsString::from("ACME_LEAK")));
        let own = BTreeMap::from([("RUST_BACKTRACE".to_owned(), "1".to_owned())]);
        let local = run_step::step_env(&parent, &root, Place::Local, &own).unwrap();
        assert_eq!(
            local.get(&OsString::from("RUST_BACKTRACE")),
            Some(&OsString::from("1"))
        );
        assert!(!local.contains_key(&OsString::from("GH_TOKEN")));
    }

    #[test]
    fn log_that_cannot_be_created_is_fail() {
        let root = folder("log_that_cannot_be_created_is_fail");
        let mut spec = spec(&root, probe(), &["exit", "0"]);
        spec.log = root.join("no-such-folder").join("probe.log");
        let run = run_step::run_program(&spec);
        assert_eq!(run.output.status, None, "the step must not start");
        let row = row_of(&root, &run);
        assert_eq!(row.kind, RowKind::Fail);
        assert!(
            row.lines[0].contains("cannot create the log"),
            "{:?}",
            row.lines
        );
    }

    #[test]
    fn empty_output_with_exit_zero_is_unknown() {
        #[expect(clippy::unnecessary_wraps, reason = "a ParserFn returns a Result")]
        fn nothing(_: &ProgramOutput, _: &ParseContext<'_>) -> Result<CheckOutput, HarnessError> {
            Ok(CheckOutput::default())
        }
        let root = folder("empty_output_with_exit_zero_is_unknown");
        let run = run_step::run_program(&spec(&root, probe(), &["empty"]));
        assert_eq!(run.output.status, Some(0));
        assert_eq!(run.output.stdout, Vec::<u8>::new());
        let quality = QualityFile::from_toml("version = 1\n").unwrap();
        let step = step("probe");
        let ending = render::program_ending(
            &run,
            Duration::from_secs(20),
            nothing,
            &parse_context(&root),
        );
        let log = root.join("probe.log");
        let end = StepEnd {
            step: &step,
            ending: &ending,
            wall: run.wall,
            quality: &quality,
            log: &log,
            tail: &[],
        };
        assert_eq!(render::step_row(&end).0.kind, RowKind::Unknown);
    }
}
