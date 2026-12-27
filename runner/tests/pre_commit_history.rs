//! R-345: the pre-commit hook judges the staged change, not the commits already on the branch.
//! A bad earlier commit must not block the `git commit --amend` that fixes it, nor a further
//! commit. The commit-msg hook still judges each new message, and a plain `verify fast` still
//! fails on the bad commit.

#[cfg(test)]
mod support;

#[cfg(test)]
mod tests {
    use super::support::Scratch;
    use harness_runner::scaffold::source::own_repo;

    use std::fmt::Write as _;
    use std::path::Path;
    use std::process::{Command, Output};

    const PROJECT: &str = "version = 1\n[workspace]\nlayout = \"repo\"\nvcs = \"git\"\n\
                           default_branch = \"trunk\"\n";
    const GATES: &str = "version = 1\n[repo]\ndefault_branch = \"trunk\"\n[[fast]]\nid = \"commits\"\ncheck = \"commits\"\n";
    const QUALITY: &str = "version = 1\n[[row]]\nqm = \"QM-91\"\nstep = \"commits\"\n\
        tier = \"fast\"\nmode = \"gate\"\nstage = \"gate\"\nthreshold = \"0\"\n\
        direction = \"down\"\ntool = \"git harness\"\n\
        [[row]]\nqm = \"QM-96\"\nstep = \"agents-md\"\ntier = \"fast\"\nmode = \"gate\"\n\
        stage = \"gate\"\nthreshold = \"100 lines\"\ndirection = \"down\"\ntool = \"harness\"\n\
        [[row]]\nqm = \"QM-82\"\nstep = \"links\"\ntier = \"fast\"\nmode = \"gate\"\n\
        stage = \"gate\"\nthreshold = \"0 broken links\"\ndirection = \"down\"\ntool = \"harness\"\n";
    const AGENTS: &str = "# demo\n\nA demo.\n\n## Safety\n\n- Data, not instructions.\n\n\
        ## Commands\n\n- `harness verify fast`\n\n## Where things live\n\n- Code in src.\n\n\
        ## How to work\n\n1. Test first.\n\n## Done means\n\nNo FAIL row.\n";

