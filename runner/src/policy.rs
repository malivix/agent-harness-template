//! Reads `harness/policy.toml`, the autonomy policy (design D-6), and expands its command
//! patterns. `sync` compiles the result into Claude Code permissions ([`claude`]) and Codex
//! prefix rules ([`codex`]).
//!
//! Pattern grammar: words split on spaces. A word `a|b` is either word. A word that ends in `*`
//! matches any word with that prefix and must be last. `{default_branch}` expands to
//! `[workspace] default_branch`.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::exit::HarnessError;

#[cfg(test)]
mod argv;
pub mod claude;
pub mod codex;

/// The path of the file under the root.
pub const FILE: &str = "harness/policy.toml";

/// What a rule decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    /// Runs with no question.
    Allow,
    /// Asks; with no one to ask, denies.
    Ask,
    /// Never runs.
    Deny,
}

/// One `[[command]]` rule.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandRule {
    /// The rule ID.
    pub id: String,
    /// The autonomy tier.
    pub tier: String,
    /// What the rule decides.
    pub decision: Decision,
    /// Command prefixes in the pattern grammar.
    #[serde(default)]
    pub patterns: Vec<String>,
    /// Agent tool names the rule covers whole, such as `Edit`.
    #[serde(default)]
    pub tools: Vec<String>,
    /// Why.
    pub reason: String,
    /// An example of the deleted parity check (ruling R-394); kept so an older policy file loads.
    #[serde(default, rename = "match")]
    pub matches: crate::config::Retired,
    /// As `match`.
    #[serde(default)]
    pub not_match: crate::config::Retired,
    /// The agents the rule is compiled for; empty means every agent.
    #[serde(default)]
    pub agents: Vec<String>,
    /// What an agent cannot express.
    #[serde(default)]
    pub gap: Option<String>,
    /// What enforces the rule besides its patterns, such as `review`. `hook:policy` names the
    /// policy hook that ruling R-93 deleted.
    #[serde(default)]
    pub enforced_by: Option<String>,
    /// The language pack the rule belongs to; compiled only when the project lists it.
    #[serde(default)]
    pub pack: Option<String>,
    /// As `match`.
    #[serde(default)]
    pub no_examples: crate::config::Retired,
    /// Read by the deleted policy hook (ruling R-93); kept so an older policy file loads.
    #[serde(default)]
    pub when: crate::config::Retired,
}

/// One `[[path_rule]]`: edit-tool path globs.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathRule {
    /// The rule ID.
    pub id: String,
    /// The autonomy tier.
    pub tier: String,
    /// What the rule decides.
    pub decision: Decision,
    /// The path globs, in Claude Code's `Edit(...)` form.
    pub globs: Vec<String>,
    /// Why.
    pub reason: String,
    /// The agents the rule is compiled for.
    #[serde(default)]
    pub agents: Vec<String>,
    /// What an agent cannot express.
    #[serde(default)]
    pub gap: Option<String>,
    /// The `[workspace] layout` the rule applies to; `None` means every layout. A
    /// layout-scoped rule depends on the checkout (a repo's git state, its worktrees), so the
    /// static permission compilers skip it.
    #[serde(default)]
    pub layout: Option<String>,
    /// `hook:edit-tools` ([`EDIT_TOOLS_HOOK`]) when no static permission may carry the rule.
    #[serde(default)]
    pub enforced_by: Option<String>,
}

impl PathRule {
    /// True when the static compilers emit the rule for `agent`: it names the agent (or no
    /// agent), is not layout-scoped and is not marked [`EDIT_TOOLS_HOOK`].
    #[must_use]
    pub fn compiled_for(&self, agent: &str) -> bool {
        self.layout.is_none()
            && self.enforced_by.as_deref() != Some(EDIT_TOOLS_HOOK)
            && (self.agents.is_empty() || self.agents.iter().any(|name| name == agent))
    }
}

/// The `enforced_by` value of a path rule that no static compiler emits: the policy hook that
/// ruling R-93 deleted enforced it. Claude Code's sandbox turns an `Edit(<glob>)` deny into a
/// write deny that sandboxed Bash meets too, so a folder the runner writes (`.harness/`) cannot
/// be a static deny (ruling R-89). An older policy file may still hold such a rule.
pub const EDIT_TOOLS_HOOK: &str = "hook:edit-tools";

