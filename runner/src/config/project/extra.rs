//! The tables of `harness/project.toml` that `init`, `sync` and `upgrade` read and that nexo's
//! xtask never had: `[owner]`, `[forge]`, `[ci]`, `[quality]`, `[hooks]` and `[[test_list]]`.
//! Their defaults are the template's values, since nexo has no such keys to round-trip.

use serde::Deserialize;

/// `[owner]`: the person who decides, and the account agents push as.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Owner {
    /// The owner's name, as the docs say it.
    pub name: String,
    /// The forge login; CODEOWNERS names it for each protected path.
    pub login: String,
    /// How to report a vulnerability (SEC-13).
    pub contact: String,
    /// The machine user agents push as; empty means the owner's account (GIT-15).
    pub bot_login: String,
}

impl Default for Owner {
    fn default() -> Self {
        Self {
            name: "the owner".to_owned(),
            login: "owner-login".to_owned(),
            contact: "private vulnerability reporting on the forge".to_owned(),
            bot_login: String::new(),
        }
    }
}

/// `[forge]`: where pull requests and CI live.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Forge {
    /// `github` or `none`.
    pub kind: String,
    /// The places a CODEOWNERS file may sit; `sync` writes the first.
    pub codeowners: Vec<String>,
    /// The `runs-on` labels of every CI job.
    pub ci_runner: Vec<String>,
    /// The one job the branch ruleset requires.
    pub required_job: String,
    /// The rulesets the owner sets in forge settings (T4); documentation only.
    pub rulesets: Vec<String>,
}

impl Default for Forge {
    fn default() -> Self {
        Self {
            kind: "github".to_owned(),
            codeowners: strings(&[".github/CODEOWNERS", "CODEOWNERS", "docs/CODEOWNERS"]),
            ci_runner: strings(&["ubuntu-latest"]),
            required_job: "required".to_owned(),
            rulesets: strings(&["linear-history", "signed-commits"]),
        }
    }
}

/// `[ci]`: what the generated workflow installs before it calls the runner.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Ci {
    /// The Rust toolchain that builds the runner, and the rust pack's toolchain.
    pub rust_toolchain: String,
    /// The toolchain components.
    pub rust_components: Vec<String>,
    /// The shell line that installs the runner binary. Empty (the default): the pinned runner
    /// of `[harness] template_repo` at `v<[project] runner_version>` (S13).
    pub install_harness: String,
    /// The gh CLI version.
    pub gh_version: String,
    /// Extra setup lines from the packs, such as a Python or Node setup; one `run:` each.
    pub setup: Vec<String>,
    /// The cron lines of the scheduled workflow; empty writes no scheduled workflow.
    pub schedule: Vec<String>,
}

impl Default for Ci {
    fn default() -> Self {
        Self {
            rust_toolchain: "1.100.0".to_owned(),
            rust_components: strings(&["rustfmt", "clippy"]),
            install_harness: String::new(),
            gh_version: "2.105.0".to_owned(),
            setup: Vec::new(),
            schedule: strings(&["17 3 * * *"]),
        }
    }
}

/// `[quality]`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Quality {
    /// The prefix of a quality measure ID.
    pub id_prefix: String,
}

impl Default for Quality {
    fn default() -> Self {
        Self {
            id_prefix: "QM-".to_owned(),
        }
    }
}

/// One per-glob hook rule of a pack: run `program args... <file>` on each edited file that
/// matches `glob`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileRule {
    /// The glob of the edited files, relative to the root.
    pub glob: String,
    /// The bare program name.
    pub program: String,
    /// The arguments; the file path is appended.
    #[serde(default)]
    pub args: Vec<String>,
}

/// `[hooks]`: limits of the agent hooks, and the format and lint rules from the packs.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Hooks {
    /// The lint hook's time limit in seconds.
    pub lint_limit_s: u64,
    /// The most characters the lint hook hands back.
    pub lint_max_chars: usize,
    /// The size cap of the test-runs record.
    pub test_record_max_bytes: u64,
    /// The oldest test report the test-runs hook reads.
    pub test_report_max_age_s: u64,
    /// The format rules, per glob.
    pub format: Vec<FileRule>,
    /// The lint rules, per glob.
    pub lint: Vec<FileRule>,
    /// The command prefixes whose runs the test-runs hook records, such as `cargo test`.
    pub test_commands: Vec<String>,
}

impl Default for Hooks {
    fn default() -> Self {
        Self {
            lint_limit_s: 60,
            lint_max_chars: 4000,
            test_record_max_bytes: 1_048_576,
            test_report_max_age_s: 600,
            format: Vec::new(),
            lint: Vec::new(),
            test_commands: Vec::new(),
        }
    }
}

/// One `[[test_list]]` row: a command that prints one test name per line, run in `path`. The
/// language-neutral `test-lists` check compares its output at the head and the merge base.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestList {
    /// The unit name, shown in findings.
    pub unit: String,
    /// The folder the command runs in, relative to the root.
    #[serde(default = "dot")]
    pub path: String,
    /// The argv; the first word is a bare program name.
    pub argv: Vec<String>,
    /// A regex with the named group `name`; only matching lines count, as that group.
    #[serde(default)]
    pub pattern: Option<String>,
}

fn dot() -> String {
    ".".to_owned()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}