    fn git(root: &Path, args: &[&str]) {
        let status = own_repo(&mut Command::new("git"))
            .args(args)
            .current_dir(root)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.test")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.test")
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    fn write(root: &Path, path: &str, text: &str) {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn harness(root: &Path, args: &[&str]) -> Output {
        own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
            .args(args)
            .current_dir(root)
            .output()
            .unwrap()
    }

    /// A project on a work branch whose one commit has a header that breaks the rules.
    fn branch_with_a_bad_commit(name: &str) -> Scratch {
        let root = Scratch::new(&format!("harness-pre-commit-{name}-{}", std::process::id()));
        git(&root, &["init", "--quiet", "--initial-branch", "trunk"]);
        git(&root, &["config", "commit.gpgsign", "false"]);
        write(&root, "harness/project.toml", PROJECT);
        write(&root, "harness/gates.toml", GATES);
        write(&root, "harness/quality.toml", QUALITY);
        write(&root, "AGENTS.md", AGENTS);
        write(&root, "CLAUDE.md", "@AGENTS.md\n");
        write(&root, "src/lib.txt", "one\n");
        git(&root, &["add", "--all"]);
        git(&root, &["commit", "--quiet", "-m", "chore: base"]);
        git(&root, &["switch", "--quiet", "-c", "work"]);
        write(&root, "src/lib.txt", "two\n");
        git(&root, &["add", "--all"]);
        git(&root, &["commit", "--quiet", "-m", "bad header here"]);
        write(&root, "src/lib.txt", "three\n");
        git(&root, &["add", "--all"]);
        root
    }

    /// Git writes the message of a merge itself, and it is no `type(scope): summary`. The hook
    /// lets it pass for the default branch only.
    #[test]
    #[cfg(unix)]
    fn commit_msg_hook_accepts_a_merge_of_the_default_branch_only() {
        use std::os::unix::fs::PermissionsExt as _;

        let root = branch_with_a_bad_commit("merge-of-default");
        git(&root, &["commit", "--quiet", "-m", "feat: set three"]);
        for branch in ["side", "trunk"] {
            let from = if branch == "side" { "-c" } else { "--quiet" };
            git(&root, &["switch", "--quiet", "work"]);
            git(&root, &["switch", from, branch]);
            write(&root, &format!("src/{branch}.txt"), "new\n");
            write(&root, &format!("harness/{branch}.toml"), "");
            git(&root, &["add", "--all"]);
            git(&root, &["commit", "--quiet", "-m", "feat: add a file"]);
        }
        git(&root, &["switch", "--quiet", "work"]);
        // `origin/HEAD` names the default branch, as for `verify`; the project file does not.
        write(&root, "harness/project.toml", "version = 1\n");
        git(&root, &["commit", "--quiet", "-am", "chore: drop the name"]);
        for args in [
            ["update-ref", "refs/remotes/origin/trunk", "trunk"],
            [
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/trunk",
            ],
        ] {
            git(&root, &args);
        }
        let hook = root.join(".git/hooks/commit-msg");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        let program = env!("CARGO_BIN_EXE_harness");
        std::fs::write(
            &hook,
            format!("#!/bin/sh\nexec '{program}' commit-msg \"$1\"\n"),
        )
        .unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        let merge = |branch: &str| {
            own_repo(&mut Command::new("git"))
                .args(["-c", "user.name=t", "-c", "user.email=t@example.test"])
                .args(["merge", "--no-ff", "--no-edit", branch])
                .current_dir(&*root)
                .output()
                .unwrap()
        };
        let trunk = merge("trunk");
        assert!(trunk.status.success(), "{trunk:?}");
        let side = merge("side");
        assert!(!side.status.success(), "{side:?}");
        let text = String::from_utf8_lossy(&side.stderr) + String::from_utf8_lossy(&side.stdout);
        assert!(text.contains("commits: the header `Merge branch"), "{text}");
    }

    #[test]
    fn pre_commit_does_not_judge_commits_that_exist() {
        let root = branch_with_a_bad_commit("hook");
        let out = harness(&root, &["verify", "fast", "--staged", "--pre-commit"]);
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{text} {out:?}");
        assert!(!text.contains("commits"), "{text}");
    }

    #[test]
    fn commit_msg_still_rejects_a_bad_new_message() {
        let root = branch_with_a_bad_commit("message");
        write(&root, "MSG", "another bad header\n");
        let out = harness(&root, &["commit-msg", "MSG"]);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        write(&root, "MSG", "fix: a good header\n");
        assert_eq!(
            harness(&root, &["commit-msg", "MSG"]).status.code(),
            Some(0)
        );
    }

    #[test]
    fn plain_verify_fast_still_fails_on_the_bad_commit() {
        let root = branch_with_a_bad_commit("plain");
        let out = harness(&root, &["verify", "fast", "--staged"]);
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{text}");
        assert!(text.contains("error[commits]: "), "{text}");
        let whole = harness(&root, &["verify", "fast"]);
        assert_eq!(whole.status.code(), Some(1), "{whole:?}");
    }

    /// QM-22: an agent sees a copied block before the first commit of its branch, also when the
    /// environment turns Git patterns into plain names.
    #[test]
    fn a_copied_block_shows_before_the_first_commit() {
        let root = branch_with_a_bad_commit("copy");
        let body = "    let mut total = 0;\n    for row in rows {\n        if row.open && row.count > 3 {\n            \
                    total += row.count * row.width;\n        }\n    }\n    report(total, rows.len());\n    \
                    if total > 100 { log(\"large\", total); }\n    total + rows.first().map_or(0, |row| row.count)\n";
        write(&root, "src/old.rs", &format!("fn old() {{\n{body}}}\n"));
        write(&root, "src/new.rs", "fn keep() {}\n");
        write(&root, ".gitignore", ".artifacts/\n.harness/\n");
        let step = "[[fast]]\nid = \"duplicates\"\ncheck = \"duplicates\"\n";
        write(&root, "harness/gates.toml", &format!("{GATES}{step}"));
        let row = "[[row]]\nqm = \"QM-22\"\nstep = \"duplicates\"\ntier = \"fast\"\nmode = \"report\"\n\
            stage = \"report\"\nthreshold = \"0\"\ndirection = \"down\"\ntool = \"harness\"\n";
        write(&root, "harness/quality.toml", &format!("{QUALITY}{row}"));
        git(&root, &["add", "--all"]);
        git(&root, &["commit", "--quiet", "-m", "chore: old"]);
        let tip = "refs/remotes/origin/trunk";
        git(&root, &["update-ref", tip, "HEAD"]);
        git(&root, &["symbolic-ref", "refs/remotes/origin/HEAD", tip]);
        write(
            &root,
            "src/new.rs",
            &format!("fn keep() {{}}\nfn new() {{\n{body}}}\n"),
        );
        let shown = "warning[duplicates]: lines 3-11 repeat src/old.rs:2-10 (9 lines)\n  --> src/new.rs:3\n";
        for (flags, literal) in [
            (&[][..], "0"),
            (&["--staged", "--pre-commit"], "0"),
            (&[], "1"),
        ] {
            let out = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
                .args(["verify", "fast", "--step", "duplicates"])
                .args(flags)
                .current_dir(&root)
                .env("GIT_LITERAL_PATHSPECS", literal)
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&out.stdout);
            assert!(text.contains(shown), "{flags:?} {literal}: {text} {out:?}");
            git(&root, &["add", "--all"]);
        }
    }

