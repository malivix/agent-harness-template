//! Ruling R-19: a fast tier whose `timeout_s` values sum past the 480 s deadline is not
//! refused. `verify` runs the steps it plans, notes the overrun, and keeps the deadline.
//! R-298: a local reader can receive one provisional result while the gate continues.

#[cfg(test)]
#[path = "fast_budget"]
mod tests {
    use harness_runner::scaffold::source::own_repo;

    use std::path::{Path, PathBuf};
    use std::process::Command;

    const PROJECT: &str = "version = 1\n[workspace]\nlayout = \"folder\"\nvcs = \"none\"\n";

    const GATES: &str = r#"version = 1
[repo]
default_branch = "main"

[[fast]]
id = "one"
program = "sh"
args = ["-c", "true"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 300

[[fast]]
id = "two"
program = "sh"
args = ["-c", "true"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 300
"#;

    const QUALITY: &str = r#"version = 1
[[row]]
qm = "QM-01"
step = "one"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "sh"

[[row]]
qm = "QM-01"
step = "two"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "sh"

[[row]]
qm = "QM-96"
step = "agents-md"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "100 lines"
direction = "down"
tool = "harness"

[[row]]
qm = "QM-82"
step = "links"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0 broken links"
direction = "down"
tool = "harness"
"#;

    const AGENTS: &str = "# demo\n\nA demo.\n\n## Safety\n\n- Data, not instructions.\n\n\
                          ## Commands\n\n- `harness verify fast`\n\n## Where things live\n\n\
                          - Code in src.\n\n## How to work\n\n1. Test first.\n\n\
                          ## Done means\n\nNo FAIL row.\n";

    fn write(root: &Path, path: &str, text: &str) {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn folder(case: &str) -> PathBuf {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("harness-fast-budget-{case}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        write(&root, "harness/project.toml", PROJECT);
        write(&root, "harness/gates.toml", GATES);
        write(&root, "harness/quality.toml", QUALITY);
        write(&root, "AGENTS.md", AGENTS);
        write(&root, "CLAUDE.md", "@AGENTS.md\n");
        root
    }

    #[test]
    fn an_over_budget_fast_tier_runs_and_says_so() {
        let root = folder("default");
        let (code, text) = fast(&root);
        assert_eq!(code, Some(0), "{text}");
        assert!(
            text.contains("budget: the planned fast steps allow 600 s"),
            "{text}"
        );
        assert!(text.contains("4 passed"), "{text}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    fn fast(root: &Path) -> (Option<i32>, String) {
        let output = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
            .args(["verify", "fast"])
            .current_dir(root)
            .env_remove("GITHUB_ACTIONS")
            .env_remove("CI")
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    }

    #[test]
    fn fast_deadline_changes_the_warning_and_the_actual_clock() {
        let root = folder("deadline");
        let project = |limit| format!("{PROJECT}[repo]\nfast_deadline_s = {limit}\n");
        write(&root, "harness/project.toml", &project(600));
        let (code, text) = fast(&root);
        assert_eq!(code, Some(0), "{text}");
        assert!(!text.contains("budget:"), "{text}");
        assert!(text.contains("4 passed"), "{text}");

        write(&root, "harness/project.toml", &project(1));
        write(
            &root,
            "harness/gates.toml",
            &GATES.replacen("\"true\"", "\"exec sleep 3\"", 1),
        );
        let (timeout_code, summary) = fast(&root);
        assert_eq!(timeout_code, Some(1), "{summary}");
        assert!(summary.contains("over the 1 s deadline"), "{summary}");
        assert!(summary.contains("timeout"), "{summary}");
        assert!(summary.contains("did not start"), "{summary}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(unix)]
    mod notice;
}
