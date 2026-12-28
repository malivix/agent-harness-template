//! A step that only reports never makes a run red, whatever happens to it. It says in one line
//! that it broke.

#[cfg(test)]
#[cfg(unix)]
#[path = "support/mod.rs"]
mod support;

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::support::Scratch;
    use harness_runner::scaffold::source::own_repo;
    use std::path::Path;
    use std::process::Command;

    fn write(root: &Path, path: &str, text: &str) {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn git(root: &Path, args: &[&str]) -> String {
        let done = own_repo(&mut Command::new("git"))
            .current_dir(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .output()
            .unwrap();
        assert!(done.status.success(), "{args:?}: {done:?}");
        String::from_utf8(done.stdout).unwrap().trim().to_owned()
    }

    /// A project on a branch, whose fast steps are a sound one and `step`.
    fn project(name: &str, step: &str) -> Scratch {
        let root = Scratch::new(name);
        let sound = "[[fast]]\nid = \"sound\"\nprogram = \"true\"\nparser = \"exit-code\"\nmeasure = \"QM-01\"\n";
        write(
            &root,
            "harness/gates.toml",
            &format!("version = 1\n[repo]\ndefault_branch = \"main\"\n{sound}{step}"),
        );
        let row = |id: &str, stage: &str| {
            format!(
                "[[row]]\nqm = \"QM-01\"\nstep = \"{id}\"\ntier = \"fast\"\nmode = \"{stage}\"\n\
                 stage = \"{stage}\"\nthreshold = \"0\"\ndirection = \"down\"\ntool = \"sh\"\n"
            )
        };
        write(
            &root,
            "harness/quality.toml",
            &format!(
                "version = 1\n{}{}",
                row("sound", "gate"),
                row("seen", "report")
            ),
        );
        write(
            &root,
            "harness/tools.toml",
            "[tool.absent-tool]\nversion = \"1.2.3\"\nsource = \"https://example.test\"\n",
        );
        write(
            &root,
            "harness/project.toml",
            "version = 1\n[workspace]\nlayout = \"folder\"\nvcs = \"git\"\n",
        );
        write(&root, ".gitignore", ".harness/\n.artifacts/\n");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["add", "-A"]);
        // Plumbing, so the settings for signing and hooks of the caller play no part.
        let tree = git(&root, &["write-tree"]);
        let start = git(&root, &["commit-tree", &tree, "-m", "chore: start"]);
        git(&root, &["update-ref", "HEAD", &start]);
        git(&root, &["switch", "-q", "-c", "feat/a"]);
        write(&root, "a.txt", "two\n");
        root
    }

    fn verify(root: &Path) -> (Option<i32>, String) {
        let mut run = Command::new(env!("CARGO_BIN_EXE_harness"));
        run.args(["verify", "fast", "--step", "sound", "--step", "seen"])
            .current_dir(root);
        for (name, _) in std::env::vars_os() {
            let text = name.to_string_lossy();
            if text.starts_with("GITHUB_") || text == "CI" {
                run.env_remove(name);
            }
        }
        let done = run.output().unwrap();
        let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
        (done.status.code(), text)
    }

    #[test]
    fn a_broken_report_step_leaves_the_run_green() {
        let own = "[[fast]]\nid = \"seen\"\nreport_only = true\nparser = \"exit-code\"\nmeasure = \"QM-01\"\n";
        for (name, keys) in [
            ("report-absent", "program = \"no-such-program-here\"\n"),
            (
                "report-tool",
                "program = \"true\"\ntool = \"absent-tool\"\n",
            ),
            (
                "report-pin",
                "program = \"true\"\ntool = \"unknown-tool\"\n",
            ),
            (
                "report-late",
                "program = \"sleep\"\nargs = [\"30\"]\ntimeout_s = 1\n",
            ),
            (
                "report-folder",
                "program = \"true\"\ndir = \"no/such/folder\"\n",
            ),
        ] {
            let root = project(name, &format!("{own}{keys}"));
            let (code, text) = verify(&root);
            assert_eq!(code, Some(0), "{name}: {text}");
            let said = text
                .lines()
                .filter(|line| line.starts_with("warning: seen: broke: "));
            assert_eq!(said.count(), 1, "{name}: {text}");
            assert!(
                text.contains("verify passed: 1 check in "),
                "{name}: {text}"
            );
        }
    }

    fn as_gate(root: &Path) {
        let path = "harness/quality.toml";
        let quality = std::fs::read_to_string(root.join(path)).unwrap();
        write(root, path, &quality.replace("\"report\"", "\"gate\""));
    }

    /// The same fault of a step that gates stays red.
    #[test]
    fn a_broken_gate_step_still_fails_the_run() {
        let own = "[[fast]]\nid = \"seen\"\nparser = \"exit-code\"\nmeasure = \"QM-01\"\n";
        let root = project("gate-exit", &format!("{own}program = \"false\"\n"));
        as_gate(&root);
        let (found, text) = verify(&root);
        assert_eq!(found, Some(1), "{text}");
    }

    /// Every other check still runs, and a failure among them decides the exit code.
    #[test]
    fn a_missing_tool_stops_only_the_check_that_needs_it() {
        let own = "[[fast]]\nid = \"seen\"\nparser = \"exit-code\"\nmeasure = \"QM-01\"\n\
                   program = \"true\"\ntool = \"absent-tool\"\n";
        let root = project("gate-tool", own);
        as_gate(&root);
        let (code, text) = verify(&root);
        assert_eq!(code, Some(4), "{text}");
        let fact = "error[seen]: did not run: absent-tool 1.2.3 is not installed\n";
        assert!(text.contains(fact), "{text}");
        assert!(text.contains("tools install"), "{text}");
        let last = "\nerror: verify incomplete: 1 check did not run (seen); 1 check passed in ";
        assert!(text.contains(last), "{text}");

        let gates = std::fs::read_to_string(root.join("harness/gates.toml")).unwrap();
        let red = gates.replacen("\"true\"", "\"false\"", 1);
        write(&root, "harness/gates.toml", &red);
        let (failed, both) = verify(&root);
        assert_eq!(failed, Some(1), "{both}");
        assert!(both.contains(fact), "{both}");
        assert!(both.contains("\nerror: verify failed: sound ("), "{both}");
        assert!(both.contains("; 1 did not run (seen)\n"), "{both}");
    }
}
