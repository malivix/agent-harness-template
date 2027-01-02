//! Steps with `parallel = true` run at the same time, and all others run alone, in plan order.

#[cfg(test)]
#[cfg(unix)]
#[path = "support/mod.rs"]
mod support;

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::support::Scratch;
    use std::fmt::Write as _;
    use std::path::Path;
    use std::process::Command;
    use std::time::{Duration, Instant};

    /// One program step: its ID, its shell text and its other keys.
    type Step<'a> = (&'a str, &'a str, &'a str);

    const PARALLEL: &str = "parallel = true\n";

    fn write(root: &Path, path: &str, text: &str) {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn git(root: &Path, args: &[&str]) {
        let done = Command::new("git")
            .current_dir(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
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

    /// A repository on a branch with a change, whose fast steps are `steps`.
    fn project(steps: &[Step<'_>]) -> Scratch {
        let root = Scratch::new("app");
        let mut gates = "version = 1\n[repo]\ndefault_branch = \"main\"\n".to_owned();
        let mut quality = "version = 1\n".to_owned();
        for (id, command, keys) in steps {
            let time = if keys.contains("timeout_s") {
                ""
            } else {
                "timeout_s = 30\n"
            };
            write!(gates,
                "[[fast]]\nid = \"{id}\"\nprogram = \"sh\"\nargs = [\"-c\", '{command}', \"{id}\"]\n\
                 parser = \"exit-code\"\nmeasure = \"QM-01\"\n{time}{keys}"
            ).unwrap();
            write!(
                quality,
                "[[row]]\nqm = \"QM-01\"\nstep = \"{id}\"\ntier = \"fast\"\nmode = \"gate\"\n\
                 stage = \"gate\"\nthreshold = \"0\"\ndirection = \"down\"\ntool = \"sh\"\n"
            )
            .unwrap();
        }
        write(
            &root,
            "harness/project.toml",
            "version = 1\n[workspace]\nlayout = \"folder\"\nvcs = \"git\"\n",
        );
        write(&root, "harness/gates.toml", &gates);
        write(&root, "harness/quality.toml", &quality);
        write(
            &root,
            ".gitignore",
            ".harness/\n.artifacts/\ntarget/\n*.log\n",
        );
        write(&root, "src/a.txt", "one\n");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "chore: start"]);
        git(&root, &["switch", "-q", "-c", "feat/a"]);
        write(&root, "src/a.txt", "two\n");
        write(&root, ".harness/keep", "");
        root
    }

    /// `verify fast` with only the program steps `ids`.
    fn command(root: &Path, ids: &[&str]) -> Command {
        let mut run = Command::new(env!("CARGO_BIN_EXE_harness"));
        run.args(["verify", "fast"])
            .current_dir(root)
            .env_remove("CI");
        for id in ids {
            run.args(["--step", id]);
        }
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("GITHUB_") {
                run.env_remove(name);
            }
        }
        run
    }

    fn verify(root: &Path, ids: &[&str]) -> String {
        let done = command(root, ids).output().unwrap();
        String::from_utf8([done.stdout, done.stderr].concat()).unwrap()
    }

    /// How many checks the last line of a failed run names, each with how it ended.
    fn failed(text: &str) -> usize {
        let mut lines = text.lines();
        let last = lines.find_map(|line| line.split_once("verify failed: "));
        last.map_or(0, |(_, names)| names.matches(" (").count())
    }

    fn read(root: &Path, path: &str) -> String {
        std::fs::read_to_string(root.join(path)).unwrap_or_default()
    }

    fn runs(root: &Path) -> usize {
        read(root, ".harness/runs").lines().count()
    }

    /// Passes only while the other step runs too.
    const MEET: &str = "touch .harness/on-$0; n=0; while [ $n -lt 100 ]; do \
                        [ $(ls .harness | grep -c on-) = 2 ] && exit 0; \
                        n=$((n+1)); sleep 0.05; done; exit 1";

    #[test]
    fn two_marked_steps_run_at_the_same_time() {
        let root = project(&[("one", MEET, PARALLEL), ("two", MEET, PARALLEL)]);
        let text = verify(&root, &["one", "two"]);
        assert!(text.contains("verify passed: 2 checks in "), "{text}");
    }

    /// Failures appear as steps finish. The verdict keeps the plan order.
    #[test]
    fn a_step_without_the_key_waits_and_runs_alone() {
        let step = |time: &str| {
            format!(
                "echo start $0 >> .harness/trace; sleep {time}; echo end $0 >> .harness/trace; exit 1"
            )
        };
        let (slow, quick) = (step("0.6"), step("0"));
        let root = project(&[
            ("first", &slow, PARALLEL),
            ("second", &quick, PARALLEL),
            ("alone", &slow, ""),
            ("last", &quick, PARALLEL),
        ]);
        let text = verify(&root, &["first", "second", "alone", "last"]);
        let trace = read(&root, ".harness/trace");
        let lines: Vec<&str> = trace.lines().collect();
        assert_eq!(
            lines[4..],
            ["start alone", "end alone", "start last", "end last"],
            "{trace}"
        );
        let rows: Vec<&str> = text
            .lines()
            .filter_map(|line| line.strip_prefix("error["))
            .filter_map(|line| line.split(']').next())
            .collect();
        let finished: Vec<_> = lines
            .iter()
            .filter_map(|line| line.strip_prefix("end "))
            .collect();
        assert_eq!(rows, finished, "{text}");
        let verdict = text.lines().last().unwrap();
        let order = ["first", "second", "alone", "last"].map(|name| verdict.find(name).unwrap());
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{text}");
    }

    /// [`project`] with the built-in check `id` after the step `after`, or first.
    fn with_check(steps: &[Step<'_>], id: &str, after: usize, settings: &str) -> Scratch {
        let root = project(steps);
        let gates = read(&root, "harness/gates.toml");
        let blocks: Vec<&str> = gates.split("[[fast]]\n").collect();
        let check = format!("id = \"{id}\"\ncheck = \"{id}\"\n");
        let (first, last) = blocks.split_at(after + 1);
        let parts = [first, &[check.as_str()], last].concat();
        write(&root, "harness/gates.toml", &parts.join("[[fast]]\n"));
        let project = read(&root, "harness/project.toml");
        write(
            &root,
            "harness/project.toml",
            &format!("{project}{settings}"),
        );
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "chore: add a check"]);
        git(&root, &["branch", "-q", "-f", "main"]);
        git(
            &root,
            &["commit", "-q", "--allow-empty", "-m", "chore: next"],
        );
        write(&root, "src/a.txt", "three\n");
        root
    }

    /// The check reads no output of `one`, so it does not keep `two` waiting.
    #[test]
    fn a_check_between_two_marked_steps_does_not_part_them() {
        let steps = [("one", MEET, PARALLEL), ("two", MEET, PARALLEL)];
        let root = with_check(&steps, "secrets", 1, "");
        let text = verify(&root, &["one", "secrets", "two"]);
        assert!(text.contains("verify passed: "), "{text}");
    }

    fn duplicates(root: &Path) -> &'static str {
        let body = "    total = 0\n    for name, price in sorted(orders.items()):\n        \
                    if price < minimum or name in skipped:\n            continue\n        \
                    rate = rates.get(name, default_rate)\n        \
                    total += round(price * (1 + rate), 2)\n        \
                    while total > limit:\n            total -= discount(name)\n    \
                    report.append({'total': total, 'count': len(orders)})\n    \
                    return total if total else None\n";
        let rows = read(root, "harness/quality.toml");
        let row = "[[row]]\nqm = \"QM-22\"\nstep = \"duplicates\"\ntier = \"fast\"\nmode = \"gate\"\n\
                   stage = \"gate\"\nthreshold = \"0\"\ndirection = \"down\"\ntool = \"harness\"\n";
        write(root, "harness/quality.toml", &format!("{rows}{row}"));
        write(root, "src/a.py", &format!("def one():\n{body}"));
        body
    }

    #[test]
    fn a_confirmed_parallel_check_is_visible_to_the_next_step() {
        let save = "grep -F \"error[duplicates]\" .harness/output > .harness/early";
        let steps = [("make", "true", PARALLEL), ("save", save, "")];
        let root = with_check(&steps, "duplicates", 1, "");
        let body = duplicates(&root);
        write(&root, "src/b.py", &format!("def two():\n{body}"));
        let file = std::fs::File::create(root.join(".harness/output")).unwrap();
        let result = command(&root, &["make", "duplicates", "save"])
            .stdout(file)
            .output()
            .unwrap();
        let text = read(&root, ".harness/output");
        assert_eq!(result.status.code(), Some(1), "{text}");
        assert_eq!(text.matches("error[duplicates]").count(), 1, "{text}");
        assert!(
            read(&root, ".harness/early").contains("error[duplicates]"),
            "{text}"
        );
    }

    /// `duplicates` starts beside `make`, which then writes a copy. What it found before is old.
    #[test]
    fn a_check_beside_a_program_that_edits_a_file_looks_again() {
        let make = "sleep 1; [ -e .harness/copy ] && cp .harness/copy src/b.py; exit 0";
        let steps = [("make", make, "reuse = false\nparallel = true\n")];
        let root = with_check(&steps, "duplicates", 1, "");
        let body = duplicates(&root);
        write(&root, "src/b.py", "def two():\n    pass\n");
        let both = ["make", "duplicates"];
        let before = verify(&root, &both);
        assert!(!before.contains("src/b.py"), "{before}");
        write(&root, ".harness/copy", &format!("def two():\n{body}"));
        let text = verify(&root, &both);
        assert!(text.contains("src/b.py"), "{text}");
    }

    /// The lister starts the program of `test`. So it waits for `test` and not for `slow`.
    #[test]
    fn the_lister_runs_after_its_own_program_and_beside_the_others() {
        let settings = "[[test_list]]\nunit = \"app\"\npath = \".\"\n\
                        argv = [\"sh\", \"-c\", \"echo list >> $PWD/trace.log; echo test a\"]\n\
                        pattern = '^test (?P<name>.+)$'\n";
        let test = "sleep 1; echo test >> trace.log";
        let slow = "n=0; while [ $n -lt 200 ]; do grep -q list trace.log && exit 0; \
                    n=$((n+1)); sleep 0.05; done; exit 1";
        let root = with_check(
            &[("test", test, PARALLEL), ("slow", slow, PARALLEL)],
            "test-lists",
            2,
            settings,
        );
        let gates = read(&root, "harness/gates.toml");
        let (first, second) = gates.split_once("id = \"slow\"\nprogram = \"sh\"").unwrap();
        let other = "id = \"slow\"\nprogram = \"bash\"";
        write(
            &root,
            "harness/gates.toml",
            &format!("{first}{other}{second}"),
        );
        let text = verify(&root, &["test", "slow", "test-lists"]);
        assert!(text.contains("verify passed: "), "{text}");
        let trace = read(&root, "trace.log");
        assert_eq!(trace.lines().collect::<Vec<_>>(), ["test", "list"]);
    }

    #[test]
    fn at_most_four_programs_run_at_once() {
        // A busy machine can start the fourth program after the first would
        // have left. Record the count that releases the first four, then keep
        // the observation window open for any fifth or sixth program.
        let count = concat!(
            "set -e; mkdir -p .harness/on/$0; tries=0; ",
            "while :; do set -- .harness/on/*; ",
            "if [ \"$#\" -ge 4 ]; then mkdir -p .harness/ready; break; fi; ",
            "[ ! -d .harness/ready ] || break; tries=$((tries+1)); ",
            "[ \"$tries\" -le 200 ] || exit 1; sleep 0.05; done; ",
            "echo \"$#\" >> .harness/counts; sleep 0.4; rmdir .harness/on/$0",
        );
        let ids = ["a", "b", "c", "d", "e", "f"];
        let root = project(&ids.map(|id| (id, count, PARALLEL)));
        let text = verify(&root, &ids);
        assert!(text.contains("verify passed: 6 checks in "), "{text}");
        let counts = read(&root, ".harness/counts");
        assert_eq!(counts.lines().count(), ids.len(), "{counts}");
        let most = counts
            .lines()
            .map(|line| line.trim().parse::<usize>().unwrap())
            .max();
        assert_eq!(most, Some(4), "{counts}");
    }

    #[test]
    fn the_limit_of_the_run_stops_each_running_step_and_names_the_rest() {
        let wait = "echo run >> .harness/runs; exec sleep 20";
        let root = project(&[
            ("one", wait, PARALLEL),
            ("two", wait, PARALLEL),
            ("later", "true", ""),
        ]);
        let settings = read(&root, "harness/project.toml");
        write(
            &root,
            "harness/project.toml",
            &format!("{settings}[repo]\nrun_limit_s = 2\n"),
        );
        let text = verify(&root, &["one", "two", "later"]);
        assert_eq!(failed(&text), 3, "{text}");
        let said = "the run reached its time limit of 2 s; stopped: one, two; did not run: later";
        assert_eq!(text.matches(said).count(), 1, "{text}");
        assert_eq!(runs(&root), 2, "{text}");
    }

    /// A cold build outlasts the tight limit of an older gates file. Only the run has a limit.
    #[test]
    fn the_limit_of_a_gate_step_counts_no_more() {
        let root = project(&[("slow", "exec sleep 2", "timeout_s = 1\n")]);
        let text = verify(&root, &["slow"]);
        assert!(text.contains("verify passed: 1 check in "), "{text}");
    }

    /// Each step has its own process group, and the loss of the caller stops both.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_cancelled_run_stops_every_running_step() {
        let live = "while :; do touch .harness/live-$0; sleep 0.05; done";
        let root = project(&[("one", live, PARALLEL), ("two", live, PARALLEL)]);
        let files = ["one", "two"].map(|id| root.join(format!(".harness/live-{id}")));
        let mut caller = command(&root, &["one", "two"])
            .env("HARNESS_SUPERVISE_LOCAL", "1")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let limit = Instant::now() + Duration::from_secs(20);
        while !files.iter().all(|file| file.exists()) && Instant::now() < limit {
            std::thread::sleep(Duration::from_millis(20));
        }
        let both = files.iter().all(|file| file.exists());
        caller.kill().unwrap();
        caller.wait().unwrap();
        assert!(both, "both steps run");
        // The groups get TERM and then KILL within a second.
        std::thread::sleep(Duration::from_secs(4));
        for file in &files {
            std::fs::remove_file(file).unwrap();
        }
        std::thread::sleep(Duration::from_millis(500));
        assert!(!files.iter().any(|file| file.exists()), "a step still runs");
    }

    const COUNTED: &str = "echo $0 >> .harness/runs; date > $0.log";

    /// The usual case: a lint cache and a report. Nobody can tell which step wrote which file.
    #[test]
    fn steps_that_overlap_keep_their_passes() {
        let root = project(&[("lint", COUNTED, PARALLEL), ("test", COUNTED, PARALLEL)]);
        let both = ["lint", "test"];
        verify(&root, &both);
        assert_eq!(runs(&root), 2);
        let text = verify(&root, &both);
        assert!(text.contains("so not run again: lint, test"), "{text}");
        write(&root, "src/a.txt", "three\n");
        verify(&root, &both);
        assert_eq!(runs(&root), 4);
        verify(&root, &both);
        assert_eq!(runs(&root), 4);
        // Somebody else changed a file that both can have read.
        write(&root, "test.log", "edited\n");
        verify(&root, &both);
        assert_eq!(runs(&root), 6);
        verify(&root, &both);
        assert_eq!(runs(&root), 6);
    }

    /// `make` breaks the promise of the key: `check` reads what it writes. `make` keeps no pass,
    /// so a pass of `check` says nothing about the next file.
    #[test]
    fn a_step_beside_one_that_keeps_no_pass_does_not_pass_on_its_old_output() {
        let make = "cp .harness/from gen.log; touch .harness/made";
        let check = "while [ ! -e .harness/made ]; do sleep 0.02; done; ! grep -q bad gen.log";
        let never = "reuse = false\nparallel = true\n";
        for order in [["make", "check"], ["check", "make"]] {
            let step = |id| match id {
                "make" => (id, make, never),
                _ => (id, check, PARALLEL),
            };
            let root = project(&order.map(step));
            write(&root, ".harness/from", "good\n");
            for _ in 0..2 {
                let text = verify(&root, &order);
                assert!(text.contains("verify passed: 2 checks in "), "{text}");
                std::fs::remove_file(root.join(".harness/made")).unwrap();
            }
            write(&root, ".harness/from", "bad\n");
            let text = verify(&root, &order);
            assert!(failed(&text) == 1, "{order:?}: {text}");
        }
    }

    /// `make` deletes its file after `check` read it. No file is left that could show the doubt.
    #[test]
    fn a_file_that_a_neighbour_deletes_keeps_no_pass() {
        let make = "while [ ! -e .harness/read ]; do sleep 0.02; done; \
                    if [ -e src/gen ]; then date > gen.log; else rm -f gen.log; fi";
        let check = "test -e gen.log; found=$?; touch .harness/read; exit $found";
        let root = project(&[("make", make, PARALLEL), ("check", check, PARALLEL)]);
        write(&root, "src/gen", "");
        write(&root, "gen.log", "");
        let run = || {
            let text = verify(&root, &["make", "check"]);
            drop(std::fs::remove_file(root.join(".harness/read")));
            text
        };
        assert!(run().contains("verify passed: 2 checks in "));
        std::fs::remove_file(root.join("src/gen")).unwrap();
        run();
        let text = run();
        assert!(failed(&text) == 1, "{text}");
    }

    /// A file of unknown origin changed while both ran: somebody else can have done it.
    #[test]
    fn a_changed_file_of_unknown_origin_keeps_no_pass_of_either_step() {
        let root = project(&[("lint", COUNTED, PARALLEL), ("test", COUNTED, PARALLEL)]);
        write(&root, "lint.log", "by hand\n");
        let both = ["lint", "test"];
        verify(&root, &both);
        verify(&root, &both);
        assert_eq!(runs(&root), 4);
        verify(&root, &both);
        assert_eq!(runs(&root), 4);
    }

    /// `slow` edits the source after `quick` looked at it, so `last` cannot use its old pass.
    #[test]
    fn a_late_edit_of_an_overlapping_step_is_seen_by_the_next_one() {
        let edit = "[ -e .harness/edit ] || exit 0; sleep 1; echo three > src/a.txt";
        let root = project(&[
            ("slow", edit, "reuse = false\nparallel = true\n"),
            ("quick", "true", PARALLEL),
            ("last", "echo $0 >> .harness/runs", ""),
        ]);
        let all = ["slow", "quick", "last"];
        verify(&root, &all);
        let text = verify(&root, &all);
        assert!(text.contains("so not run again: quick, last"), "{text}");
        write(&root, ".harness/edit", "");
        let after = verify(&root, &all);
        assert!(after.contains("so not run again: quick"), "{after}");
        assert_eq!(runs(&root), 2, "{after}");
    }

    /// The failed step runs again, and the kept pass of its neighbour does not hide the failure.
    #[test]
    fn a_failure_beside_a_pass_stays_a_failure() {
        let fail = "echo $0 >> .harness/runs; exit 1";
        let root = project(&[("lint", COUNTED, PARALLEL), ("test", fail, PARALLEL)]);
        for _ in 0..2 {
            let text = verify(&root, &["lint", "test"]);
            assert_eq!(failed(&text), 1, "{text}");
            assert!(text.contains("; 1 check passed in "), "{text}");
        }
        let tests = read(&root, ".harness/runs").matches("test").count();
        assert_eq!(tests, 2);
    }

    /// A script of the project can write anything, `tsc --build` writes what others read, and
    /// golangci-lint refuses a second copy of itself. The audits run in CI.
    #[test]
    fn the_packs_mark_only_steps_whose_writes_are_known() {
        let mut alone = Vec::new();
        for name in ["rust", "python", "typescript", "go"] {
            let file = format!("{}/../packs/{name}/pack.toml", env!("CARGO_MANIFEST_DIR"));
            let pack: toml::Table =
                toml::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
            let steps = ["fast", "full"].map(|tier| pack["gates"][tier].as_array().unwrap());
            let unmarked = steps
                .into_iter()
                .flatten()
                .filter(|step| step.get("program").is_some() && step.get("parallel").is_none());
            alone.extend(unmarked.map(|step| step["id"].as_str().unwrap().to_owned()));
        }
        let expected = [
            "rust-audit",
            "py-audit",
            "ts-lint",
            "ts-types-build",
            "ts-test",
            "ts-audit",
            "ts-audit-pnpm",
            "go-lint",
            "go-vuln",
        ];
        assert_eq!(alone, expected);
    }
}
