//! The tables of `harness/project.toml` that `init`, `sync` and `upgrade` read and that the first
//! project's
//! xtask never had: `[owner]`, `[forge]`, `[ci]`, `[quality]`, `[hooks]` and `[[test_list]]`.
//! Their defaults are the template's values, since the first project has no such keys to
//! round-trip.

use serde::{Deserialize, Deserializer};

/// `[owner]`: the person who decides, and the account agents push as.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Owner {
    /// The owner's name, as the docs say it.
    pub name: String,
    /// The forge login; CODEOWNERS names it for each protected path.
    #[serde(deserialize_with = "login")]
    pub login: String,
    /// How to report a vulnerability (SEC-13).
    pub contact: String,
    /// The machine user agents push as; empty means the owner's account (GIT-15).
    #[serde(deserialize_with = "login")]
    pub bot_login: String,
}

impl Owner {
    /// The login of a project file that names no owner yet.
    pub const PLACEHOLDER: &'static str = "owner-login";

    /// The owner's login; `None` while it is empty or [`Self::PLACEHOLDER`].
    #[must_use]
    pub fn login(&self) -> Option<&str> {
        let login = self.login.as_str();
        let unset = login.is_empty() || login.eq_ignore_ascii_case(Self::PLACEHOLDER);
        (!unset).then_some(login)
    }

    /// `login` as the forge spells it: `@me` and `me` both give `me`.
    #[must_use]
    pub fn bare_login(login: &str) -> &str {
        login.trim().trim_start_matches('@')
    }
}

/// Reads a login in either form ([`Owner::bare_login`]).
fn login<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    let text = String::deserialize(from)?;
    Ok(Owner::bare_login(&text).to_owned())
}

