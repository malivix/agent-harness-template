//! Two checkouts that share one Cargo build folder must not pass on each other's code.
//!
//! Cargo names a crate by its path in the workspace and compares file times only. So a crate
//! that was edited before the other checkout built counts as built.

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const GATES: &str = r#"version = 1
[repo]
default_branch = "main"

[[fast]]
id = "unit"
program = "cargo"
args = ["test", "--quiet", "--offline"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 120
"#;

    const QUALITY: &str = r#"version = 1
[[row]]
qm = "QM-01"
step = "unit"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "cargo"
"#;

    fn write(root: &Path, path: &str, text: &str) {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    /// A project in `base/<name>` whose one test passes when `one()` returns 1.
    fn project(base: &Path, name: &str, one: u8) -> PathBuf {
        let root = base.join(name);
        let layout = "version = 1\n[workspace]\nlayout = \"folder\"\nvcs = \"none\"\n";
        write(&root, "harness/project.toml", layout);
        write(&root, "harness/gates.toml", GATES);
        write(&root, "harness/quality.toml", QUALITY);
        let manifest = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
        write(
            &root,
            "Cargo.toml",
            &format!("{manifest}\n[workspace]\n[lib]\ndoctest = false\n"),
        );
        let code = format!("pub fn one() -> u8 {{\n    {one}\n}}\n");
        let test = "#[test]\nfn is_one() {\n    assert_eq!(one(), 1);\n}\n";
        write(&root, "src/lib.rs", &format!("{code}{test}"));
        root
    }

    fn verify(root: &Path, env: &[(&str, &Path)]) -> (bool, String) {
        let done = Command::new(env!("CARGO_BIN_EXE_harness"))
            .args(["verify", "fast", "--step", "unit"])
            .current_dir(root)
            .env_remove("CI")
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("CARGO_BUILD_TARGET_DIR")
            .env_remove("CARGO_BUILD_BUILD_DIR")
            .envs(env.iter().copied())
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&done.stdout).into_owned();
        (
            done.status.success(),
            text + &String::from_utf8_lossy(&done.stderr),
        )
    }

    #[test]
    fn a_checkout_does_not_pass_on_the_code_of_another() {
        let base = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("shared-build-{}", std::process::id()));
        let shared = base.join("shared");
        let env = [
            ("CARGO_TARGET_DIR", shared.as_path()),
            ("CARGO_BUILD_BUILD_DIR", shared.as_path()),
        ];
        // Both agents edit, then the first one builds.
        let good = project(&base, "good", 1);
        let bad = project(&base, "bad", 2);
        let (passed, text) = verify(&good, &env);
        assert!(passed, "{text}");
        let (wrong, report) = verify(&bad, &env);
        assert!(
            !wrong && report.contains("test `is_one` failed"),
            "{report}"
        );
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// A folder that holds the path of the workspace is not shared, so it stays as the person
    /// set it, and builds by hand and by the harness are the same.
    #[test]
    fn a_folder_for_each_workspace_stays() {
        let base = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("own-build-{}", std::process::id()));
        let root = project(&base, "one", 1);
        let own = "[build]\nbuild-dir = \"../build/{workspace-path-hash}\"\n";
        write(&root, ".cargo/config.toml", own);
        let (passed, text) = verify(&root, &[]);
        assert!(passed, "{text}");
        let mut names = Vec::new();
        // Only the names below `build`: the harness that runs this test can add a folder above it.
        let build = base.join("build");
        let mut folders = vec![build.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                names.push(path.strip_prefix(&build).unwrap().display().to_string());
                if path.is_dir() {
                    folders.push(path);
                }
            }
        }
        assert!(names.iter().any(|name| name.contains("app-")), "{names:?}");
        assert!(
            !names.iter().any(|name| name.contains("harness-")),
            "{names:?}"
        );
        std::fs::remove_dir_all(&base).unwrap();
    }
}