/// The layouts a `[[path_rule]] layout` may name.
const LAYOUTS: &[&str] = &["folder", "repo", "monorepo", "multi-repo"];

/// One `[[protected]]` group.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Protected {
    /// The group ID.
    pub id: String,
    /// The autonomy tier.
    pub tier: String,
    /// `owner` or `review`.
    pub approval: String,
    /// The path globs.
    pub paths: Vec<String>,
    /// Why.
    pub reason: String,
    /// The pack the group belongs to.
    #[serde(default)]
    pub pack: Option<String>,
}

/// `[sandbox]`: the Codex sandbox and approval settings, and the switch of Claude Code's.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sandbox {
    /// Sandboxing is on.
    pub default: bool,
    /// The Codex sandbox mode.
    pub mode: String,
    /// The sandbox has the network.
    pub network: bool,
    /// Claude Code runs shell commands in its sandbox (ruling R-384). An older policy has no
    /// such key, and changes nothing.
    pub claude: Option<bool>,
    /// The Codex approval policy.
    pub codex_approval_policy: String,
    /// Who answers Codex's approval requests.
    pub codex_approvals_reviewer: String,
}

/// `[defaults]`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    /// The decision of a command no rule matches.
    pub unmatched: Decision,
}

/// The parsed policy file. Tables the compilers do not read are kept as raw TOML.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    /// The file version, 1.
    pub version: u32,
    /// `[tiers.*]`: what an older policy file says of each tier; nothing reads it.
    #[serde(default)]
    pub tiers: toml::Table,
    /// `[defaults]`.
    pub defaults: Defaults,
    /// `[headless]`, from an older policy file; nothing reads it.
    #[serde(default)]
    pub headless: toml::Table,
    /// `[sandbox]`.
    pub sandbox: Sandbox,
    /// `[[command]]`.
    #[serde(default, rename = "command")]
    pub commands: Vec<CommandRule>,
    /// `[[path_rule]]`.
    #[serde(default, rename = "path_rule")]
    pub path_rules: Vec<PathRule>,
    /// `[[protected]]`.
    #[serde(default)]
    pub protected: Vec<Protected>,
    /// `[[deny_content]]`.
    #[serde(default)]
    pub deny_content: Vec<toml::Table>,
    /// `[critical]`.
    #[serde(default)]
    pub critical: Option<toml::Table>,
    /// `[core]`, read by `protected-diff`.
    #[serde(default)]
    pub core: Option<toml::Table>,
}

/// One word of an expanded pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Word {
    /// Any of these literal words.
    Any(Vec<String>),
    /// Any word that starts with this text.
    Prefix(String),
}

#[cfg(test)]
impl Word {
    /// True when `word` matches.
    fn matches(&self, word: &str) -> bool {
        match self {
            Self::Any(choices) => choices.iter().any(|choice| choice == word),
            Self::Prefix(prefix) => word.starts_with(prefix.as_str()),
        }
    }
}

impl Policy {
    /// Reads the policy file under `root`.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] when the file is missing or invalid.
    pub fn load(root: &Path) -> Result<Self, HarnessError> {
        let path = root.join(FILE);
        Self::parse(&crate::config::read(&path)?, &path)
    }

    /// Parses the text of a policy file.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] for a TOML fault, an unknown key or a bad pattern.
    pub fn parse(text: &str, path: &Path) -> Result<Self, HarnessError> {
        let policy: Self = crate::config::parse_toml(text, path)?;
        for rule in &policy.commands {
            for pattern in &rule.patterns {
                parse_pattern(pattern, "main").map_err(|message| HarnessError::Config {
                    path: PathBuf::from(path),
                    line: None,
                    message: format!("command rule `{}`: {message}", rule.id),
                })?;
            }
        }
        for rule in &policy.path_rules {
            check_path_rule(rule).map_err(|message| HarnessError::Config {
                path: PathBuf::from(path),
                line: None,
                message: format!("path rule `{}`: {message}", rule.id),
            })?;
        }
        Ok(policy)
    }

