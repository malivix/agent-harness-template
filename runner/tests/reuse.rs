//! A local run does not repeat a program step that passed on the same inputs.

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const PROJECT: &str = "version = 1\n[workspace]\nlayout = \"folder\"\nvcs = \"git\"\n";

    /// Each run of the step adds a line to `.harness/runs.log`, which is no input.
    const GATES: &str = r#"version = 1
[repo]
default_branch = "main"

[[fast]]
id = "count"
program = "sh"
args = ["-c", "echo run >> .harness/runs.log; ! grep -q bad src/a.txt && test ! -e .harness/broken"]
when_changed = ["src/**"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 30
"#;

    const QUALITY: &str = r#"version = 1
[[row]]
qm = "QM-01"
step = "count"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "sh"
"#;

    fn write(root: &Path, path: &str, text: &str) {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn git(root: &Path, args: &[&str]) {
        let done = Command::new("git")
            .current_dir(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(["-c", "core.fsync=none"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(done.status.success(), "{args:?}: {done:?}");
    }

    /// A repository on a branch that changed `src/a.txt`.
    fn project(case: &str) -> PathBuf {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("harness-reuse-{case}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        write(&root, "harness/project.toml", PROJECT);
        write(&root, "harness/gates.toml", GATES);
        write(&root, "harness/quality.toml", QUALITY);
        write(
            &root,
            ".gitignore",
            ".harness/runs.log\n.harness/\n.artifacts/\ntarget/\n",
        );
        write(&root, "src/a.txt", "one\n");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "chore: start"]);
        git(&root, &["switch", "-q", "-c", "feat/a"]);
        write(&root, "src/a.txt", "two\n");
        git(&root, &["commit", "-q", "-a", "-m", "feat: a"]);
        root
    }

    /// The output of `verify fast --step count`, and how often the step has run so far.
    fn verify(root: &Path, extra: &[&str]) -> (String, usize) {
        verify_with(root, extra, &[])
    }

    fn verify_with(root: &Path, extra: &[&str], env: &[(&str, &str)]) -> (String, usize) {
        let mut run = Command::new(env!("CARGO_BIN_EXE_harness"));
        run.args(["verify", "fast", "--step", "count"])
            .args(extra)
            .current_dir(root)
            .env_remove("CI");
        // The worker that runs these tests describes its own pull request in these.
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("GITHUB_") {
                run.env_remove(name);
            }
        }
        let done = run.envs(env.iter().copied()).output().unwrap();
        let runs = std::fs::read_to_string(root.join(".harness/runs.log")).unwrap_or_default();
        let text = [done.stdout, done.stderr].concat();
        (String::from_utf8(text).unwrap(), runs.lines().count())
    }

    /// How many checks the last line of a failed run names, each with how it ended.
    fn failed(text: &str) -> usize {
        let mut lines = text.lines();
        let last = lines.find_map(|line| line.split_once("verify failed: "));
        last.map_or(0, |(_, names)| names.matches(" (").count())
    }

    #[test]
    fn a_pass_holds_until_an_input_changes() {
        let root = project("inputs");
        let (first, runs) = verify(&root, &[]);
        assert_eq!(runs, 1, "{first}");
        assert!(first.contains("verify passed: 1 check in "), "{first}");
        assert!(!first.contains("not run again"), "{first}");

        let (again, total) = verify(&root, &[]);
        assert_eq!(total, 1, "{again}");
        assert!(again.contains("so not run again: count"), "{again}");
        assert!(again.contains("verify passed: 1 check in "), "{again}");

        // A commit of the same files changes no input.
        git(&root, &["commit", "-q", "--allow-empty", "-m", "feat: b"]);
        assert_eq!(verify(&root, &[]).1, 1);

        // A new file, an edit and a deletion are inputs, also outside `when_changed`.
        write(&root, "docs/b.txt", "new\n");
        assert_eq!(verify(&root, &[]).1, 2);
        std::fs::rename(root.join("docs/b.txt"), root.join("src/b.txt")).unwrap();
        write(&root, "src/b.txt", "edited\n");
        assert_eq!(verify(&root, &[]).1, 3);
        std::fs::remove_file(root.join("src/b.txt")).unwrap();
        assert_eq!(verify(&root, &[]).1, 4);

        // So are the command and the merge base.
        write(
            &root,
            "harness/gates.toml",
            &GATES.replace("echo run", "echo ran"),
        );
        assert_eq!(verify(&root, &[]).1, 5);
        git(&root, &["commit", "-q", "--allow-empty", "-m", "feat: c"]);
        git(&root, &["branch", "-f", "main", "HEAD~1"]);
        write(&root, "src/a.txt", "three\n");
        assert_eq!(verify(&root, &[]).1, 6);
        assert_eq!(verify(&root, &[]).1, 6);

        // On the default branch itself the base is `HEAD`.
        git(&root, &["branch", "-f", "main", "HEAD"]);
        assert_eq!(verify(&root, &[]).1, 7);
        assert_eq!(verify(&root, &[]).1, 7);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_rerun_a_ci_run_and_a_failed_step_run_again() {
        let root = project("again");
        assert_eq!(verify(&root, &[]).1, 1);
        assert_eq!(verify(&root, &["--rerun"]).1, 2);
        git(&root, &["update-ref", "refs/remotes/origin/main", "main"]);
        let head = "refs/remotes/origin/HEAD";
        git(&root, &["symbolic-ref", head, "refs/remotes/origin/main"]);
        let (ci, runs) = verify(&root, &["--ci"]);
        assert_eq!(runs, 3, "{ci}");
        assert_eq!(verify(&root, &[]).1, 3);
        write(&root, "src/a.txt", "bad\n");
        assert_eq!(failed(&verify(&root, &[]).0), 1);
        let (text, total) = verify(&root, &[]);
        assert_eq!(failed(&text), 1, "{text}");
        assert_eq!(total, 5);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Uncommitted work is the whole change, so `when_changed` decides before the first commit.
    #[test]
    fn a_new_branch_runs_only_the_steps_that_its_edits_need() {
        let root = project("local_tip");
        git(&root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        let head = "refs/remotes/origin/HEAD";
        git(&root, &["symbolic-ref", head, "refs/remotes/origin/main"]);
        write(&root, "docs/note.md", "text\n");
        let (docs, runs) = verify(&root, &[]);
        assert_eq!(runs, 0, "{docs}");
        assert!(docs.contains("did not run: count ("), "{docs}");
        write(&root, "src/a.txt", "three\n");
        assert_eq!(verify(&root, &[]).1, 1);
        // The commit changes no input, and a clean checkout of the default tip names no change.
        git(&root, &["commit", "-q", "-a", "-m", "feat: c"]);
        assert_eq!(verify(&root, &[]).1, 1);
        git(&root, &["reset", "-q", "--hard", "HEAD~1"]);
        std::fs::remove_file(root.join("docs/note.md")).unwrap();
        assert_eq!(verify(&root, &[]).1, 2);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Git ignores `.harness/broken`, so only `--rerun` can see it. Its failure replaces the pass.
    /// A shared file outside the units and `--all-units` select a step that its own globs do not.
    /// The second edit of such a file once reused the pass of the first one, broken unit or not.
    #[test]
    fn a_file_that_selects_a_unit_is_an_input_of_its_steps() {
        let root = project("shared");
        let unit =
            "[scope]\nbuild_inputs = [\"shared/**\"]\n[[unit]]\nname = \"web\"\npath = \"web\"\n";
        write(&root, "harness/project.toml", &format!("{PROJECT}{unit}"));
        let step = GATES
            .replace(
                ".harness/runs.log; ! grep -q bad src/a.txt",
                "../.harness/runs.log; ! grep -q bad ../*/lib.txt",
            )
            .replace("when_changed", "dir = \"web\"\nwhen_changed")
            .replace("src/**", "web/**");
        write(&root, "harness/gates.toml", &step);
        write(&root, "web/a.txt", "one\n");
        write(&root, "shared/lib.txt", "one\n");
        write(&root, "other/lib.txt", "one\n");
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "feat: units"]);
        git(&root, &["branch", "-f", "main"]);

        write(&root, "shared/lib.txt", "two\n");
        assert_eq!(verify(&root, &[]).1, 1);
        assert_eq!(verify(&root, &[]).1, 1, "nothing changed");
        write(&root, "shared/lib.txt", "bad\n");
        let (broken, runs) = verify(&root, &[]);
        assert_eq!(runs, 2, "{broken}");
        assert!(failed(&broken) == 1, "{broken}");

        // With `--all-units`, each changed file can be why the step runs.
        write(&root, "shared/lib.txt", "one\n");
        write(&root, "other/lib.txt", "two\n");
        assert_eq!(verify(&root, &["--all-units"]).1, 3);
        write(&root, "other/lib.txt", "bad\n");
        let (all_units, total) = verify(&root, &["--all-units"]);
        assert_eq!(total, 4, "{all_units}");
        assert!(failed(&all_units) == 1, "{all_units}");
    }

    #[test]
    fn a_failed_rerun_removes_the_pass() {
        let root = project("rerun_fails");
        assert_eq!(verify(&root, &[]).1, 1);
        write(&root, ".harness/broken", "");
        assert_eq!(verify(&root, &[]).1, 1);
        assert_eq!(failed(&verify(&root, &["--rerun"]).0), 1);
        let (text, runs) = verify(&root, &[]);
        assert_eq!(failed(&text), 1, "{text}");
        assert_eq!(runs, 3);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_ci_worker_and_a_step_with_reuse_off_always_run() {
        let root = project("always");
        assert_eq!(verify(&root, &[]).1, 1);
        assert_eq!(verify_with(&root, &[], &[("CI", "true")]).1, 2);
        write(
            &root,
            "harness/gates.toml",
            &format!("{GATES}reuse = false\n"),
        );
        assert_eq!(verify(&root, &[]).1, 3);
        assert_eq!(verify(&root, &[]).1, 4);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A finding in the report stage does not fail the step. A reused pass would hide it.
    #[test]
    fn a_pass_with_a_finding_is_not_kept() {
        let root = project("finding");
        let gates = GATES
            .replace("; ! grep", "; echo src/a.txt:1: odd; ! grep")
            .replace(
                "\"exit-code\"",
                "\"lines\"\npattern = '^(?P<file>[^:]+):(?P<line>\\d+): (?P<msg>.+)$'",
            );
        write(&root, "harness/gates.toml", &gates);
        let quality = QUALITY.replace("stage = \"gate\"", "stage = \"report\"");
        write(&root, "harness/quality.toml", &quality);
        // The merge base decides the stage.
        git(&root, &["commit", "-q", "-a", "-m", "ci: report"]);
        git(&root, &["branch", "-f", "main", "HEAD"]);
        write(&root, "src/a.txt", "three\n");
        for runs in 1..=2 {
            let (text, total) = verify(&root, &[]);
            let last = "verify passed with warnings: count (1 finding); 1 check in ";
            assert!(text.contains(last), "{text}");
            assert!(text.contains("odd"), "{text}");
            assert_eq!(total, runs, "{text}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The first run on the default branch compares with an empty tree, before and after.
    #[test]
    fn a_first_run_keeps_its_pass() {
        let root = project("first_run");
        git(&root, &["switch", "-q", "main"]);
        git(&root, &["branch", "-q", "-D", "feat/a"]);
        assert_eq!(verify(&root, &[]).1, 1);
        assert_eq!(verify(&root, &[]).1, 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A first run starts every step whatever its globs are, so each file can be an input.
    #[test]
    fn a_first_run_takes_every_file_as_an_input() {
        let root = project("first_inputs");
        git(&root, &["switch", "-q", "main"]);
        git(&root, &["branch", "-q", "-D", "feat/a"]);
        let gates = GATES.replace("bad src/a.txt", "-s bad data/x.txt");
        write(&root, "harness/gates.toml", &gates);
        write(&root, "data/x.txt", "good\n");
        assert_eq!(verify(&root, &[]).1, 1);
        write(&root, "data/x.txt", "bad\n");
        let (broken, runs) = verify(&root, &[]);
        assert_eq!(runs, 2, "{broken}");
        assert!(failed(&broken) == 1, "{broken}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A rerun that is stopped halfway must not leave the pass that the user doubts.
    #[test]
    fn a_rerun_drops_the_passes_before_it_starts_a_step() {
        let root = project("rerun_drops");
        let look =
            "echo run >> .harness/runs.log; cat .harness/state/passes.json >> seen.log 2>&1;";
        let gates = GATES.replace("echo run >> .harness/runs.log;", look);
        write(&root, "harness/gates.toml", &gates);
        write(&root, ".gitignore", "*.log\n.harness/\n.artifacts/\n");
        verify(&root, &[]);
        std::fs::remove_file(root.join("seen.log")).unwrap();
        assert_eq!(verify(&root, &["--rerun"]).1, 2);
        let seen = std::fs::read_to_string(root.join("seen.log")).unwrap();
        assert!(seen.contains("No such file"), "{seen}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Git does not report them, and an install, an edit of `.env` or a generator changes them.
    #[test]
    fn an_ignored_file_is_an_input() {
        let root = project("ignored");
        write(
            &root,
            ".gitignore",
            "*.log\n.harness/\n.artifacts/\nlocal/\n",
        );
        // The step may write one itself.
        let own = GATES.replace("echo run", "date > own.log; echo run");
        write(&root, "harness/gates.toml", &own);
        for file in [
            "local/node_modules/a/index.js",
            "local/venv/pyvenv.cfg",
            "local/venv/CACHEDIR.TAG",
            "local/cache/CACHEDIR.TAG",
            "local/node_modules/.vite/results.json",
        ] {
            write(&root, file, "1\n");
        }
        assert_eq!(verify(&root, &[]).1, 1);
        assert_eq!(verify(&root, &[]).1, 1);
        // A tool checks its own cache.
        write(&root, "local/cache/data", "2\n");
        write(&root, "local/node_modules/.vite/results.json", "2\n");
        assert_eq!(verify(&root, &[]).1, 1);
        write(&root, "local/node_modules/a/index.js", "2\n");
        assert_eq!(verify(&root, &[]).1, 2);
        write(&root, "local/venv/lib/b.py", "new\n");
        assert_eq!(verify(&root, &[]).1, 3);
        std::fs::remove_file(root.join("local/venv/lib/b.py")).unwrap();
        assert_eq!(verify(&root, &[]).1, 4);
        assert_eq!(verify(&root, &[]).1, 4);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The gates file and the quality file with a second step `other`, which runs `command`.
    fn with_other_step(root: &Path, first: &str, other: &str) {
        let step = |id: &str, command: &str| {
            format!(
                "\n[[fast]]\nid = \"{id}\"\nprogram = \"sh\"\nargs = [\"-c\", \"echo {id} >> \
                 .harness/runs.log; {command}\"]\nparser = \"exit-code\"\nmeasure = \"QM-01\"\n\
                 timeout_s = 30\n"
            )
        };
        let head = GATES.split("\n[[fast]]").next().unwrap();
        let steps = [step("count", first), step("other", other)].concat();
        write(root, "harness/gates.toml", &format!("{head}{steps}"));
        let row = QUALITY.replace("version = 1\n", "");
        let row = row.replace("count", "other");
        write(root, "harness/quality.toml", &format!("{QUALITY}{row}"));
        let ignore = "*.log\n.harness/\n.artifacts/\nlocal/\n";
        write(root, ".gitignore", ignore);
    }

    /// As a lint cache and a coverage report do: each run writes both files anew.
    #[test]
    fn two_steps_that_write_ignored_files_do_not_end_the_pass_of_each_other() {
        let root = project("writers");
        with_other_step(&root, "date > one.log", "mkdir -p local; date > local/two");
        let both = ["--step", "other"];
        assert_eq!(verify(&root, &both).1, 2);
        assert_eq!(verify(&root, &both).1, 2);
        write(&root, "src/a.txt", "three\n");
        assert_eq!(verify(&root, &both).1, 4);
        assert_eq!(verify(&root, &both).1, 4);
        // A person changed the file of the second step, and the first one can read it too.
        write(&root, "local/two", "edited\n");
        assert_eq!(verify(&root, &both).1, 6);
        // Only its own step makes a deleted file again.
        std::fs::remove_file(root.join("one.log")).unwrap();
        assert_eq!(verify(&root, &both).1, 7);
        assert_eq!(verify(&root, &both).1, 7);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The second step read the output of the first one, failed on it and deleted it.
    #[test]
    fn a_step_whose_output_is_gone_runs_again() {
        let root = project("emptied");
        let build = "mkdir -p local; echo SECRET > local/app";
        let scan = "grep -q SECRET local/app; found=$?; rm -rf local; test $found = 1";
        with_other_step(&root, build, scan);
        for _ in 0..3 {
            let (text, _) = verify(&root, &["--step", "other"]);
            assert!(failed(&text) == 1, "{text}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A project with the units `a` and `b`. One step runs `command` in each, with its path as `$0`.
    fn with_two_units(case: &str, command: &str) -> PathBuf {
        let root = project(case);
        let project_file = PROJECT.replace("folder", "monorepo");
        let units = "[repo]\npackage_arg = [\"{path}\"]\n[[unit]]\nname = \"a\"\npath = \"a\"\n\
                     [[unit]]\nname = \"b\"\npath = \"b\"\n";
        write(
            &root,
            "harness/project.toml",
            &format!("{project_file}{units}"),
        );
        let head = GATES.split("\n[[fast]]").next().unwrap();
        let step = format!(
            "{head}\n[[fast]]\nid = \"count\"\nprogram = \"sh\"\nargs = [\"-c\", \"echo run >> \
             .harness/runs.log; {command}\", \"{{packages}}\"]\nscope = \"changed-units\"\n\
             parser = \"exit-code\"\nmeasure = \"QM-01\"\ntimeout_s = 30\n"
        );
        write(&root, "harness/gates.toml", &step);
        write(&root, ".gitignore", "*.log\n.harness/\n.artifacts/\n");
        write(&root, "a/a.txt", "one\n");
        write(&root, "b/b.txt", "one\n");
        root
    }

    /// Each run writes a report. The first unit runs once more, because it can have read the
    /// report of the second one.
    #[test]
    fn the_units_of_one_step_do_not_end_the_pass_of_each_other() {
        let root = with_two_units("units", "date > $0/report.log");
        let (first, runs) = verify(&root, &[]);
        assert!(
            first.contains("verify passed: 2 checks in ") && runs == 2,
            "{runs} {first}"
        );
        assert_eq!(verify(&root, &[]).1, 3);
        assert_eq!(verify(&root, &[]).1, 3);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A build can give its files a new name in each run.
    #[test]
    fn new_names_in_each_run_do_not_repeat_the_units_for_ever() {
        let root = with_two_units("names", "rm -f $0/*.log; date > $0/$$.log");
        assert_eq!([0; 4].map(|_| verify(&root, &[]).1), [2, 3, 3, 3]);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Both units write one file, such as a test database.
    #[test]
    fn a_file_of_two_units_counts_for_both() {
        let command = "! grep -q bad state.log 2>/dev/null && cat $0/$0.txt >> state.log";
        let root = with_two_units("both_write", command);
        for _ in 0..3 {
            verify(&root, &[]);
        }
        write(&root, "b/b.txt", "bad\n");
        verify(&root, &[]);
        let (broken, _) = verify(&root, &[]);
        assert!(failed(&broken) > 0, "{broken}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Unit `a` fails on what unit `b` built, and `b` runs after it.
    #[test]
    fn a_unit_that_reads_the_output_of_a_later_unit_runs_again() {
        let command = "if test $0 = b; then cp b/b.txt b/out.log; \
                       else ! grep -q bad b/out.log; fi";
        let root = with_two_units("later_unit", command);
        for _ in 0..2 {
            assert!(verify(&root, &[]).0.contains("verify passed: 2 checks in "));
        }
        write(&root, "b/b.txt", "bad\n");
        verify(&root, &[]);
        let (broken, _) = verify(&root, &[]);
        assert!(failed(&broken) == 1, "{broken}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Perhaps somebody else changed it after the step read it. The second time, the file is known.
    #[test]
    fn a_step_that_changes_a_file_of_unknown_origin_runs_once_more() {
        let root = project("origin");
        with_other_step(&root, "date > one.log", "date > two.log");
        write(&root, "one.log", "by hand\n");
        write(&root, "two.log", "by hand\n");
        let both = ["--step", "other"];
        assert_eq!(verify(&root, &both).1, 2);
        assert_eq!(verify(&root, &both).1, 4);
        assert_eq!(verify(&root, &both).1, 4);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A large folder is read by several threads, and a clone in an ignored folder can be a package.
    #[test]
    fn each_file_of_a_large_folder_and_of_a_clone_is_an_input() {
        let root = project("large");
        write(&root, ".gitignore", ".harness/\n.artifacts/\nlocal/\n");
        for number in 0..200 {
            write(&root, &format!("local/many/{number}.js"), "1\n");
        }
        write(&root, "local/clone/.git/HEAD", "ref: refs/heads/main\n");
        write(&root, "local/clone/lib.js", "1\n");
        write(
            &root,
            "local/worktree/.git",
            "gitdir: ../../.git/worktrees/w\n",
        );
        write(&root, "local/worktree/lib.js", "1\n");
        assert_eq!(verify(&root, &[]).1, 1);
        write(&root, "local/worktree/lib.js", "2\n");
        write(&root, "local/clone/.git/index", "2\n");
        assert_eq!(verify(&root, &[]).1, 1);
        for (runs, file) in [(2, "many/0.js"), (3, "many/199.js"), (4, "clone/lib.js")] {
            write(&root, &format!("local/{file}"), "2\n");
            assert_eq!(verify(&root, &[]).1, runs, "{file}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The first step passed on a generated file. The second one deleted it.
    #[test]
    fn a_step_that_deletes_an_ignored_file_drops_the_passes_before_it() {
        let root = project("generator");
        let check = "echo run >> .harness/runs.log; test -e gen.log";
        let gates = GATES.replace(
            "echo run >> .harness/runs.log; ! grep -q bad src/a.txt && test ! -e .harness/broken",
            check,
        );
        let generate = r#"
[[fast]]
id = "generate"
program = "sh"
args = ["-c", "if grep -q bad src/a.txt; then rm -f gen.log; fi"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 30
"#;
        write(&root, ".gitignore", "*.log\n.harness/\n.artifacts/\n");
        write(&root, "harness/gates.toml", &format!("{gates}{generate}"));
        let row = QUALITY
            .replace("version = 1\n", "")
            .replace("count", "generate");
        write(&root, "harness/quality.toml", &format!("{QUALITY}{row}"));
        write(&root, "src/a.txt", "bad\n");
        write(&root, "gen.log", "good\n");
        let both = ["--step", "generate"];
        let (first, runs) = verify(&root, &both);
        assert!(
            runs == 1 && first.contains("verify passed: 2 checks in "),
            "{first}"
        );
        let (second, total) = verify(&root, &both);
        assert!(total == 2 && failed(&second) == 1, "{second}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The step passed on the new commit, not on the broken one that the run started from.
    #[test]
    fn a_commit_during_the_run_keeps_no_pass_for_the_old_commit() {
        let root = project("commit_inside");
        let fix = "echo run >> .harness/runs.log; if test -e fix.log; then rm fix.log; \
                   echo good > src/a.txt; git add -A; tree=$(git write-tree); \
                   git update-ref HEAD $(git -c user.name=t -c user.email=t@example.invalid \
                   commit-tree -p HEAD -m fix $tree); fi;";
        write(
            &root,
            "harness/gates.toml",
            &GATES.replace("echo run >> .harness/runs.log;", fix),
        );
        write(&root, ".gitignore", "*.log\n.harness/\n.artifacts/\n");
        write(&root, "src/a.txt", "bad\n");
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "feat: broken"]);
        git(&root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        let head = "refs/remotes/origin/HEAD";
        git(&root, &["symbolic-ref", head, "refs/remotes/origin/main"]);
        write(&root, "fix.log", "");
        let (fixed, runs) = verify(&root, &[]);
        assert_eq!(runs, 1, "{fixed}");
        assert!(fixed.contains("verify passed: 1 check in "), "{fixed}");
        git(
            &root,
            &["reset", "-q", "--hard", "refs/remotes/origin/main"],
        );
        let (broken, total) = verify(&root, &[]);
        assert_eq!(total, 2, "{broken}");
        assert!(failed(&broken) == 1, "{broken}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// `cargo` starts `cargo-nextest`: the pinned tool is an input, also when the step names
    /// another program. A run with another copy than the pinned one is no proof to keep.
    #[test]
    fn the_pinned_tool_is_an_input() {
        use std::os::unix::fs::PermissionsExt as _;
        let root = project("tool");
        let gates = GATES.replace("parser =", "tool = \"fake\"\nparser =");
        write(&root, "harness/gates.toml", &gates);
        write(
            &root,
            "harness/tools.toml",
            "[tool.fake]\nversion = \"1.2.3\"\nsource = \"https://example.test/fake\"\n",
        );
        let unpinned = [("HARNESS_ALLOW_UNPINNED_TOOLS", "1")];
        for runs in [1, 2] {
            let (text, total) = verify_with(&root, &[], &unpinned);
            assert_eq!(total, runs, "{text}");
        }
        let tool = root.join(".harness/tools/bin/fake");
        for (runs, note) in [(3, "one"), (4, "two")] {
            write(
                &root,
                ".harness/tools/bin/fake",
                &format!("#!/bin/sh\n# {note}\necho fake 1.2.3\n"),
            );
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
            // A package manager can give two versions the same size and time.
            // The file closes at once: Linux starts no program that is open for writing.
            let open = std::fs::File::options().write(true).open(&tool);
            open.unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
            let (text, total) = verify(&root, &[]);
            assert_eq!(total, runs, "{text}");
            assert_eq!(verify(&root, &[]).1, runs);
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    /// An earlier step of the same run, such as a generator, can break what a later one reads.
    #[test]
    fn a_step_that_ran_before_can_change_the_inputs_of_a_kept_pass() {
        let root = project("made_input");
        let copy = "cmp .harness/from.txt src/a.txt || cp .harness/from.txt src/a.txt";
        let args = GATES.lines().find(|line| line.starts_with("args")).unwrap();
        let first = GATES
            .replace("\"count\"", "\"make\"")
            .replace(args, &format!("args = [\"-c\", \"{copy}\"]\nreuse = false"));
        let make = first.split("[[fast]]").nth(1).unwrap();
        let gates = GATES.replace("[[fast]]", &format!("[[fast]]{make}[[fast]]"));
        write(&root, "harness/gates.toml", &gates);
        let row = QUALITY.split("[[row]]").nth(1).unwrap();
        let row = row.replace("\"count\"", "\"make\"");
        write(
            &root,
            "harness/quality.toml",
            &format!("{QUALITY}[[row]]{row}"),
        );
        write(&root, ".harness/from.txt", "two\n");
        let both = ["--step", "make"];
        verify(&root, &both);
        let (kept, runs) = verify(&root, &both);
        assert!(kept.contains("so not run again: "), "{kept}");
        write(&root, ".harness/from.txt", "bad\n");
        let (broken, total) = verify(&root, &both);
        assert_eq!(total, runs + 1, "{broken}");
        assert!(failed(&broken) == 1, "{broken}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The step reads a file that git ignores, so only the failure tells that the pass is old.
    #[test]
    fn a_failure_in_any_kind_of_run_removes_the_pass() {
        for option in ["--ci", "--staged", "--report-only"] {
            let (case, options) = (option.trim_start_matches('-'), &[option]);
            let root = project(&format!("failed_{case}"));
            git(&root, &["update-ref", "refs/remotes/origin/main", "main"]);
            let head = "refs/remotes/origin/HEAD";
            git(&root, &["symbolic-ref", head, "refs/remotes/origin/main"]);
            let state = root.join(".harness/broken");
            let look = format!(
                "echo run >> .harness/runs.log; ! test -e '{}' && ! grep",
                state.display()
            );
            let gates = GATES.replace("echo run >> .harness/runs.log; ! grep", &look);
            write(&root, "harness/gates.toml", &gates);
            write(&root, "src/a.txt", "three\n");
            git(&root, &["add", "-A"]);
            assert!(verify(&root, &[]).0.contains("verify passed: 1 check in "));
            write(&root, ".harness/broken", "");
            let (told, _) = verify(&root, options);
            assert_eq!(failed(&told), 1, "{case}: {told}");
            let (after, _) = verify(&root, &[]);
            assert!(failed(&after) == 1, "{case}: {after}");
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    /// Git does not list a new file in a submodule unless it is asked to.
    #[test]
    fn a_new_file_in_a_submodule_is_seen() {
        let root = project("submodule");
        let sub = root.join("src/sub");
        write(&sub, "kept.txt", "kept\n");
        git(&sub, &["init", "-q", "-b", "main"]);
        git(&sub, &["add", "-A"]);
        git(&sub, &["commit", "-q", "-m", "feat: sub"]);
        let gates = GATES.replace("test ! -e .harness/broken", "test ! -e src/sub/new.txt");
        write(&root, "harness/gates.toml", &gates);
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "feat: add the submodule"]);
        git(&root, &["branch", "-f", "main", "HEAD"]);
        write(&root, "src/a.txt", "three\n");
        git(&root, &["commit", "-q", "-a", "-m", "feat: b"]);
        assert!(verify(&root, &[]).0.contains("verify passed: 1 check in "));
        let (again, _) = verify(&root, &[]);
        assert!(again.contains("so not run again: "), "{again}");
        write(&sub, "new.txt", "new\n");
        let (broken, _) = verify(&root, &[]);
        assert!(failed(&broken) == 1, "{broken}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A clock that was wrong for a day must not keep a pass for longer than a day.
    #[test]
    fn a_pass_from_the_future_is_not_reused() {
        let root = project("future");
        assert_eq!(verify(&root, &[]).1, 1);
        let state = root.join(".harness/state/passes.json");
        let text = std::fs::read_to_string(&state).unwrap();
        let at = text.lines().find(|line| line.contains("\"at\"")).unwrap();
        std::fs::write(&state, text.replace(at, "\"at\": 99999999999,")).unwrap();
        assert_eq!(verify(&root, &[]).1, 2);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Without the right to write there, a run still tells its result, and a rerun does not
    /// leave a pass that the user doubts.
    #[cfg(unix)]
    #[test]
    fn a_state_folder_that_cannot_be_written_hides_no_result() {
        use std::os::unix::fs::PermissionsExt as _;
        let root = project("read_only");
        let state = root.join(".harness/state");
        let mode = |bits| std::fs::set_permissions(&state, std::fs::Permissions::from_mode(bits));
        std::fs::create_dir_all(&state).unwrap();
        mode(0o555).unwrap();
        let (first, _) = verify(&root, &[]);
        mode(0o755).unwrap();
        assert!(first.contains("verify passed: 1 check in "), "{first}");
        assert!(first.contains("no pass is kept"), "{first}");
        verify(&root, &[]);
        mode(0o555).unwrap();
        let (rerun, _) = verify(&root, &["--rerun"]);
        write(&root, "src/a.txt", "bad\n");
        git(&root, &["add", "-A"]);
        let (staged, _) = verify(&root, &["--staged"]);
        mode(0o755).unwrap();
        assert_eq!(failed(&staged), 1, "{staged}");
        assert!(rerun.contains("passes.json"), "{rerun}");
        assert!(!rerun.contains("verify passed"), "{rerun}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The step can have read the text that was there in between.
    #[test]
    fn an_edit_undone_during_the_run_is_seen() {
        let root = project("undone");
        let undone =
            "cp src/a.txt .harness/kept; echo x > src/a.txt; cp .harness/kept src/a.txt; ! grep";
        write(
            &root,
            "harness/gates.toml",
            &GATES.replace("! grep", undone),
        );
        assert_eq!(verify(&root, &[]).1, 1);
        assert_eq!(verify(&root, &[]).1, 2);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The pass belongs to files that no longer exist, so it says nothing about the new ones.
    #[test]
    fn a_step_that_changes_its_own_input_is_not_kept() {
        let root = project("own_input");
        let gates = GATES.replace(
            "echo run >> .harness/runs.log;",
            "echo run | tee -a .harness/runs.log >> src/a.txt;",
        );
        write(&root, "harness/gates.toml", &gates);
        assert_eq!(verify(&root, &[]).1, 1);
        assert_eq!(verify(&root, &[]).1, 2);
        std::fs::remove_dir_all(root).unwrap();
    }
}
