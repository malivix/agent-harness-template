//! `init`, `sync` and `upgrade` refuse a folder whose agent settings are the user's own for
//! every project. Each run gets a false home folder inside its own scratch folder.

#[cfg(test)]
mod support;

#[cfg(test)]
mod tests {
    use super::support::Scratch;
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const SETTINGS: &str = "{\"permissions\":{\"ask\":[\"Bash(git push *)\"]}}\n";
    const INIT: &[&str] = &["init", "--yes", "--vcs", "none"];

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Runs harness in `dir`. Returns the exit code and what it wrote to stderr.
    fn run(dir: &Path, args: &[&str], vars: &[(&str, &Path)]) -> (Option<i32>, String) {
        let scratch = Path::new(env!("CARGO_TARGET_TMPDIR"));
        assert!(dir.starts_with(scratch), "{} is no scratch", dir.display());
        assert!(
            vars.iter().any(|(name, _)| *name == "HOME"),
            "no false HOME"
        );
        let mut command = Command::new(env!("CARGO_BIN_EXE_harness"));
        command.env_clear().current_dir(dir).args(args);
        for name in ["PATH", "SYSTEMROOT"] {
            command.envs(std::env::var_os(name).map(|value| (name, value)));
        }
        for (name, value) in vars {
            command.env(name, value);
            if *name == "HOME" {
                command.env("USERPROFILE", value);
            }
        }
        if args.first() != Some(&"sync") {
            command.arg("--from");
            command.arg(Path::new(env!("CARGO_MANIFEST_DIR")).join(".."));
        }
        let output = command.stdin(std::process::Stdio::null()).output().unwrap();
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), said)
    }

    /// Each file and folder below `top`, with the text of a file. It follows no link.
    fn tree(top: &Path) -> BTreeMap<PathBuf, String> {
        let mut found = BTreeMap::new();
        let mut folders = vec![top.to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let entry = entry.unwrap();
                let is_dir = entry.file_type().unwrap().is_dir();
                let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
                found.insert(entry.path(), text);
                if is_dir {
                    folders.push(entry.path());
                }
            }
        }
        found
    }

    fn assert_refused(top: &Path, dir: &Path, args: &[&str], vars: &[(&str, &Path)]) {
        let before = tree(top);
        let (code, said) = run(dir, args, vars);
        let case = format!("{args:?} in {} with {vars:?}: {said}", dir.display());
        assert_eq!(code, Some(2), "{case}");
        assert_eq!(said.lines().count(), 1, "{case}");
        assert!(said.contains("in a project folder"), "{case}");
        assert!(tree(top) == before, "it wrote: {case}");
    }

    /// A scratch folder with a home folder `home`, its global settings and a folder `app`.
    fn setup(name: &str) -> (Scratch, PathBuf, PathBuf) {
        let top = Scratch::new(name);
        let (home, app) = (top.join("home"), top.join("home/work/app"));
        write(&home.join(".claude/settings.json"), SETTINGS);
        write(&home.join(".codex/config.toml"), "");
        write(&app.join("README.md"), "app\n");
        (top, home, app)
    }

    #[test]
    fn init_refuses_the_home_folder_and_its_parents() {
        let (top, home, _) = setup("home-init");
        for dir in [home.clone(), home.join("work/.."), top.to_path_buf()] {
            assert_refused(&top, &dir, INIT, &[("HOME", &home)]);
        }
    }

    #[test]
    fn init_refuses_the_global_agent_folders() {
        let (top, home, app) = setup("home-global");
        let other = top.join("other");
        std::fs::create_dir(&other).unwrap();
        for (variable, folder) in [("CLAUDE_CONFIG_DIR", ".claude"), ("CODEX_HOME", ".codex")] {
            // The first two are not there yet, and the second is a relative path.
            for (dir, value) in [
                (&app, app.join(folder)),
                (&app, PathBuf::from(folder)),
                (&other, other.clone()),
            ] {
                let vars = [("HOME", &*home), (variable, &*value)];
                assert_refused(&top, dir, INIT, &vars);
            }
            assert_refused(&top, &home.join(folder), INIT, &[("HOME", &home)]);
        }
    }

    /// A false `HOME` hides the real one; the agents' own session folders still show it.
    #[test]
    fn init_refuses_a_home_folder_that_home_does_not_name() {
        for sessions in [".claude/projects", ".codex/sessions"] {
            let (top, home, _) = setup("home-other");
            std::fs::create_dir_all(home.join(sessions)).unwrap();
            assert_refused(&top, &home, INIT, &[("HOME", &top.join("elsewhere"))]);
        }
    }

    #[cfg(unix)]
    #[test]
    fn init_refuses_global_settings_behind_a_link() {
        use std::os::unix::fs::symlink;
        let (top, home, app) = setup("home-links");
        let vars = [("HOME", &*home)];
        symlink(&home, top.join("to-home")).unwrap();
        assert_refused(&top, &top.join("to-home"), INIT, &vars);
        assert_refused(&top, &home, INIT, &[("HOME", &top.join("to-home"))]);
        for (folder, file) in [(".claude", "settings.json"), (".codex", "config.toml")] {
            symlink(home.join(folder), app.join(folder)).unwrap();
            assert_refused(&top, &app, INIT, &vars);
            std::fs::remove_file(app.join(folder)).unwrap();
            // The user keeps the global file in a project and links to it from home.
            write(&app.join(folder).join(file), "");
            std::fs::remove_file(home.join(folder).join(file)).unwrap();
            symlink(app.join(folder).join(file), home.join(folder).join(file)).unwrap();
            assert_refused(&top, &app, INIT, &vars);
            std::fs::remove_dir_all(app.join(folder)).unwrap();
        }
    }

    #[test]
    fn sync_and_upgrade_refuse_too_and_a_project_below_home_works() {
        let (top, home, app) = setup("home-writers");
        let global = home.join(".claude");
        let vars = [("HOME", &*home), ("CLAUDE_CONFIG_DIR", &*global)];
        let (code, said) = run(&app, INIT, &vars);
        assert_eq!(code, Some(0), "{said}");
        // A worktree that an agent keeps in its global folder is a project too.
        let nested = home.join(".codex/worktrees/a");
        std::fs::create_dir_all(&nested).unwrap();
        let (nested_code, nested_said) = run(&nested, INIT, &vars);
        assert_eq!(nested_code, Some(0), "{nested_said}");
        assert_eq!(
            std::fs::read_to_string(global.join("settings.json")).unwrap(),
            SETTINGS
        );

        std::fs::remove_file(app.join(".claude/settings.json")).unwrap();
        for args in [&["sync"][..], &["sync", "--pinned"], &["upgrade"], INIT] {
            assert_refused(&top, &app, args, &[("HOME", &app)]);
        }
        let (synced, sync_said) = run(&app, &["sync"], &vars);
        assert_eq!(synced, Some(0), "{sync_said}");
        assert!(app.join(".claude/settings.json").is_file());
    }
}