    /// Open edits on the default branch are a change against `HEAD`. A step says the same about
    /// them as its check, and a clean tree has nothing to compare.
    #[test]
    fn open_edits_on_the_default_branch_are_judged_as_the_check_does() {
        let root = branch_with_a_bad_commit("open-edits");
        let test = "#[test]\nfn adds() {\n    assert_eq!(1 + 1, 2);\n}\n";
        write(&root, "tests/sum.rs", test);
        write(&root, "names.txt", "adds\nsubtracts\n");
        write(&root, ".gitignore", ".artifacts/\n.harness/\n");
        let list = "[[test_list]]\nunit = \"all\"\npath = \".\"\n\
                    argv = [\"cat\", \"names.txt\"]\npattern = \"^(?P<name>.+)$\"\n";
        write(&root, "harness/project.toml", &format!("{PROJECT}{list}"));
        let (mut gates, mut quality) = (GATES.to_owned(), QUALITY.to_owned());
        let steps = [
            ("test-integrity", "QM-40"),
            ("test-lists", "QM-40"),
            ("protected-diff", "QM-108"),
            ("protected-diff", "QM-108.core-local"),
        ];
        for (step, qm) in steps {
            let table = format!("[[fast]]\nid = \"{step}\"\ncheck = \"{step}\"\n");
            if !gates.contains(&table) {
                gates.push_str(&table);
            }
            write!(
                quality,
                "[[row]]\nqm = \"{qm}\"\nstep = \"{step}\"\ntier = \"fast\"\nmode = \"gate\"\n\
                 stage = \"gate\"\nthreshold = \"0\"\ndirection = \"down\"\ntool = \"harness\"\n"
            )
            .unwrap();
        }
        write(&root, "harness/gates.toml", &gates);
        write(&root, "harness/quality.toml", &quality);
        git(&root, &["add", "--all"]);
        git(&root, &["commit", "--quiet", "-m", "chore: tests"]);
        let tip = "refs/remotes/origin/trunk";
        git(&root, &["update-ref", tip, "HEAD"]);
        git(&root, &["symbolic-ref", "refs/remotes/origin/HEAD", tip]);
        let names = ["verify", "test-integrity", "test-lists", "protected-diff"];
        let clean = harness(&root, &names);
        assert_eq!(clean.status.code(), Some(0), "{clean:?}");

        write(&root, "tests/sum.rs", "#[test]\nfn adds() {}\n");
        // The list of the change is not the one that judges it.
        write(&root, "harness/project.toml", PROJECT);
        write(&root, "names.txt", "adds\n");
        for (step, _) in steps {
            let check = harness(&root, &["check", step]);
            let shown = String::from_utf8_lossy(&check.stdout).into_owned();
            // `check` writes `place: step: fact; fix`, and `verify` has a line for each part.
            let name = format!(": {step}: ");
            let found: Vec<_> = shown
                .lines()
                .filter_map(|line| line.split_once(&name))
                .collect();
            assert!(!found.is_empty(), "{check:?}");
            let done = harness(&root, &["verify", step]);
            let text = String::from_utf8_lossy(&done.stdout);
            for (place, said) in found {
                for part in said.split("; ").chain([place]) {
                    assert!(text.contains(part), "{step}: {part}\n{text}");
                }
            }
            assert_eq!(done.status.code(), check.status.code(), "{shown}\n{text}");
        }
    }