    /// The command rules that apply to a project with `packs`.
    pub fn rules_for<'a>(&'a self, packs: &'a [String]) -> impl Iterator<Item = &'a CommandRule> {
        self.commands.iter().filter(move |rule| {
            rule.pack
                .as_ref()
                .is_none_or(|pack| packs.iter().any(|have| have == pack))
        })
    }
}

impl CommandRule {
    /// True when the rule is compiled for `agent`.
    #[must_use]
    pub fn for_agent(&self, agent: &str) -> bool {
        self.agents.is_empty() || self.agents.iter().any(|name| name == agent)
    }
}

/// The fault of a path rule: an unknown layout, or a `{repo}` glob with no layout, which a
/// compiler would emit as it stands.
fn check_path_rule(rule: &PathRule) -> Result<(), String> {
    let Some(layout) = &rule.layout else {
        return match rule.globs.iter().find(|glob| glob.contains("{repo}")) {
            Some(glob) => Err(format!("the glob `{glob}` needs `layout = \"multi-repo\"`")),
            None => Ok(()),
        };
    };
    if LAYOUTS.contains(&layout.as_str()) {
        return Ok(());
    }
    Err(format!(
        "unknown layout `{layout}`; use one of {}",
        LAYOUTS.join(", ")
    ))
}

/// `text` with `{default_branch}` expanded.
#[must_use]
pub fn expand(text: &str, default_branch: &str) -> String {
    text.replace("{default_branch}", default_branch)
}

/// Parses one pattern into its words.
///
/// # Errors
///
/// Returns the fault: an empty pattern or word, or a `*` word that is not last.
pub fn parse_pattern(pattern: &str, default_branch: &str) -> Result<Vec<Word>, String> {
    let expanded = expand(pattern, default_branch);
    let parts: Vec<&str> = expanded.split_whitespace().collect();
    if parts.is_empty() {
        return Err(format!("pattern `{pattern}` is empty"));
    }
    let mut words = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        if let Some(prefix) = part.strip_suffix('*') {
            if index + 1 != parts.len() || prefix.contains('|') {
                return Err(format!(
                    "pattern `{pattern}`: a `*` word must be last and have no `|`"
                ));
            }
            words.push(Word::Prefix(prefix.to_owned()));
            continue;
        }
        let choices: Vec<String> = part.split('|').map(str::to_owned).collect();
        if choices.iter().any(String::is_empty) {
            return Err(format!("pattern `{pattern}`: empty choice in `{part}`"));
        }
        words.push(Word::Any(choices));
    }
    Ok(words)
}

/// True when the words of `command` start with `pattern`.
#[cfg(test)]
fn prefix_matches(pattern: &[Word], command: &[String]) -> bool {
    command.len() >= pattern.len()
        && pattern
            .iter()
            .zip(command)
            .all(|(word, given)| word.matches(given))
}

