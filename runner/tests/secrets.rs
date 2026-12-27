//! A planted key turns `verify fast` red, and no file or line that the run writes holds a part
//! of it (QM-214).

#[cfg(test)]
mod support;

#[cfg(test)]
mod tests {
    use super::support::Scratch;
    use harness_runner::scaffold::source::own_repo;

    use std::fs;
    use std::path::Path;
    use std::process::Command;

    const PROJECT: &str = "version = 1\n[workspace]\nlayout = \"repo\"\nvcs = \"git\"\n\
                           default_branch = \"main\"\n";
    const GATES: &str = "version = 1\n[repo]\ndefault_branch = \"main\"\n\
                         [[fast]]\nid = \"secrets\"\ncheck = \"secrets\"\n";

    /// Stands for no global Git settings: a global ignore file can hide a planted file.
    const NO_CONFIG: &str = "/dev/null";

    fn quality() -> String {
        let row = |qm: &str, stage: &str| {
            format!(
                "[[row]]\nqm = \"{qm}\"\nstep = \"secrets\"\ntier = \"fast\"\nmode = \"{stage}\"\n\
                 stage = \"{stage}\"\nthreshold = \"0\"\ndirection = \"down\"\ntool = \"harness\"\n"
            )
        };
        let (gate, report) = (row("QM-214", "gate"), row("QM-214.disclosed", "report"));
        format!("version = 1\n{gate}{report}")
    }

    fn git(root: &Path, args: &[&str]) {
        let output = own_repo(&mut Command::new("git"))
            .args(["-c", "user.name=t", "-c", "user.email=t@example.test"])
            .args(["-c", "commit.gpgsign=false", "-c", "core.fsync=none"])
            .args(args)
            .current_dir(root)
            .env("GIT_CONFIG_GLOBAL", NO_CONFIG)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
    }

    /// A project without a commit yet.
    fn new_project(name: &str) -> Scratch {
        let root = Scratch::new(name);
        git(&root, &["init", "--quiet", "--initial-branch", "main"]);
        fs::create_dir(root.join("harness")).unwrap();
        fs::write(root.join("harness/project.toml"), PROJECT).unwrap();
        fs::write(root.join("harness/gates.toml"), GATES).unwrap();
        fs::write(root.join("harness/quality.toml"), quality()).unwrap();
        fs::write(root.join(".gitignore"), ".artifacts/\n.harness/\n").unwrap();
        root
    }

    fn project(name: &str) -> Scratch {
        let root = new_project(name);
        git(&root, &["add", "--all"]);
        git(&root, &["commit", "--quiet", "-m", "chore: start"]);
        git(&root, &["switch", "--quiet", "-c", "feat/x"]);
        root
    }

    fn verify(root: &Path, extra: &[&str]) -> (Option<i32>, String) {
        let output = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
            .args(["verify", "fast", "--step", "secrets"])
            .args(extra)
            .current_dir(root)
            .env("GIT_CONFIG_GLOBAL", NO_CONFIG)
            .env_remove("GITHUB_ACTIONS")
            .env_remove("CI")
            .output()
            .unwrap();
        let text = [output.stdout, output.stderr].concat();
        (output.status.code(), String::from_utf8(text).unwrap())
    }