impl Default for Owner {
    fn default() -> Self {
        Self {
            name: "the owner".to_owned(),
            login: Self::PLACEHOLDER.to_owned(),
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
    /// The default `runs-on` labels of CI jobs.
    pub ci_runner: Vec<String>,
    /// Optional labels for the job that combines the fast and full results.
    #[serde(deserialize_with = "required_runner")]
    pub required_runner: Option<Vec<String>>,
    /// The one job the branch ruleset requires.
    pub required_job: String,
    /// The rulesets the owner sets in forge settings (T4); documentation only.
    pub rulesets: Vec<String>,
}

/// An omitted list inherits the build pool. Each supplied label must be
/// literal. YAML quotes alone do not turn off GitHub expressions.
fn required_runner<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Vec<String>>, D::Error> {
    let labels = Vec::<String>::deserialize(from)?;
    if labels.is_empty()
        || labels.iter().any(|label| {
            label.is_empty()
                || label.trim() != label
                || label.contains("${{")
                || label.contains(char::is_control)
                || label.contains(['\u{2028}', '\u{2029}', '\u{fffe}', '\u{ffff}'])
        })
    {
        return Err(serde::de::Error::custom(
            "forge.required_runner needs one or more literal, single-line labels without outer spaces",
        ));
    }
    Ok(Some(labels))
}

impl Default for Forge {
    fn default() -> Self {
        Self {
            kind: "github".to_owned(),
            codeowners: strings(&[".github/CODEOWNERS", "CODEOWNERS", "docs/CODEOWNERS"]),
            ci_runner: strings(&["ubuntu-latest"]),
            required_runner: None,
            required_job: "required".to_owned(),
            rulesets: strings(&["linear-history", "signed-commits"]),
        }
    }
}

/// How the generated verification jobs select pinned tools.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolInstall {
    /// Install all regular pins in both jobs.
    #[default]
    Shared,
    /// Use the selected tier and retain pins with no declared consumer.
    Tier,
}

/// `[ci]`: what the generated workflow installs before it calls the runner.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool mirrors one key of the [ci] table of harness/project.toml"
)]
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
    /// Optional digest of the installed runner and its source commit.
    pub runner_fingerprint: String,
    /// Optional gzip source and SHA-256 for the same runner (`file:`, `release:` or `github:`).
    pub runner_archive: String,
    /// Require a verified binary. Refuse a custom install or a source build.
    pub require_runner_binary: bool,
    /// Delay Rust setup until an optional runner restore misses, if the job allows it.
    pub rust_on_runner_miss: bool,
    /// The gh CLI version.
    pub gh_version: String,
    /// Extra setup lines from the packs, such as a Python or Node setup; one `run:` each.
    pub setup: Vec<String>,
    /// Shell commands after shared setup, only in the fast job.
    pub setup_fast: Vec<String>,
    /// Shell commands after shared setup, only in the full job.
    pub setup_full: Vec<String>,
    /// Select tools for each verification tier. Leave off for opaque scripts.
    pub tool_install: ToolInstall,
    /// The cron lines of the scheduled workflow; empty writes no scheduled workflow.
    pub schedule: Vec<String>,
    /// Folders the fast and full jobs restore before setup and save after the job, through
    /// the forge's cache service, each tier under its own key. Empty (the default) writes no
    /// cache step (**Proposed**, R-328).
    pub cache_paths: Vec<String>,
    /// The files whose contents name the cache, such as a lock file and a toolchain file.
    pub cache_key_files: Vec<String>,
    /// Git glob pathspecs, such as `**/*.rs` and `Cargo.lock`. When set, a pull request
    /// restores the build cache only if its merge commit changes a matching path, so a docs
    /// change downloads no build. Empty (the default) always restores (**Proposed**, R-332).
    pub cache_when_changed: Vec<String>,
    /// Read from the trusted copy only: let a branch's `[ci]` setup, tool, schedule, cache
    /// and job keys ([`super::trusted::ONE_PR_KEYS`]) render the workflow in the pull request
    /// that changes them, so one pull request carries both the key and the workflow. The
    /// runner install and pin keys stay held. False (the default) keeps R-80 (**Proposed**,
    /// R-333).
    pub one_pr_changes: bool,
    /// Start a CI run on a submitted or dismissed pull request review, so owner-approval
    /// rows read the new review. False starts none; re-run the jobs by hand after an
    /// approval that a gating row needs (**Proposed**, R-333). Default true.
    pub rerun_on_review: bool,
    /// Full-tier steps that run in their own CI jobs, beside the `full` job, which skips
    /// them. Empty (the default) keeps every full step in the `full` job (**Proposed**, R-331).
    pub jobs: Vec<CiJob>,
}

/// One `[[ci.jobs]]` row: a CI job that runs some full-tier steps in parallel with the
/// `full` job.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CiJob {
    /// The job ID, in kebab case. With `shards` over 1 the jobs are `<id>-1` to `<id>-<n>`.
    pub id: String,
    /// The full-tier step IDs the job runs, with `verify full --ci --step <id>`.
    pub steps: Vec<String>,
    /// How many jobs share the steps, each with `--shard <k>/<n>`; 1 (the default) is one job.
    #[serde(default = "one")]
    pub shards: u32,
}

fn one() -> u32 {
    1
}

/// The job IDs the generated workflow writes itself; a `[[ci.jobs]]` row may not take one.
const FIXED_JOBS: &[&str] = &["fast", "full", "upgrade-check", "scheduled"];