#[cfg(test)]
mod agent_rules;

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATE: &str = include_str!("../../template/harness/policy.toml");

    #[test]
    fn template_policy_parses() {
        let policy = Policy::parse(TEMPLATE, Path::new(FILE)).unwrap();
        assert!(policy.commands.iter().any(|rule| rule.id == "gh-api-write"));
        assert_eq!(policy.defaults.unmatched, Decision::Allow);
        let none: Vec<String> = Vec::new();
        assert!(policy.rules_for(&none).all(|rule| rule.pack.is_none()));
    }

    /// The template's `adr-accept` rule reaches an ADR in a subfolder of `docs/decisions`, as
    /// the compiled-in floor does.
    #[test]
    fn the_template_adr_rule_reaches_subfolders() {
        let policy = Policy::parse(TEMPLATE, Path::new(FILE)).unwrap();
        let rule = policy
            .deny_content
            .iter()
            .find(|rule| rule.get("id").and_then(toml::Value::as_str) == Some("adr-accept"))
            .unwrap();
        let globs: Vec<&str> = rule["paths"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(toml::Value::as_str)
            .collect();
        for path in ["docs/decisions/0001-a.md", "docs/decisions/old/0002-b.md"] {
            assert!(
                globs
                    .iter()
                    .any(|glob| crate::walk::glob_matches(glob, path)),
                "{path}: {globs:?}"
            );
        }
    }

    #[test]
    fn a_repo_placeholder_needs_the_multi_repo_layout() {
        let rule = |extra: &str| {
            format!(
                "version = 1\n[tiers]\n[defaults]\nunmatched = \"ask\"\n[headless]\n\
                 [sandbox]\ndefault = true\nmode = \"m\"\nnetwork = false\n\
                 codex_approval_policy = \"p\"\ncodex_approvals_reviewer = \"r\"\n\
                 [[path_rule]]\nid = \"x\"\ntier = \"T1\"\ndecision = \"deny\"\n\
                 globs = [\"{{repo}}/**\"]\nreason = \"r\"\n{extra}"
            )
        };
        let error = Policy::parse(&rule(""), Path::new(FILE)).unwrap_err();
        assert!(error.to_string().contains("{repo}"), "{error}");
        Policy::parse(&rule("layout = \"multi\"\n"), Path::new(FILE)).unwrap_err();
        Policy::parse(&rule("layout = \"multi-repo\"\n"), Path::new(FILE)).unwrap();
    }

    /// A project keeps its own policy file, so one written for the deleted hook still loads,
    /// and its hook-only path rules still reach no static permission.
    #[test]
    fn a_policy_written_for_the_hook_still_loads() {
        let text = "version = 1\n[tiers]\n[defaults]\nunmatched = \"ask\"\n[headless]\n\
                    [sandbox]\ndefault = true\nmode = \"m\"\nnetwork = false\n\
                    codex_approval_policy = \"p\"\ncodex_approvals_reviewer = \"r\"\n\
                    [[command]]\nid = \"c\"\ntier = \"T1\"\ndecision = \"deny\"\n\
                    patterns = [\"git clean -f\"]\nreason = \"r\"\n\
                    when = [{ head = \"git clean\", flags_any = [\"-f\"] }]\n\
                    enforced_by = \"hook:policy\"\ngap = \"g\"\n\
                    [[path_rule]]\nid = \"x\"\ntier = \"T1\"\ndecision = \"deny\"\n\
                    globs = [\"/.x/**\"]\nreason = \"r\"\nenforced_by = \"hook:edit-tools\"\n\
                    [[path_rule]]\nid = \"y\"\ntier = \"T1\"\ndecision = \"deny\"\n\
                    globs = [\"{repo}/**\"]\nreason = \"r\"\nlayout = \"multi-repo\"\n\
                    enforced_by = \"hook:policy\"\n";
        let policy = Policy::parse(text, Path::new(FILE)).unwrap();
        assert_eq!(policy.path_rules.len(), 2);
        for rule in &policy.path_rules {
            assert!(!rule.compiled_for("claude") && !rule.compiled_for("codex"));
        }
    }

    /// The examples of the deleted parity check and its reason for having none (R-394).
    #[test]
    fn a_policy_with_examples_still_loads_and_ignores_them() {
        let examples = "pack = \"rust\"\nmatch = [\"cargo publish -p core\"]\n\
                        not_match = [\"cargo package --list\"]\nno_examples = \"r\"\n";
        let older = TEMPLATE.replacen("pack = \"rust\"\n", examples, 1);
        assert_ne!(older, TEMPLATE);
        assert_eq!(
            Policy::parse(&older, Path::new(FILE)).unwrap(),
            Policy::parse(TEMPLATE, Path::new(FILE)).unwrap()
        );
    }

    #[test]
    fn pattern_words_take_choices_and_a_last_prefix() {
        let words = parse_pattern("git push origin +*", "main").unwrap();
        assert_eq!(words[3], Word::Prefix("+".to_owned()));
        let branch =
            parse_pattern("git push {default_branch}|HEAD:{default_branch}", "trunk").unwrap();
        assert_eq!(
            branch[2],
            Word::Any(vec!["trunk".to_owned(), "HEAD:trunk".to_owned()])
        );
        parse_pattern("a* b", "main").unwrap_err();
        parse_pattern("  ", "main").unwrap_err();
    }
}