    /// Fails when a file below `folder` holds `part`. Returns the count of files read.
    fn assert_absent(folder: &Path, part: &str) -> usize {
        let mut files = 0;
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files += assert_absent(&path, part);
            } else {
                let text = String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned();
                assert!(!text.contains(part), "{}", path.display());
                files += 1;
            }
        }
        files
    }

    /// The commit that the message of a `--staged` run asks for.
    fn name_false_alarm(root: &Path, path: &str) {
        let trailer = format!("Not-a-secret: {path} this key opens nothing, a test reads its form");
        let empty = ["commit", "--quiet", "--allow-empty", "--only"];
        let message = ["-m", "docs: name a false alarm", "-m", &trailer];
        git(root, &[&empty[..], &message[..]].concat());
    }

    /// Put together here, so no scanner takes this file for a leak.
    fn key_text() -> String {
        let line = "Zm9vYmFyMTIzZm9vYmF6NDU2cXV4eHl6enkhIUBAIyMkJF".repeat(2);
        let header = ["-----BEGIN OPENSSH ", "PRIVATE KEY-----"].concat();
        format!("{header}\n{line}\n-----END\n")
    }

    /// A project whose commit hook runs `verify --staged` must be able to make its first commit.
    #[test]
    fn a_false_alarm_has_a_way_out_with_no_merge_base() {
        let root = new_project("secrets-no-merge-base");
        for file in ["first.txt", "second.txt"] {
            fs::write(root.join(file), key_text()).unwrap();
            git(&root, &["add", "--all"]);
            // An edit that is not staged makes the run use a private copy of the index.
            fs::write(
                root.join(".gitignore"),
                format!(".artifacts/\n.harness/\n{file}x\n"),
            )
            .unwrap();
            let blocked = verify(&root, &["--staged"]);
            assert_eq!(blocked.0, Some(1), "{}", blocked.1);
            let advice = format!("the commit trailer `Not-a-secret: {file} ");
            assert!(blocked.1.contains(&advice), "{}", blocked.1);
            name_false_alarm(&root, file);
            let named = verify(&root, &["--staged"]);
            assert_eq!(named.0, Some(0), "{}", named.1);
            git(&root, &["commit", "--quiet", "-m", "test: add a key"]);
        }
    }

    #[test]
    fn a_branch_cannot_switch_the_check_off() {
        let root = project("secrets-step-removed");
        fs::write(root.join("notes.txt"), key_text()).unwrap();
        let (none, _) = GATES.split_once("[[fast]]").unwrap();
        let other = "[[fast]]\nid = \"links\"\ncheck = \"links\"\n";
        for gates in [
            format!("{none}{other}"),
            format!("{GATES}when_changed = [\"none/**\"]\n"),
        ] {
            fs::write(root.join("harness/gates.toml"), gates).unwrap();
            git(&root, &["add", "--all"]);
            git(&root, &["commit", "--quiet", "-m", "docs: add a note"]);
            let (code, text) = verify(&root, &[]);
            assert_eq!(code, Some(1), "{text}");
            assert!(
                text.contains("error[secrets]: new secret: private key\n  --> notes.txt:1\n"),
                "{text}"
            );
        }
    }

    #[test]
    fn planted_key_fails_the_fast_tier_and_shows_nowhere() {
        let root = project("secrets-planted");
        let key = key_text();
        let line = key.lines().nth(1).unwrap();
        fs::write(root.join("notes.txt"), format!("a note\n{key}")).unwrap();
        fs::write(root.join("id_ed25519"), &key).unwrap();
        for extra in [&[][..], &["--staged"]] {
            if !extra.is_empty() {
                git(&root, &["add", "--all"]);
            }
            let (code, text) = verify(&root, extra);
            assert_eq!(code, Some(1), "{text}");
            assert!(
                text.contains("\nerror: verify failed: secrets (2 findings); "),
                "{text}"
            );
            assert!(
                text.contains("error[secrets]: new secret: private key\n  --> notes.txt:2\n"),
                "{text}"
            );
            assert!(
                text.contains("error[secrets]: new SSH private key file\n  --> id_ed25519\n"),
                "{text}"
            );
            assert!(!text.contains(&line[..8]), "{text}");
        }
        assert!(assert_absent(&root.join(".artifacts"), &line[..8]) > 0);
        assert!(assert_absent(&root.join(".harness"), &line[..8]) > 0);

        // A hook runs before the commit has a message, so the trailer goes into a commit before it.
        fs::remove_file(root.join("id_ed25519")).unwrap();
        git(&root, &["add", "--all"]);
        let blocked = verify(&root, &["--staged"]).1;
        assert!(
            blocked.contains("git commit --allow-empty --only"),
            "{blocked}"
        );
        name_false_alarm(&root, "notes.txt");
        let named = verify(&root, &["--staged"]);
        assert_eq!(named.0, Some(0), "{}", named.1);
        git(&root, &["commit", "--quiet", "-m", "docs: add a note"]);
        let (code, text) = verify(&root, &[]);
        assert_eq!(code, Some(0), "{text}");
        assert!(
            text.contains("warning[secrets]: new secret: private key\n  --> notes.txt:2\n"),
            "{text}"
        );
    }
}