impl Ci {
    /// Checks the `[ci]` values that `sync` writes into the workflow: no line break or control
    /// character in a `setup`, `setup_fast` or `setup_full` line, which `sync` writes as a
    /// quoted scalar, and only plain characters in `gh_version`, `rust_components` and
    /// `schedule`, which it writes as plain text, so no value can add a key, a step or a
    /// trigger (R-333).
    ///
    /// # Errors
    ///
    /// Returns the fault and its fix.
    pub fn check_text(&self) -> Result<(), String> {
        let fault = |key: &str, value: &str, allowed: &str| {
            Err(format!(
                "`[ci] {key}` value {value:?} could change the workflow text\n\
                 help: use only {allowed}"
            ))
        };
        let lines = [
            ("setup", &self.setup),
            ("setup_fast", &self.setup_fast),
            ("setup_full", &self.setup_full),
        ];
        for (key, setup) in lines {
            for line in setup {
                // Control characters and the Unicode line and paragraph separators, which a
                // YAML 1.1 reader takes as line breaks.
                if line
                    .chars()
                    .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
                {
                    return fault(key, line, "one line per command");
                }
            }
        }
        let plain = |value: &str, extra: &str| {
            !value.is_empty()
                && value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
        };
        if !plain(&self.gh_version, ".-+") {
            return fault("gh_version", &self.gh_version, "letters, digits and `.-+`");
        }
        for component in &self.rust_components {
            if !plain(component, "-_") {
                return fault("rust_components", component, "letters, digits and `-_`");
            }
        }
        for cron in &self.schedule {
            if !plain(cron, " */,-?") {
                return fault("schedule", cron, "letters, digits, spaces and `*/,-?`");
            }
        }
        Ok(())
    }

    /// Checks `jobs`: kebab-case IDs that no other job of the workflow has, once each, at
    /// least one kebab-case step, no step in two rows, and 1 to 16 shards.
    ///
    /// # Errors
    ///
    /// Returns the fault and its fix.
    pub fn check_jobs(&self, required_job: &str) -> Result<(), String> {
        let mut ids = Vec::new();
        let mut steps = Vec::new();
        for job in &self.jobs {
            let names: Vec<String> = if job.shards > 1 {
                (1..=job.shards)
                    .map(|k| format!("{}-{k}", job.id))
                    .collect()
            } else {
                vec![job.id.clone()]
            };
            if !crate::config::gates::is_kebab(&job.id)
                || names
                    .iter()
                    .any(|name| FIXED_JOBS.contains(&name.as_str()) || name == required_job)
            {
                return Err(format!(
                    "`[[ci.jobs]]` id `{}` must be kebab case and not a job the workflow \
                     already has ({}, {required_job})",
                    job.id,
                    FIXED_JOBS.join(", ")
                ));
            }
            if !(1..=16).contains(&job.shards) {
                return Err(format!(
                    "`[[ci.jobs]]` `{}`: set `shards` to 1 to 16",
                    job.id
                ));
            }
            if job.steps.is_empty()
                || !job
                    .steps
                    .iter()
                    .all(|id| crate::config::gates::is_kebab(id))
            {
                return Err(format!(
                    "`[[ci.jobs]]` `{}`: name one or more full-tier step IDs in `steps`",
                    job.id
                ));
            }
            for name in names {
                if ids.contains(&name) {
                    return Err(format!("`[[ci.jobs]]`: job `{name}` appears twice"));
                }
                ids.push(name);
            }
            for step in &job.steps {
                if steps.contains(step) {
                    return Err(format!("`[[ci.jobs]]`: step `{step}` is in two jobs"));
                }
                steps.push(step.clone());
            }
        }
        Ok(())
    }
}

impl Default for Ci {
    fn default() -> Self {
        Self {
            rust_toolchain: "1.100.0".to_owned(),
            rust_components: strings(&["rustfmt", "clippy"]),
            install_harness: String::new(),
            runner_fingerprint: String::new(),
            runner_archive: String::new(),
            require_runner_binary: false,
            rust_on_runner_miss: false,
            gh_version: "2.105.0".to_owned(),
            setup: Vec::new(),
            setup_fast: Vec::new(),
            setup_full: Vec::new(),
            tool_install: ToolInstall::Shared,
            schedule: strings(&["17 3 * * *"]),
            cache_paths: Vec::new(),
            cache_key_files: Vec::new(),
            cache_when_changed: Vec::new(),
            one_pr_changes: false,
            rerun_on_review: true,
            jobs: Vec::new(),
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
