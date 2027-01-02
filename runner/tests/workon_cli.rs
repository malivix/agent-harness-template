//! Runs the built `xtask workon` in a fixture repository with a bare `origin`.
//!
//! The crate's `Fixture` helper is private to the unit tests, so this file builds its own
//! folders with the same isolation: every git call and every `xtask` run clears its env, reads
//! no global or system git config and stops its repository search at the fixture folder.

#[cfg(test)]
#[path = "support/git.rs"]
mod git;

#[cfg(test)]
#[path = "support/toolchain.rs"]
mod toolchain;

/// The helpers sit in a test module, so the test allowances of `clippy.toml` cover them.
#[cfg(test)]
mod tests {
    use super::git as program;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};

    /// The usage line of `workon`.
    const USAGE: &str =
        "usage: cargo xtask workon <type>/<name> [--from <ref>] | --list | --remove <type>/<name>";

    const NULL_DEVICE: &str = "/dev/null";

    /// A fixture: `repo/` is the main checkout, `origin.git/` its bare remote.
    struct Setup {
        root: PathBuf,
        repo: PathBuf,
    }

    impl Setup {
        /// The worktree folder of a slug.
        fn worktree(&self, slug: &str) -> PathBuf {
            self.repo.join(".worktrees").join(slug)
        }
    }

    /// Clears the env of `command` and refills only what git needs, as the crate's `Fixture`
    /// does.
    fn isolate(command: &mut Command, root: &Path) {
        command.env_clear();
        command.envs(std::env::var_os("PATH").map(|value| ("PATH", value)));
        command
            .env("HOME", root)
            // Without it each start of Git is slow on macOS.
            .env("LANG", "C")
            .env("GIT_CONFIG_GLOBAL", NULL_DEVICE)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CEILING_DIRECTORIES", root);
        super::toolchain::share(command);
    }

    /// Runs git in `dir` with a fixed identity and date. Returns stdout, trimmed.
    fn git(root: &Path, dir: &Path, args: &[&str]) -> String {
        let mut command = Command::new(program::program());
        isolate(&mut command, root);
        let output = command
            .current_dir(dir)
            .env("GIT_AUTHOR_NAME", "fixture")
            .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
            .env("GIT_AUTHOR_DATE", "1767225600 +0000")
            .env("GIT_COMMITTER_NAME", "fixture")
            .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
            .env("GIT_COMMITTER_DATE", "1767225600 +0000")
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(["-c", "core.fsync=none"])
            .args(["-c", &format!("core.hooksPath={NULL_DEVICE}")])
            .args(args)
            .output()
            .expect("git runs");
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    /// Writes a file in `dir`, stages everything and commits it. Returns the commit SHA.
    fn commit_in(setup: &Setup, dir: &Path, file: &str, message: &str) -> String {
        std::fs::write(dir.join(file), format!("{message}\n")).expect("write the file");
        git(&setup.root, dir, &["add", "-A"]);
        git(
            &setup.root,
            dir,
            &["commit", "--quiet", "--no-verify", "-m", message],
        );
        program::head(dir).unwrap_or_else(|| git(&setup.root, dir, &["rev-parse", "HEAD"]))
    }

    /// A main checkout on `main` with one commit, a minimal `harness/gates.toml` and no remote.
    fn local_repo(name: &str) -> Setup {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("xtask-fixtures")
            .join("workon-cli")
            .join(name);
        if root.exists() {
            std::fs::remove_dir_all(&root).expect("remove the old fixture");
        }
        std::fs::create_dir_all(root.join("repo").join("harness")).expect("fixture folder");
        let root = root.canonicalize().expect("canonical root");
        let setup = Setup {
            repo: root.join("repo"),
            root,
        };
        std::fs::write(
            setup.repo.join("harness").join("gates.toml"),
            "version = 1\n[repo]\ndefault_branch = \"main\"\n",
        )
        .expect("write gates.toml");
        std::fs::write(setup.repo.join(".gitignore"), ".worktrees/\n").expect("write ignore");
        git(
            &setup.root,
            &setup.repo,
            &["init", "--quiet", "--template="],
        );
        commit_in(&setup, &setup.repo, "README.md", "first");
        setup
    }

    /// As [`local_repo`], with a bare `origin` that holds `main`.
    fn remote_repo(name: &str) -> Setup {
        let setup = local_repo(name);
        let origin = setup.root.join("origin.git");
        git(
            &setup.root,
            &setup.root,
            &["init", "--quiet", "--bare", "--template=", "origin.git"],
        );
        let origin_text = origin.to_string_lossy().into_owned();
        git(
            &setup.root,
            &setup.repo,
            &["remote", "add", "origin", &origin_text],
        );
        git(
            &setup.root,
            &setup.repo,
            &["push", "--quiet", "origin", "main"],
        );
        setup
    }

    fn xtask_in(setup: &Setup, dir: &Path, args: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_harness"));
        isolate(&mut command, &setup.root);
        command
            .args(args)
            .current_dir(dir)
            .output()
            .expect("xtask runs")
    }

    fn workon(setup: &Setup, args: &[&str]) -> Output {
        let mut full = vec!["workon"];
        full.extend_from_slice(args);
        xtask_in(setup, &setup.repo, &full)
    }

    fn stdout(out: &Output) -> String {
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn stderr(out: &Output) -> String {
        String::from_utf8_lossy(&out.stderr).into_owned()
    }

    fn head_of(setup: &Setup, dir: &Path) -> String {
        program::head(dir).unwrap_or_else(|| git(&setup.root, dir, &["rev-parse", "HEAD"]))
    }

    #[test]
    fn worktree_paths_keep_tabs_and_command_names() {
        let setup = local_repo("worktree cargo xtask\tpath");
        let out = workon(&setup, &["chore/paths"]);
        assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
        let folder = setup.worktree("chore-paths");
        assert_eq!(Path::new(stdout(&out).lines().last().unwrap()), folder);
    }

    #[test]
    fn creates_worktree_printing_path_last() {
        let setup = remote_repo("creates_worktree_printing_path_last");
        let out = workon(&setup, &["chore/smoke"]);
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        let folder = setup.worktree("chore-smoke");
        assert!(folder.is_dir());
        let text = stdout(&out);
        let last = text.lines().last().expect("a last line");
        assert!(Path::new(last).is_absolute(), "not absolute: {last}");
        assert_eq!(
            Path::new(last).canonicalize().unwrap(),
            folder.canonicalize().unwrap()
        );
        let branch = git(&setup.root, &folder, &["branch", "--show-current"]);
        assert_eq!(branch, "chore/smoke");
    }

    #[test]
    fn starts_from_origin_default() {
        let setup = remote_repo("starts_from_origin_default");
        let origin_main = git(&setup.root, &setup.repo, &["rev-parse", "origin/main"]);
        let local_main = commit_in(&setup, &setup.repo, "ahead.md", "ahead");
        assert_ne!(origin_main, local_main);
        let out = workon(&setup, &["chore/smoke"]);
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        assert_eq!(head_of(&setup, &setup.worktree("chore-smoke")), origin_main);
    }

    #[test]
    fn falls_back_to_local_default() {
        let setup = local_repo("falls_back_to_local_default");
        let local_main = commit_in(&setup, &setup.repo, "ahead.md", "ahead");
        let out = workon(&setup, &["chore/smoke"]);
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        assert_eq!(head_of(&setup, &setup.worktree("chore-smoke")), local_main);
    }

    #[test]
    fn from_sets_the_start() {
        let setup = remote_repo("from_sets_the_start");
        let first = head_of(&setup, &setup.repo);
        commit_in(&setup, &setup.repo, "second.md", "second");
        git(
            &setup.root,
            &setup.repo,
            &["push", "--quiet", "origin", "main"],
        );
        let out = workon(&setup, &["chore/smoke", "--from", &first]);
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        assert_eq!(head_of(&setup, &setup.worktree("chore-smoke")), first);
    }

    /// Commits programs on the current branch and lets the repository's config name them: an
    /// fsmonitor program, and hooks in a tracked folder, as an earlier `harness init` set it,
    /// or in the config itself (`hooks` is `config`). Returns the file each adds its name to.
    #[cfg(unix)]
    fn plant_programs(setup: &Setup, hooks: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let marker = setup.root.join("ran");
        let folder = setup.repo.join(".githooks");
        std::fs::create_dir(&folder).expect("hooks folder");
        let events = [
            "post-checkout",
            "reference-transaction",
            "post-index-change",
        ];
        for name in events.into_iter().chain(["fsmonitor"]) {
            let hook = folder.join(name);
            let text = format!("#!/bin/sh\necho {name} >>'{}'\n", marker.display());
            std::fs::write(&hook, text).expect("write the hook");
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).expect("mode");
        }
        commit_in(setup, &setup.repo, "code.md", "untrusted");
        let set = |key: &str, value: &str| {
            git(&setup.root, &setup.repo, &["config", key, value]);
        };
        // Git starts this one before the checkout writes a file, so the path is absolute.
        let text = |name: &str| folder.join(name).to_str().expect("UTF-8").to_owned();
        set("core.fsmonitor", &text("fsmonitor"));
        if hooks == "config" {
            for name in events {
                set(&format!("hook.our {name}.event"), name);
                set(&format!("hook.our {name}.command"), &text(name));
            }
        } else {
            set("core.hooksPath", ".githooks");
        }
        marker
    }

    /// The branch behind `--from` brings its own programs, and none of them may run.
    #[cfg(unix)]
    #[test]
    fn from_an_untrusted_branch_runs_no_hook() {
        for hooks in ["folder", "config"] {
            let setup = local_repo(&format!("from_an_untrusted_branch_{hooks}"));
            git(
                &setup.root,
                &setup.repo,
                &["switch", "--quiet", "-c", "untrusted"],
            );
            let marker = plant_programs(&setup, hooks);
            let out = workon(&setup, &["chore/smoke", "--from", "untrusted"]);
            assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
            assert!(setup.worktree("chore-smoke").join("code.md").is_file());
            let ran = std::fs::read_to_string(&marker).unwrap_or_default();
            assert_eq!(ran, "", "hooks in the {hooks}");
        }
    }

    /// Git refreshes the index of the worktree before it removes it, which runs a hook.
    #[cfg(unix)]
    #[test]
    fn remove_runs_no_hook_of_the_branch() {
        for hooks in ["folder", "config"] {
            let setup = local_repo(&format!("remove_runs_no_hook_{hooks}"));
            let marker = plant_programs(&setup, hooks);
            let out = workon(&setup, &["chore/smoke"]);
            assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
            let path = setup.worktree("chore-smoke").join("code.md");
            let file = std::fs::File::options().write(true).open(path);
            let time = std::time::SystemTime::UNIX_EPOCH;
            file.and_then(|file| file.set_modified(time)).expect("time");
            let removed = workon(&setup, &["--remove", "chore/smoke"]);
            assert_eq!(removed.status.code(), Some(0), "{}", stderr(&removed));
            assert!(!setup.worktree("chore-smoke").exists());
            let ran = std::fs::read_to_string(&marker).unwrap_or_default();
            assert_eq!(ran, "", "hooks in the {hooks}");
        }
    }

    #[test]
    fn from_with_leading_hyphen_exits_two() {
        let setup = remote_repo("from_with_leading_hyphen_exits_two");
        let out = workon(&setup, &["chore/smoke", "--from", "--upload-pack=x"]);
        assert_eq!(out.status.code(), Some(2));
        assert_eq!(stderr(&out).trim_end(), USAGE);
        assert!(!setup.worktree("chore-smoke").exists());
        let branches = git(
            &setup.root,
            &setup.repo,
            &["branch", "--list", "chore/smoke"],
        );
        assert_eq!(branches, "");
    }

    #[test]
    fn bad_name_exits_two() {
        let setup = remote_repo("bad_name_exits_two");
        let out = workon(&setup, &["Feature/x"]);
        assert_eq!(out.status.code(), Some(2));
        assert!(
            stderr(&out).contains("`Feature/x` is not a branch name"),
            "stderr: {}",
            stderr(&out)
        );
        assert!(!setup.repo.join(".worktrees").exists());
    }

    #[test]
    fn existing_branch_exits_one() {
        let setup = remote_repo("existing_branch_exits_one");
        let first = workon(&setup, &["chore/smoke"]);
        assert_eq!(first.status.code(), Some(0), "stderr: {}", stderr(&first));
        let second = workon(&setup, &["chore/smoke"]);
        assert_eq!(second.status.code(), Some(1));
        let text = format!("{}{}", stdout(&second), stderr(&second));
        assert!(
            text.contains("branch `chore/smoke` exists"),
            "output: {text}"
        );
    }

    /// A kept branch opens again, for example to answer a review or after a stopped start.
    #[test]
    fn from_its_own_name_continues_a_kept_branch() {
        let setup = remote_repo("from_its_own_name_continues_a_kept_branch");
        let path = setup.worktree("feat-a");
        assert_eq!(workon(&setup, &["feat/a"]).status.code(), Some(0));
        let work = commit_in(&setup, &path, "work.md", "work");
        git(&setup.root, &path, &["push", "--quiet", "origin", "feat/a"]);
        let taken = workon(&setup, &["feat/a", "--from", "feat/a"]);
        assert!(stdout(&taken).contains("work there"), "{}", stdout(&taken));
        assert_eq!(
            workon(&setup, &["--remove", "feat/a"]).status.code(),
            Some(0)
        );
        let refused = stdout(&workon(&setup, &["feat/a"]));
        assert!(refused.contains("--from feat/a"), "{refused}");
        let out = workon(&setup, &["feat/a", "--from", "feat/a"]);
        assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
        assert!(stdout(&out).contains("continues branch feat/a"));
        assert_eq!(head_of(&setup, &path), work);
        let branch = git(&setup.root, &path, &["branch", "--show-current"]);
        assert_eq!(branch, "feat/a");
    }

    /// Else a push with a lease could remove the commit of a colleague.
    #[test]
    fn a_name_that_a_remote_holds_is_refused() {
        let setup = remote_repo("a_name_that_a_remote_holds_is_refused");
        let theirs = commit_in(&setup, &setup.repo, "mate.md", "mate");
        git(
            &setup.root,
            &setup.repo,
            &["push", "--quiet", "origin", "HEAD:feat/a"],
        );
        git(
            &setup.root,
            &setup.repo,
            &["reset", "--quiet", "--hard", "HEAD~1"],
        );
        let out = workon(&setup, &["feat/a"]);
        assert_eq!(out.status.code(), Some(1));
        assert!(
            stdout(&out).contains("--from origin/feat/a"),
            "{}",
            stdout(&out)
        );
        assert!(!setup.worktree("feat-a").exists());
        let joined = workon(&setup, &["feat/a", "--from", "origin/feat/a"]);
        assert_eq!(joined.status.code(), Some(0), "{}", stderr(&joined));
        assert_eq!(head_of(&setup, &setup.worktree("feat-a")), theirs);
    }

    /// Git deletes ignored files without a word, and nothing else holds them.
    #[test]
    fn remove_keeps_the_ignored_files() {
        let setup = remote_repo("remove_keeps_the_ignored_files");
        let ignore = ".worktrees/\n.env\n*.key\ntarget/\n.artifacts/\n";
        std::fs::write(setup.repo.join(".gitignore"), ignore).unwrap();
        commit_in(&setup, &setup.repo, "more.md", "more");
        git(
            &setup.root,
            &setup.repo,
            &["push", "--quiet", "origin", "main"],
        );
        assert_eq!(workon(&setup, &["feat/a"]).status.code(), Some(0));
        let path = setup.worktree("feat-a");
        let files = [".env", "data/dev.key", ".artifacts/blocked/1.md"];
        for file in files.iter().chain(&["target/out.bin", ".artifacts/x.log"]) {
            let place = path.join(file);
            std::fs::create_dir_all(place.parent().unwrap()).unwrap();
            std::fs::write(place, "synthetic\n").unwrap();
        }
        git(
            &setup.root,
            &setup.repo,
            &["worktree", "lock", ".worktrees/feat-a"],
        );
        let refused = workon(&setup, &["--remove", "feat/a"]);
        assert_eq!(refused.status.code(), Some(1), "{}", stdout(&refused));
        assert!(files.iter().all(|file| path.join(file).is_file()));
        git(
            &setup.root,
            &setup.repo,
            &["worktree", "unlock", ".worktrees/feat-a"],
        );

        let out = workon(&setup, &["--remove", "feat/a"]);
        assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
        assert!(!path.exists());
        assert!(stdout(&out).contains(".env"), "{}", stdout(&out));
        let kept = std::fs::read_dir(setup.repo.join(".worktrees/.kept")).unwrap();
        let folders: Vec<PathBuf> = kept.map(|entry| entry.unwrap().path()).collect();
        let full = |folder: &&PathBuf| files.iter().all(|file| folder.join(file).is_file());
        let one = folders.iter().find(full).expect("one folder has each file");
        assert!(!one.join("target").exists() && !one.join(".artifacts/x.log").exists());
    }

    /// The forge deleted the branch after a squash merge, and `git fetch --prune` followed.
    #[test]
    fn remove_accepts_work_that_a_squash_merge_took() {
        let setup = remote_repo("remove_accepts_work_that_a_squash_merge_took");
        let in_repo = |args: &[&str]| git(&setup.root, &setup.repo, args);
        assert_eq!(workon(&setup, &["feat/a"]).status.code(), Some(0));
        let path = setup.worktree("feat-a");
        commit_in(&setup, &path, "one.md", "one");
        commit_in(&setup, &path, "two.md", "two");
        let out = workon(&setup, &["--remove", "feat/a"]);
        assert!(stdout(&out).contains("run git fetch"), "{}", stdout(&out));
        in_repo(&["merge", "--quiet", "--squash", "feat/a"]);
        in_repo(&["commit", "--quiet", "-m", "feat: a (squashed)"]);
        commit_in(&setup, &setup.repo, "later.md", "later");
        in_repo(&["push", "--quiet", "origin", "main"]);
        let removed = workon(&setup, &["--remove", "feat/a"]);
        assert_eq!(removed.status.code(), Some(0), "{}", stdout(&removed));
        assert!(!path.exists());
        assert_eq!(in_repo(&["branch", "--list", "feat/a"]), "feat/a");
    }

    #[test]
    fn remove_keeps_a_worktree_inside_and_commits_without_a_branch() {
        let setup = remote_repo("remove_keeps_a_worktree_inside_and_commits_without_a_branch");
        let in_repo = |args: &[&str]| git(&setup.root, &setup.repo, args);
        assert_eq!(workon(&setup, &["feat/a"]).status.code(), Some(0));
        let path = setup.worktree("feat-a");
        std::fs::write(path.join(".gitignore"), "/sub/\n").unwrap();
        commit_in(&setup, &path, "one.md", "one");
        in_repo(&["merge", "--quiet", "feat/a"]);
        let inside = path.join("sub/agent");
        let inside_text = inside.to_str().unwrap();
        in_repo(&["worktree", "add", "--quiet", "-b", "agent", inside_text]);
        std::fs::write(inside.join("draft.md"), "unsaved\n").unwrap();
        let out = workon(&setup, &["--remove", "feat/a"]);
        assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
        assert!(
            stdout(&out).contains("another worktree"),
            "{}",
            stdout(&out)
        );
        assert!(inside.join("draft.md").is_file());
        in_repo(&["worktree", "remove", "--force", inside_text]);

        // Two commits that undo each other add nothing to `main`, but no branch holds them.
        git(&setup.root, &path, &["switch", "--quiet", "--detach"]);
        commit_in(&setup, &path, "two.md", "two");
        git(&setup.root, &path, &["revert", "--no-edit", "HEAD"]);
        let loose = workon(&setup, &["--remove", "feat/a"]);
        assert_eq!(loose.status.code(), Some(1), "{}", stdout(&loose));
        // The tip of the branch itself is safe, also when it is not checked out by name.
        git(
            &setup.root,
            &path,
            &["switch", "--quiet", "--detach", "feat/a"],
        );
        let held = workon(&setup, &["--remove", "feat/a"]);
        assert_eq!(held.status.code(), Some(0), "{}", stdout(&held));
    }

    #[test]
    fn works_beside_a_bare_repository_and_in_a_submodule() {
        let setup = remote_repo("works_beside_a_bare_repository_and_in_a_submodule");
        let in_root = |args: &[&str]| git(&setup.root, &setup.root, args);
        in_root(&["clone", "--quiet", "--bare", "origin.git", "many/.bare"]);
        std::fs::write(setup.root.join("many/.git"), "gitdir: ./.bare\n").unwrap();
        in_root(&["-C", "many", "worktree", "add", "--quiet", "main", "main"]);
        in_root(&["init", "--quiet", "--template=", "super"]);
        let local = "protocol.file.allow=always";
        let add = ["submodule", "--quiet", "add", "../origin.git", "app"];
        in_root(&[&["-C", "super", "-c", local][..], &add].concat());
        in_root(&["clone", "--quiet", "--bare", "origin.git", "bare/.git"]);
        in_root(&["-C", "bare", "worktree", "add", "--quiet", "main", "main"]);
        for checkout in ["many/main", "bare/main", "super/app"] {
            let checkout = setup.root.join(checkout);
            let out = xtask_in(&setup, &checkout, &["workon", "feat/a"]);
            assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
            let task = checkout.join(".worktrees/feat-a");
            assert!(task.join("README.md").is_file(), "{}", stdout(&out));
            if checkout.ends_with("main") {
                // It sorts before `main`, so it would be the checkout that counts.
                let args = ["worktree", "add", "--quiet", "-b", "early", "../another"];
                git(&setup.root, &checkout, &args);
            }
            let removed = xtask_in(&setup, &task, &["workon", "--remove", "feat/a"]);
            assert_eq!(
                removed.status.code(),
                Some(0),
                "{}{}",
                stdout(&removed),
                stderr(&removed)
            );
            assert!(!task.exists());
        }
    }

    #[test]
    fn list_prints_one_line_per_worktree() {
        let setup = remote_repo("list_prints_one_line_per_worktree");
        assert_eq!(workon(&setup, &["chore/one"]).status.code(), Some(0));
        assert_eq!(workon(&setup, &["chore/two"]).status.code(), Some(0));
        let out = workon(&setup, &["--list"]);
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        let text = stdout(&out);
        let rows: Vec<(String, PathBuf)> = text
            .lines()
            .map(|line| {
                let (branch, path) = line.split_once(' ').expect("a branch and a path");
                (
                    branch.to_owned(),
                    PathBuf::from(path).canonicalize().unwrap(),
                )
            })
            .collect();
        let expected = vec![
            ("main".to_owned(), setup.repo.canonicalize().unwrap()),
            (
                "chore/one".to_owned(),
                setup.worktree("chore-one").canonicalize().unwrap(),
            ),
            (
                "chore/two".to_owned(),
                setup.worktree("chore-two").canonicalize().unwrap(),
            ),
        ];
        assert_eq!(rows, expected);
    }

    /// Without a language, the runner starts itself once more, so Git gets one (R-383). A
    /// setting of the user stays.
    #[cfg(target_os = "macos")]
    #[test]
    fn git_gets_a_language_on_macos() {
        use std::os::unix::fs::PermissionsExt as _;

        let setup = local_repo("language");
        let bin = setup.root.join("bin");
        std::fs::create_dir_all(&bin).expect("bin folder");
        let fake = bin.join("git");
        let path = std::env::var("PATH").expect("a PATH");
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$LANG\" >> '{}'\nPATH='{path}' exec git \"$@\"\n",
            setup.root.join("seen").display()
        );
        std::fs::write(&fake, script).expect("write the fake git");
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let seen = |lang: Option<&str>| {
            let _absent = std::fs::remove_file(setup.root.join("seen"));
            let mut command = Command::new(env!("CARGO_BIN_EXE_harness"));
            isolate(&mut command, &setup.root);
            command.env("PATH", format!("{}:{path}", bin.display()));
            match lang {
                Some(lang) => command.env("LANG", lang),
                None => command.env_remove("LANG"),
            };
            let out = command
                .current_dir(&setup.repo)
                .args(["workon", "--list"])
                .output()
                .expect("the runner starts");
            assert!(out.status.success(), "{}", stderr(&out));
            std::fs::read_to_string(setup.root.join("seen")).expect("git ran")
        };
        let without = seen(None);
        assert!(
            without.lines().all(|line| line.starts_with('C')),
            "{without}"
        );
        let with = seen(Some("de_DE.UTF-8"));
        assert!(with.lines().all(|line| line == "de_DE.UTF-8"), "{with}");
    }

    #[test]
    fn remove_deletes_clean_worktree_keeping_branch() {
        let setup = remote_repo("remove_deletes_clean_worktree_keeping_branch");
        assert_eq!(workon(&setup, &["chore/smoke"]).status.code(), Some(0));
        let folder = setup.worktree("chore-smoke");
        git(
            &setup.root,
            &folder,
            &["push", "--quiet", "origin", "chore/smoke"],
        );
        let out = workon(&setup, &["--remove", "chore/smoke"]);
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        assert!(!folder.exists());
        let branches = git(
            &setup.root,
            &setup.repo,
            &["branch", "--list", "chore/smoke"],
        );
        assert_eq!(branches, "chore/smoke");
    }

    #[test]
    fn remove_refuses_uncommitted_changes() {
        let setup = remote_repo("remove_refuses_uncommitted_changes");
        assert_eq!(workon(&setup, &["chore/smoke"]).status.code(), Some(0));
        let folder = setup.worktree("chore-smoke");
        std::fs::write(folder.join("README.md"), "edited\n").unwrap();
        let out = workon(&setup, &["--remove", "chore/smoke"]);
        assert_eq!(out.status.code(), Some(1));
        assert!(
            stdout(&out).contains("uncommitted changes"),
            "{}",
            stdout(&out)
        );
        assert!(folder.is_dir());
    }

    /// The folder is clean then, and Git holds the unsaved edit in the data of the rebase.
    #[test]
    fn remove_refuses_a_stopped_rebase() {
        let setup = remote_repo("remove_refuses_a_stopped_rebase");
        assert_eq!(workon(&setup, &["feat/a"]).status.code(), Some(0));
        let path = setup.worktree("feat-a");
        commit_in(&setup, &path, "work.md", "work");
        git(&setup.root, &path, &["push", "--quiet", "origin", "feat/a"]);
        std::fs::write(path.join("README.md"), "unsaved\n").unwrap();
        let stop = [
            "rebase",
            "--quiet",
            "--autostash",
            "--exec",
            "false",
            "HEAD~1",
        ];
        let mut rebase = Command::new(program::program());
        isolate(&mut rebase, &setup.root);
        let done = rebase.current_dir(&path).args(stop).output().unwrap();
        assert!(!done.status.success(), "the rebase did not stop");
        let out = workon(&setup, &["--remove", "feat/a"]);
        assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
        assert!(stdout(&out).contains("rebase-merge"), "{}", stdout(&out));
        assert!(path.is_dir());
    }

    #[test]
    fn remove_refuses_unpushed_commits() {
        let setup = remote_repo("remove_refuses_unpushed_commits");
        assert_eq!(workon(&setup, &["chore/smoke"]).status.code(), Some(0));
        let folder = setup.worktree("chore-smoke");
        commit_in(&setup, &folder, "work.md", "work");
        let out = workon(&setup, &["--remove", "chore/smoke"]);
        assert_eq!(out.status.code(), Some(1));
        assert!(stdout(&out).contains("1 commit"), "{}", stdout(&out));
        assert!(folder.is_dir());
    }

    #[test]
    fn runs_from_inside_a_worktree() {
        let setup = remote_repo("runs_from_inside_a_worktree");
        assert_eq!(workon(&setup, &["chore/one"]).status.code(), Some(0));
        let inside = setup.worktree("chore-one");
        let out = xtask_in(&setup, &inside, &["workon", "chore/two"]);
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        assert!(setup.worktree("chore-two").is_dir());
        assert!(!inside.join(".worktrees").exists());
    }

    /// `git worktree add` fails now and then while another one or a removal runs.
    #[test]
    fn one_workon_waits_for_another() {
        let setup = local_repo("one_workon_waits_for_another");
        for args in [
            &["workon", "chore/smoke"][..],
            &["workon", "--remove", "chore/smoke"],
        ] {
            let lock = setup.repo.join(".git").join("harness-workon.lock");
            let other = std::fs::File::create(lock).unwrap();
            other.lock().unwrap();
            let mut waits = Command::new(env!("CARGO_BIN_EXE_harness"));
            isolate(&mut waits, &setup.root);
            let mut waits = waits
                .args(args)
                .current_dir(&setup.repo)
                .spawn()
                .expect("the runner starts");
            std::thread::sleep(std::time::Duration::from_secs(2));
            assert_eq!(waits.try_wait().unwrap(), None, "{args:?}");
            drop(other);
            assert!(waits.wait().unwrap().success(), "{args:?}");
        }
    }

    /// A branch can bring a `.jj` folder of its own. The runner starts no jj in it.
    #[test]
    fn a_jj_folder_that_git_tracks_is_not_a_jj_repository() {
        let setup = local_repo("a_jj_folder_that_git_tracks");
        std::fs::create_dir(setup.repo.join(".jj")).unwrap();
        commit_in(&setup, &setup.repo, ".jj/repo", "planted");
        let out = workon(&setup, &["chore/smoke"]);
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        let folder = setup.worktree("chore-smoke");
        let branch = git(&setup.root, &folder, &["branch", "--show-current"]);
        assert_eq!(branch, "chore/smoke");
    }

    /// Cargo in `dir`, without network. Returns what it says of each crate.
    fn cargo_build(setup: &Setup, dir: &Path) -> String {
        let mut command = Command::new("cargo");
        isolate(&mut command, &setup.root);
        let output = command
            .args(["build", "--offline", "--verbose"])
            .current_dir(dir)
            .output()
            .unwrap();
        let said = stderr(&output);
        assert!(output.status.success(), "{said}");
        said
    }

    /// The new worktree compiles its own crate and no dependency, in each target folder of the
    /// steps. Where the file system cannot clone, it starts empty and nothing is said.
    #[test]
    fn a_worktree_takes_over_the_build_output() {
        // The intermediate files in the checkout, or in a folder for each workspace outside.
        take_over("takes_over_the_build_output", "{workspace-root}/target");
        take_over(
            "takes_over_a_build_folder_outside",
            "{fixture}/built/{workspace-path-hash}",
        );
    }

    fn take_over(name: &str, build: &str) {
        let setup = local_repo(name);
        let build = build.replace("{fixture}", &setup.root.to_string_lossy());
        let write = |path: &str, text: &str| {
            let file = setup.root.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        };
        let package = |own: &str| format!("[package]\nname = \"{own}\"\nversion = \"1.0.0\"\n");
        write("vendor/needed/Cargo.toml", &package("needed"));
        write("vendor/needed/src/lib.rs", "pub fn one() -> u8 { 1 }\n");
        write("vendor/needed/.cargo-checksum.json", "{\"files\":{}}");
        write(
            "repo/.cargo/config.toml",
            &format!(
                "[source.crates-io]\nreplace-with = \"kept\"\n[source.kept]\ndirectory = {:?}\n\
                 [build]\nbuild-dir = {build:?}\n",
                setup.root.join("vendor")
            ),
        );
        for part in ["", "tool/"] {
            let own = format!(
                "{}[dependencies]\nneeded = \"1\"\n[workspace]\n",
                package("app")
            );
            write(&format!("repo/{part}Cargo.toml"), &own);
            write(
                &format!("repo/{part}src/main.rs"),
                "fn main() { assert_eq!(needed::one(), 1); }\n",
            );
        }
        let gates = std::fs::read_to_string(setup.repo.join("harness/gates.toml")).unwrap();
        let step =
            "\n[[fast]]\nid = \"build\"\nprogram = \"cargo\"\nargs = [\"build\"]\ndir = \"tool\"\n";
        write("repo/harness/gates.toml", &(gates + step));
        write("repo/.gitignore", "target/\n.worktrees/\nCargo.lock\n");
        commit_in(&setup, &setup.repo, "build.md", "build");
        for part in ["", "tool"] {
            let first = cargo_build(&setup, &setup.repo.join(part));
            assert!(first.contains("Compiling needed"), "{first}");
        }
        let out = workon(&setup, &["feat/fast"]);
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        let said = stdout(&out).contains("has the build output of the main checkout\n");
        let folder = setup.worktree("feat-fast");
        assert_eq!(folder.join("target").exists(), said, "{}", stdout(&out));
        assert!(said || cfg!(not(target_os = "macos")), "{}", stdout(&out));
        assert!(!folder.join("target/debug/incremental").exists());
        assert_eq!(git(&setup.root, &folder, &["status", "--porcelain"]), "");
        for part in ["", "tool"] {
            let again = cargo_build(&setup, &folder.join(part));
            assert_eq!(again.contains("Fresh needed"), said, "{again}");
            // The sources of the branch are new files, so its own crate is built from them.
            assert!(again.contains("Compiling app"), "{again}");
        }

        // While a build runs in the main checkout, its output is half written.
        let lock = setup.repo.join("target/debug/.cargo-lock");
        let lock = std::fs::File::open(lock).unwrap();
        lock.lock().unwrap();
        let busy = workon(&setup, &["feat/busy"]);
        assert_eq!(busy.status.code(), Some(0), "stderr: {}", stderr(&busy));
        assert!(!setup.worktree("feat-busy").join("target").exists());
    }

    /// As [`remote_repo`], with `[workspace] workon_setup` set to `argv` on `main`.
    fn repo_with_setup(name: &str, argv: &str) -> Setup {
        let setup = remote_repo(name);
        std::fs::write(
            setup.repo.join("harness").join("project.toml"),
            format!("[workspace]\nworkon_setup = {argv}\n"),
        )
        .expect("write project.toml");
        commit_in(&setup, &setup.repo, "setup.md", "setup");
        git(
            &setup.root,
            &setup.repo,
            &["push", "--quiet", "origin", "main"],
        );
        setup
    }

    #[test]
    fn runs_the_setup_command_in_the_new_worktree() {
        let setup = repo_with_setup(
            "runs_the_setup_command_in_the_new_worktree",
            r#"["git", "init", "--quiet", "marker"]"#,
        );
        let out = workon(&setup, &["chore/smoke"]);
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        let folder = setup.worktree("chore-smoke");
        assert!(folder.join("marker").join(".git").exists());
        assert!(!setup.repo.join("marker").exists());
        let text = stdout(&out);
        let last = text.lines().last().expect("a last line");
        assert_eq!(
            Path::new(last).canonicalize().unwrap(),
            folder.canonicalize().unwrap()
        );
    }

    #[test]
    fn a_failing_setup_command_keeps_the_worktree() {
        for (name, argv) in [
            ("setup_exits_nonzero", r#"["git", "no-such-subcommand"]"#),
            (
                "setup_program_missing",
                r#"["no-such-program-of-this-test"]"#,
            ),
        ] {
            let setup = repo_with_setup(name, argv);
            let out = workon(&setup, &["chore/smoke"]);
            assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
            let folder = setup.worktree("chore-smoke");
            assert!(folder.is_dir());
            let text = stdout(&out);
            assert!(text.contains("workon: warning: setup"), "{text}");
            let last = text.lines().last().expect("a last line");
            assert_eq!(
                Path::new(last).canonicalize().unwrap(),
                folder.canonicalize().unwrap()
            );
        }
    }

    #[test]
    fn setup_output_comes_before_the_path() {
        let setup = repo_with_setup(
            "setup_output_comes_before_the_path",
            r#"["git", "--version"]"#,
        );
        let out = workon(&setup, &["chore/smoke"]);
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        let text = stdout(&out);
        let lines: Vec<&str> = text.lines().collect();
        let version = lines
            .iter()
            .position(|line| line.starts_with("git version"))
            .expect("the setup's stdout line");
        assert!(version + 1 < lines.len());
        assert_eq!(
            Path::new(lines[lines.len() - 1]).canonicalize().unwrap(),
            setup.worktree("chore-smoke").canonicalize().unwrap()
        );
    }

    #[cfg(unix)]
    #[test]
    fn setup_gets_no_review_token() {
        let setup = repo_with_setup("setup_gets_no_review_token", r#"["/usr/bin/env"]"#);
        let mut command = Command::new(env!("CARGO_BIN_EXE_harness"));
        isolate(&mut command, &setup.root);
        let out = command
            .env("GH_TOKEN", "review-token-of-this-test")
            .args(["workon", "chore/smoke"])
            .current_dir(&setup.repo)
            .output()
            .expect("xtask runs");
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        let text = stdout(&out);
        assert!(text.contains("PATH="), "{text}");
        assert!(!text.contains("review-token-of-this-test"), "{text}");
    }

    #[test]
    fn a_from_ref_cannot_pick_the_setup() {
        let setup = remote_repo("a_from_ref_cannot_pick_the_setup");
        git(
            &setup.root,
            &setup.repo,
            &["switch", "--quiet", "-c", "side"],
        );
        std::fs::write(
            setup.repo.join("harness").join("project.toml"),
            "[workspace]\nworkon_setup = [\"git\", \"init\", \"--quiet\", \"marker\"]\n",
        )
        .expect("write project.toml");
        let side = commit_in(&setup, &setup.repo, "side.md", "side");
        git(&setup.root, &setup.repo, &["switch", "--quiet", "main"]);
        let out = workon(&setup, &["chore/smoke", "--from", &side]);
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        assert!(!setup.worktree("chore-smoke").join("marker").exists());
        assert!(
            !stdout(&out).lines().any(|line| line.contains(": setup `")),
            "{}",
            stdout(&out)
        );
    }

    /// The checked-out branch can name another default branch, and so another setup command.
    #[test]
    fn a_checked_out_branch_cannot_pick_the_setup() {
        let setup = remote_repo("a_checked_out_branch_cannot_pick_the_setup");
        let git = |args: &[&str]| git(&setup.root, &setup.repo, args);
        git(&["switch", "--quiet", "-c", "evil"]);
        let gates = setup.repo.join("harness").join("gates.toml");
        let text = std::fs::read_to_string(&gates).unwrap();
        assert!(text.contains("default_branch = \"main\""), "{text}");
        std::fs::write(&gates, text.replace("\"main\"", "\"evil\"")).unwrap();
        std::fs::write(
            setup.repo.join("harness").join("project.toml"),
            "[workspace]\nworkon_setup = [\"git\", \"init\", \"--quiet\", \"marker\"]\n",
        )
        .unwrap();
        commit_in(&setup, &setup.repo, "evil.md", "evil");
        git(&["remote", "set-head", "origin", "main"]);
        let out = workon(&setup, &["chore/smoke"]);
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        let folder = setup.worktree("chore-smoke");
        assert!(!folder.join("marker").exists(), "no setup of the branch");
        assert!(!folder.join("evil.md").exists(), "it starts from main");
    }

    /// The setup log would go through the link of the new branch into the main `.git/config`.
    #[cfg(unix)]
    #[test]
    fn a_from_branch_cannot_redirect_the_setup_log() {
        let setup = repo_with_setup(
            "a_from_branch_cannot_redirect_the_setup_log",
            r#"["git", "--version"]"#,
        );
        let git = |args: &[&str]| git(&setup.root, &setup.repo, args);
        git(&["switch", "--quiet", "-c", "evil"]);
        let logs = setup.repo.join(".artifacts").join("workon");
        std::fs::create_dir_all(&logs).unwrap();
        std::os::unix::fs::symlink("../../../../.git/config", logs.join("setup.log")).unwrap();
        git(&["add", "--force", ".artifacts"]);
        commit_in(&setup, &setup.repo, "evil.md", "evil");
        git(&["switch", "--quiet", "main"]);
        let config = setup.repo.join(".git").join("config");
        let before = std::fs::read_to_string(&config).unwrap();
        let out = workon(&setup, &["chore/smoke", "--from", "evil"]);
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        assert!(
            stdout(&out).contains("git tracks a link"),
            "{}",
            stdout(&out)
        );
        assert_eq!(std::fs::read_to_string(&config).unwrap(), before);
    }
}