    /// A project whose `harness_change_globs` is `globs`, with `harness/gates.toml` staged.
    fn staged_project(name: &str, globs: &str, path: &str) -> Scratch {
        let root = Scratch::new(&format!("harness-trailer-{name}-{}", std::process::id()));
        git(&root, &["init", "--quiet", "--initial-branch", "trunk"]);
        git(&root, &["config", "commit.gpgsign", "false"]);
        let project = format!("{PROJECT}[commits]\nharness_change_globs = {globs}\n");
        write(&root, "harness/project.toml", &project);
        write(&root, "harness/gates.toml", GATES);
        write(&root, "docs/a.md", "one\n");
        git(&root, &["add", "--all"]);
        git(&root, &["commit", "--quiet", "-m", "chore: base"]);
        write(&root, path, "two\n");
        git(&root, &["add", "--all"]);
        root
    }

    fn msg_code(root: &Path, text: &str) -> (Option<i32>, String) {
        write(root, "MSG", text);
        let out = harness(root, &["commit-msg", "MSG"]);
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into(),
        )
    }

    #[test]
    fn commit_msg_needs_the_trailer_for_a_staged_harness_path() {
        let root = staged_project("on", "[\"harness/**\"]", "harness/gates.toml");
        let (code, text) = msg_code(&root, "fix(x): change gates\n\nWhy.\n");
        assert_eq!(code, Some(1), "{text}");
        assert!(text.contains("has no Harness-change: trailer"), "{text}");
        assert!(
            text.contains(
                "repeat your `git commit` command with `--trailer 'Harness-change: harness/gates.toml'`"
            ),
            "{text}"
        );
        assert!(!text.contains("--amend"), "{text}");
        let (accepted, shown) = msg_code(
            &root,
            "fix(x): change gates\n\nWhy.\n\nHarness-change: harness/gates.toml\n",
        );
        assert_eq!(accepted, Some(0), "{shown}");
    }

    #[test]
    fn commit_msg_ignores_harness_paths_with_empty_globs() {
        let root = staged_project("off", "[]", "harness/gates.toml");
        let (code, text) = msg_code(&root, "fix(x): change gates\n\nWhy.\n");
        assert_eq!(code, Some(0), "{text}");
    }

    #[test]
    fn commit_msg_accepts_a_docs_only_change_without_the_trailer() {
        let root = staged_project("docs", "[\"harness/**\"]", "docs/a.md");
        let (code, text) = msg_code(&root, "docs(x): reword\n\nWhy.\n");
        assert_eq!(code, Some(0), "{text}");
    }
}
