//! `workon`, `verify` and `doctor` in a colocated jj repository. Each test does nothing where
//! jj is not installed.

#[cfg(all(test, unix))]
mod support;

#[cfg(all(test, unix))]
#[path = "support/toolchain.rs"]
mod toolchain;

#[cfg(all(test, unix))]
mod tests {
    use super::support::Scratch;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};

    /// The step fails on the word `bad` and adds a line to `runs.log`, which Git ignores.
    const GATES: &str = r#"version = 1
[repo]
default_branch = "main"

[[fast]]
id = "count"
program = "sh"
args = ["-c", "echo run >> runs.log; ! grep -rq bad src"]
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

    const PROJECT: &str = "version = 1\n[workspace]\nlayout = \"folder\"\nvcs = \"git\"\n";

    /// `repo/` is the main checkout and `origin.git/` its bare remote.
    struct Setup {
        base: Scratch,
        repo: PathBuf,
    }

    fn write(root: &Path, path: &str, text: &str) {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn text(out: &Output) -> String {
        String::from_utf8([out.stdout.clone(), out.stderr.clone()].concat()).unwrap()
    }

    impl Setup {
        /// `None` where jj is not installed.
        fn new() -> Option<Self> {
            if Command::new("jj").arg("--version").output().is_err() {
                eprintln!("jj is not on PATH, so this test did nothing");
                return None;
            }
            let base = Scratch::new("jj-cli");
            let person = "[user]\nname = \"Trial\"\nemail = \"trial@example.test\"\n";
            write(&base, "gitconfig", person);
            write(&base, "jj.toml", person);
            let repo = base.join("repo");
            write(&repo, "harness/gates.toml", GATES);
            write(&repo, "harness/quality.toml", QUALITY);
            write(&repo, "harness/project.toml", PROJECT);
            let ignored = "runs.log\n.harness/\n.artifacts/\n.worktrees/\ntarget/\n";
            write(&repo, ".gitignore", ignored);
            write(&repo, "src/a.txt", "one\n");
            let origin = base.join("origin.git").display().to_string();
            let setup = Self { base, repo };
            for args in [
                &["init", "-q", "-b", "main", "--template="][..],
                &["add", "-A"],
                &["commit", "-q", "-m", "chore: start"],
                &["init", "-q", "--bare", "-b", "main", &origin],
                &["remote", "add", "origin", &origin],
                &["push", "-q", "origin", "main"],
                &["remote", "set-head", "origin", "main"],
            ] {
                setup.git(&setup.repo, args);
            }
            setup.jj(&setup.repo, &["git", "init", "--colocate"]);
            Some(setup)
        }

        /// A program that reads no setting of the person who runs the test.
        fn command(&self, program: &str, dir: &Path, args: &[&str]) -> Output {
            let mut command = Command::new(program);
            command.env_clear();
            super::toolchain::share(&mut command);
            command
                .env("PATH", std::env::var_os("PATH").unwrap())
                .env("LANG", "C")
                .env("HOME", &*self.base)
                .env("TMPDIR", &*self.base)
                .env("JJ_CONFIG", self.base.join("jj.toml"))
                .env("GIT_CONFIG_GLOBAL", self.base.join("gitconfig"))
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .current_dir(dir)
                .args(args)
                .output()
                .unwrap()
        }

        fn run(&self, program: &str, dir: &Path, args: &[&str]) -> String {
            let out = self.command(program, dir, args);
            assert!(out.status.success(), "{program} {args:?}: {}", text(&out));
            String::from_utf8(out.stdout).unwrap().trim().to_owned()
        }

        fn git(&self, dir: &Path, args: &[&str]) -> String {
            self.run("git", dir, args)
        }

        fn jj(&self, dir: &Path, args: &[&str]) -> String {
            self.run("jj", dir, args)
        }

        /// Runs the runner, which must exit with `code`. Returns its output.
        fn harness(&self, code: i32, dir: &Path, args: &[&str]) -> String {
            let out = self.command(env!("CARGO_BIN_EXE_harness"), dir, args);
            assert_eq!(out.status.code(), Some(code), "{args:?}: {}", text(&out));
            text(&out)
        }

        /// Runs `workon` with `args` and returns the new folder, the last line of the output.
        fn workon(&self, args: &[&str]) -> PathBuf {
            let out = self.harness(0, &self.repo, &[&["workon"], args].concat());
            PathBuf::from(out.lines().last().unwrap())
        }

        /// Starts the task `name` with one commit of `src/a.txt`.
        fn task(&self, name: &str) -> PathBuf {
            let folder = self.workon(&[name]);
            write(&folder, "src/a.txt", "two\n");
            self.jj(&folder, &["commit", "src/a.txt", "-m", "feat: two"]);
            folder
        }
    }

    #[test]
    fn workon_lists_and_removes_a_workspace() {
        let Some(setup) = Setup::new() else { return };
        let folder = setup.workon(&["feat/a"]);
        assert!(folder.join(".jj").is_dir() && folder.join(".git").is_file());
        setup.workon(&["feat/odd-.name--"]);
        // A worktree on a disk that is away must stay registered.
        let away = setup.repo.join(".worktrees/away");
        let add = ["worktree", "add", "-q", "--detach", ".worktrees/away"];
        setup.git(&setup.repo, &add);
        std::fs::rename(&away, setup.base.join("away")).unwrap();

        let list = setup.harness(0, &setup.repo, &["workon", "--list"]);
        for name in ["main ", "feat/a ", "feat/odd-.name-- "] {
            assert!(list.lines().any(|line| line.starts_with(name)), "{list}");
        }
        // A task begins with an empty change, which is no work.
        let idle = ["workon", "--remove", "feat/odd-.name--"];
        setup.harness(0, &setup.repo, &idle);

        let remove = |code| setup.harness(code, &setup.repo, &["workon", "--remove", "feat/a"]);
        write(&folder, "src/a.txt", "two\n");
        let dirty = remove(1);
        assert!(dirty.contains("uncommitted changes"), "{dirty}");
        setup.jj(&folder, &["commit", "src/a.txt", "-m", "feat: two"]);
        let unpushed = remove(1);
        assert!(unpushed.contains("1 commit"), "{unpushed}");
        setup.jj(&folder, &["bookmark", "set", "feat/a", "-r", "@-"]);
        setup.jj(&folder, &["git", "push", "-b", "feat/a"]);
        remove(0);
        assert!(!folder.exists());
        let names = setup.jj(&setup.repo, &["workspace", "list"]);
        assert!(!names.contains("feat-"), "{names}");
        let trees = setup.git(&setup.repo, &["worktree", "list"]);
        assert!(trees.contains(".worktrees/away"), "{trees}");
        // The bookmark stays, so the name is taken, and the task can go on.
        setup.harness(1, &setup.repo, &["workon", "feat/a"]);
        let again = setup.workon(&["feat/a", "--from", "feat/a"]);
        let text = std::fs::read_to_string(again.join("src/a.txt")).unwrap();
        assert_eq!(text, "two\n");
        let here = setup.jj(&again, &["log", "--no-graph", "-r", "@", "-T", "bookmarks"]);
        assert!(here.contains("feat/a"), "{here}");
    }

    /// Git alone would remove the folder and leave a workspace that blocks the name in jj.
    #[test]
    fn workon_removes_nothing_where_jj_does_not_run() {
        let Some(setup) = Setup::new() else { return };
        let folder = setup.workon(&["feat/a"]);
        let git = setup.run("sh", &setup.repo, &["-c", "command -v git"]);
        let only_git = setup.base.join("only-git");
        write(
            &only_git,
            "git",
            &format!("#!/bin/sh\nexec '{git}' \"$@\"\n"),
        );
        setup.run("chmod", &only_git, &["+x", "git"]);

        let harness = env!("CARGO_BIN_EXE_harness");
        let line = "PATH=\"$1\" exec \"$2\" workon --remove feat/a";
        let args = ["-c", line, "sh", only_git.to_str().unwrap(), harness];
        let out = setup.command("/bin/sh", &setup.repo, &args);
        assert!(!out.status.success(), "{}", text(&out));
        assert!(text(&out).contains("install jj"), "{}", text(&out));
        assert!(folder.exists());
        setup.harness(0, &setup.repo, &["workon", "--remove", "feat/a"]);
    }

    /// Another session rewrote the change of the main checkout, so jj calls its files stale.
    #[test]
    fn workon_removes_a_task_beside_a_stale_main_checkout() {
        let Some(setup) = Setup::new() else { return };
        let folder = setup.workon(&["feat/a"]);
        write(&setup.repo, "src/b.txt", "main\n");
        setup.jj(&setup.repo, &["status"]);
        setup.jj(&folder, &["abandon", "default@"]);

        setup.harness(0, &setup.repo, &["workon", "--remove", "feat/a"]);
        assert!(!folder.exists());
        let names = setup.jj(&setup.repo, &["workspace", "list", "--ignore-working-copy"]);
        assert!(!names.contains("feat-a"), "{names}");
        assert!(setup.repo.join("src/b.txt").exists());
    }

    /// `--from` takes a Git name, which jj spells in another way, or a jj change.
    #[test]
    fn workon_from_takes_git_and_jj_names() {
        let Some(setup) = Setup::new() else { return };
        let first = setup.task("feat/a");
        let show = ["log", "--no-graph", "-r", "@-", "-T", "change_id.short()"];
        let change = setup.jj(&first, &show);
        for (name, from, has) in [
            ("feat/from-1", "origin/main", "one\n"),
            ("feat/from-2", "feat/a", "two\n"),
            ("feat/from-3", &change, "two\n"),
        ] {
            let folder = setup.workon(&[name, "--from", from]);
            let text = std::fs::read_to_string(folder.join("src/a.txt")).unwrap();
            assert_eq!(text, has, "{from}");
        }
        let unknown = ["workon", "feat/b", "--from", "no-such"];
        setup.harness(1, &setup.repo, &unknown);
        assert!(!setup.repo.join(".worktrees/feat-b").exists());
    }

    /// Git keeps a branch as a file, so `feat` leaves no room for `feat/a`. jj only warns.
    #[test]
    fn workon_refuses_a_name_that_git_cannot_hold() {
        let Some(setup) = Setup::new() else { return };
        setup.git(&setup.repo, &["branch", "feat"]);
        setup.harness(1, &setup.repo, &["workon", "feat/a"]);
        assert!(!setup.repo.join(".worktrees/feat-a").exists());
        setup.git(&setup.repo, &["branch", "-D", "feat"]);
        setup.workon(&["feat/a"]);
    }

    /// The forge squashed the branch and deleted it, and another session fetched. jj then drops
    /// the pushed commit, and the task folder is stale.
    #[test]
    fn a_merged_task_can_go() {
        let Some(setup) = Setup::new() else { return };
        let folder = setup.task("feat/a");
        setup.jj(&folder, &["git", "push", "-b", "feat/a"]);
        let squash = ["commit-tree", "HEAD^{tree}", "-p", "origin/main", "-m", "s"];
        let to_main = format!("{}:refs/heads/main", setup.git(&folder, &squash));
        let forge = ["push", "-q", "origin", &to_main, ":refs/heads/feat/a"];
        setup.git(&folder, &forge);
        setup.jj(&setup.repo, &["git", "fetch"]);

        setup.harness(0, &setup.repo, &["workon", "--remove", "feat/a"]);
        assert!(!folder.exists());
    }

    /// Six sessions in one repository at the same time, each with its own task.
    #[test]
    fn six_sessions_at_once_lose_no_file() {
        let Some(setup) = Setup::new() else { return };
        let names = ["s0", "s1", "s2", "s3", "s4", "s5"];
        let session = |name: &str| {
            let folder = setup.workon(&[&format!("feat/{name}")]);
            for step in 0..3 {
                let file = format!("src/{name}-{step}.txt");
                write(&folder, &file, "text\n");
                setup.jj(&folder, &["commit", &file, "-m", "feat: part"]);
            }
            let branch = format!("feat/{name}");
            setup.jj(&folder, &["bookmark", "set", &branch, "-r", "@-"]);
        };
        std::thread::scope(|scope| {
            for name in names {
                scope.spawn(move || session(name));
            }
        });
        for name in names {
            let range = format!("origin/main..feat/{name}");
            let files = setup.git(&setup.repo, &["diff", "--name-only", &range]);
            assert_eq!(files.lines().count(), 3, "{name}: {files}");
        }
    }

    #[test]
    fn verify_judges_the_files_of_a_workspace() {
        let Some(setup) = Setup::new() else { return };
        let folder = setup.task("feat/a");
        let verify = |code| setup.harness(code, &folder, &["verify", "fast", "--step", "count"]);
        let first = verify(0);
        assert!(first.contains("verify passed: 1 check in "), "{first}");
        let again = verify(0);
        assert!(again.contains("so not run again: count"), "{again}");
        write(&folder, "src/a.txt", "bad\n");
        let bad = verify(1);
        assert!(bad.contains("error[count]: "), "{bad}");
        assert!(!setup.repo.join("runs.log").exists(), "the main checkout");
    }

    #[test]
    fn a_plain_git_worktree_gets_one_warning() {
        let Some(setup) = Setup::new() else { return };
        let add = ["worktree", "add", "-q", "-b", "feat/b", ".worktrees/plain"];
        setup.git(&setup.repo, &add);
        let plain = setup.repo.join(".worktrees/plain");
        let workspace = setup.workon(&["feat/a"]);
        for args in [
            &["verify", "fast", "--step", "count"][..],
            &["doctor"],
            &["doctor", "--quiet"],
        ] {
            for (dir, count) in [(&plain, 1), (&workspace, 0), (&setup.repo, 0)] {
                let out = text(&setup.command(env!("CARGO_BIN_EXE_harness"), dir, args));
                let found = out.matches("use git in this folder").count();
                assert_eq!(found, count, "{args:?} in {}: {out}", dir.display());
            }
        }
    }
}
