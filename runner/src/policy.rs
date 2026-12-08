//! Reads `harness/policy.toml`, the autonomy policy (design D-6), and expands its command
//! patterns. `sync` compiles the result into Claude Code permissions ([`claude`]) and Codex
//! prefix rules ([`codex`]); `hook policy` applies the rules a prefix cannot express
//! ([`hook_rules`]); [`parity`] checks that the agents agree on every example.
//!
//! Pattern grammar: words split on spaces. A word `a|b` is either word. A word that ends in `*`
//! matches any word with that prefix and must be last. `{default_branch}` expands to
//! `[workspace] default_branch`.
//!
//! A rule may also carry `when` entries ([`When`]), which only the policy hook reads (review
//! finding 4): a program and subcommand words matched after the options between them, then
//! flags matched anywhere after them (short flags glued together included) and plain
//! arguments matched by glob. Prefix `patterns` stay for the agents' own matchers.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::exit::HarnessError;

pub mod argv;
pub mod claude;
pub mod codex;
pub mod hook_rules;
pub mod parity;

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
    /// Commands the rule must decide.
    #[serde(default, rename = "match")]
    pub matches: Vec<String>,
    /// Commands the rule must not match.
    #[serde(default)]
    pub not_match: Vec<String>,
    /// The agents the rule is compiled for; empty means every agent.
    #[serde(default)]
    pub agents: Vec<String>,
    /// What an agent cannot express; the parity check reports it instead of failing.
    #[serde(default)]
    pub gap: Option<String>,
    /// `hook:policy` when the policy hook enforces the rule too; `review` when nothing can.
    #[serde(default)]
    pub enforced_by: Option<String>,
    /// The language pack the rule belongs to; compiled only when the project lists it.
    #[serde(default)]
    pub pack: Option<String>,
    /// Why the rule has no `match` example; the parity check fails a rule with neither.
    #[serde(default)]
    pub no_examples: Option<String>,
    /// Argument-aware matches the policy hook applies besides `patterns`; any one denies.
    #[serde(default)]
    pub when: Vec<When>,
}

/// One `when` entry of a command rule: what the policy hook matches anywhere in a command.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct When {
    /// The program and subcommand words in the pattern grammar; options between them are
    /// skipped (`gh -R o/r release create`, `cargo +stable publish`).
    pub head: String,
    /// Flags of which one must appear after the head, anywhere; a short flag also matches inside
    /// a cluster such as `-fd`.
    #[serde(default)]
    pub flags_any: Vec<String>,
    /// Flags of which none may appear.
    #[serde(default)]
    pub flags_none: Vec<String>,
    /// Globs (`*` is any text) of which one must match a plain argument after the head.
    #[serde(default)]
    pub args_any: Vec<String>,
    /// Short options that take a value, so the rest of a cluster or the next word is no flag.
    #[serde(default)]
    pub value_flags: Vec<String>,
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
    /// static permission compilers skip it and the policy hook enforces it.
    #[serde(default)]
    pub layout: Option<String>,
    /// `hook:policy` when the policy hook enforces the rule.
    #[serde(default)]
    pub enforced_by: Option<String>,
}

impl PathRule {
    /// True when the static compilers emit the rule for `agent`: it names the agent (or no
    /// agent), is not layout-scoped and is not left to the hook's edit-tool check
    /// ([`EDIT_TOOLS_HOOK`]).
    #[must_use]
    pub fn compiled_for(&self, agent: &str) -> bool {
        self.layout.is_none()
            && self.enforced_by.as_deref() != Some(EDIT_TOOLS_HOOK)
            && (self.agents.is_empty() || self.agents.iter().any(|name| name == agent))
    }

    /// True when the policy hook enforces the rule on edits, for both agents: a `deny` rule
    /// with `enforced_by = "hook:policy"`. A rule with no `layout` is also compiled into the
    /// static permissions ([`Self::compiled_for`]).
    #[must_use]
    pub fn hooked(&self) -> bool {
        self.decision == Decision::Deny && self.enforced_by.as_deref() == Some("hook:policy")
    }

    /// True when the policy hook denies an edit-tool call the rule matches: a hooked rule
    /// ([`Self::hooked`]) or a `deny` rule with `enforced_by = "hook:edit-tools"`
    /// ([`EDIT_TOOLS_HOOK`]).
    #[must_use]
    pub fn edit_tools_hooked(&self) -> bool {
        self.decision == Decision::Deny && self.enforced_by.as_deref() == Some(EDIT_TOOLS_HOOK)
    }
}

/// The `enforced_by` value of a path rule that only the policy hook enforces, and only on
/// edit-tool calls (`Edit`, `Write`, `MultiEdit`, `NotebookEdit`, Codex `apply_patch`): no
/// static compiler emits it and shell writes pass. Claude Code's sandbox turns an `Edit(<glob>)`
/// deny into a filesystem write deny that sandboxed Bash meets too, so a folder the runner
/// writes as a Bash child (`.harness/`) cannot be a static deny (ruling R-89).
pub const EDIT_TOOLS_HOOK: &str = "hook:edit-tools";

/// The files that judge agents, which the policy hook denies agents to edit in every project
/// and workspace root whatever the policy says (finding S6): the floor of the `harness-judges`
/// path rule. A leading `/` anchors a glob at the root of the project or workspace.
pub const PROTECTED_EDITS: &[&str] = &[
    "/harness/policy.toml",
    "/harness/gates.toml",
    "/harness/quality.toml",
    "/harness/tools.toml",
    "/CODEOWNERS",
    "/.github/CODEOWNERS",
    "/docs/CODEOWNERS",
    "/.github/workflows/**",
    "/.githooks/**",
    "/.claude/settings.json",
    "/.codex/hooks.json",
    "/.codex/config.toml",
    "/.codex/rules/**",
    "/harness/harness.lock",
    "/harness/workspace.toml",
];

/// The layouts a `[[path_rule]] layout` may name.
const LAYOUTS: &[&str] = &["folder", "repo", "monorepo", "multi-repo"];

/// The placeholder of a workspace repo folder in a `[[path_rule]]` glob.
pub const REPO_PLACEHOLDER: &str = "{repo}";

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

/// `[sandbox]`: the Codex sandbox and approval settings.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sandbox {
    /// Sandboxing is on.
    pub default: bool,
    /// The Codex sandbox mode.
    pub mode: String,
    /// The sandbox has the network.
    pub network: bool,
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
    /// `[tiers.*]`.
    pub tiers: toml::Table,
    /// `[defaults]`.
    pub defaults: Defaults,
    /// `[headless]`.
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

impl Word {
    /// True when `word` matches.
    #[must_use]
    pub fn matches(&self, word: &str) -> bool {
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
        for rule in &policy.commands {
            check_when(rule).map_err(|message| HarnessError::Config {
                path: PathBuf::from(path),
                line: None,
                message: format!("command rule `{}`: {message}", rule.id),
            })?;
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

/// The fault of a path rule: an unknown layout, or a `{repo}` glob that is not scoped to the
/// multi-repo layout and enforced by the policy hook (no compiler may emit `{repo}` as is).
fn check_path_rule(rule: &PathRule) -> Result<(), String> {
    if let Some(layout) = &rule.layout
        && !LAYOUTS.contains(&layout.as_str())
    {
        return Err(format!(
            "unknown layout `{layout}`; use one of {}",
            LAYOUTS.join(", ")
        ));
    }
    if rule.enforced_by.as_deref() == Some(EDIT_TOOLS_HOOK) && rule.decision != Decision::Deny {
        return Err(format!(
            "`enforced_by = \"{EDIT_TOOLS_HOOK}\"` needs `decision = \"deny\"`"
        ));
    }
    let placeholder = rule
        .globs
        .iter()
        .any(|glob| glob.contains(REPO_PLACEHOLDER));
    let hooked = rule.enforced_by.as_deref() == Some("hook:policy");
    if placeholder && (rule.layout.as_deref() != Some("multi-repo") || !hooked) {
        return Err(format!(
            "a `{REPO_PLACEHOLDER}` glob needs `layout = \"multi-repo\"` and \
             `enforced_by = \"hook:policy\"`"
        ));
    }
    Ok(())
}

/// The fault of a rule's `when` entries: a head that does not parse, a flag that is no option,
/// or a rule that does not say the hook enforces it and what the agents miss.
fn check_when(rule: &CommandRule) -> Result<(), String> {
    if rule.when.is_empty() {
        return Ok(());
    }
    if rule.enforced_by.as_deref() != Some("hook:policy") || rule.gap.is_none() {
        return Err(
            "a rule with `when` needs `enforced_by = \"hook:policy\"` and a `gap`".to_owned(),
        );
    }
    for entry in &rule.when {
        parse_pattern(&entry.head, "main")?;
        let flags = entry
            .flags_any
            .iter()
            .chain(&entry.flags_none)
            .chain(&entry.value_flags);
        if let Some(flag) = flags
            .into_iter()
            .find(|flag| !flag.starts_with('-') || flag.len() < 2)
        {
            return Err(format!("`when` flag `{flag}` is not an option"));
        }
    }
    Ok(())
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
#[must_use]
pub fn prefix_matches(pattern: &[Word], command: &[String]) -> bool {
    command.len() >= pattern.len()
        && pattern
            .iter()
            .zip(command)
            .all(|(word, given)| word.matches(given))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATE: &str = include_str!("../../template/harness/policy.toml");

    #[test]
    fn template_policy_parses() {
        let policy = Policy::parse(TEMPLATE, Path::new(FILE)).unwrap();
        assert!(policy.commands.iter().any(|rule| rule.id == "gh-api-write"));
        assert_eq!(policy.defaults.unmatched, Decision::Ask);
        let none: Vec<String> = Vec::new();
        assert!(policy.rules_for(&none).all(|rule| rule.pack.is_none()));
        let multi = policy
            .path_rules
            .iter()
            .find(|rule| rule.id == "multi-repo-outside-worktree")
            .unwrap();
        assert_eq!(multi.layout.as_deref(), Some("multi-repo"));
        assert!(!multi.compiled_for("claude") && !multi.compiled_for("codex"));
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
    fn a_repo_placeholder_needs_the_multi_repo_layout_and_the_hook() {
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
        Policy::parse(&rule("layout = \"multi-repo\"\n"), Path::new(FILE)).unwrap_err();
        Policy::parse(
            &rule("layout = \"multi\"\nenforced_by = \"hook:policy\"\n"),
            Path::new(FILE),
        )
        .unwrap_err();
        Policy::parse(
            &rule("layout = \"multi-repo\"\nenforced_by = \"hook:policy\"\n"),
            Path::new(FILE),
        )
        .unwrap();
    }

    /// A rule the hook enforces on edit tools only is a deny that no static compiler emits.
    #[test]
    fn an_edit_tools_rule_is_a_hook_only_deny() {
        let rule = |decision: &str| {
            format!(
                "version = 1\n[tiers]\n[defaults]\nunmatched = \"ask\"\n[headless]\n\
                 [sandbox]\ndefault = true\nmode = \"m\"\nnetwork = false\n\
                 codex_approval_policy = \"p\"\ncodex_approvals_reviewer = \"r\"\n\
                 [[path_rule]]\nid = \"x\"\ntier = \"T1\"\ndecision = \"{decision}\"\n\
                 globs = [\"/.x/**\"]\nreason = \"r\"\nenforced_by = \"hook:edit-tools\"\n"
            )
        };
        let error = Policy::parse(&rule("ask"), Path::new(FILE)).unwrap_err();
        assert!(error.to_string().contains("hook:edit-tools"), "{error}");
        let policy = Policy::parse(&rule("deny"), Path::new(FILE)).unwrap();
        let only = &policy.path_rules[0];
        assert!(only.edit_tools_hooked() && !only.hooked());
        assert!(!only.compiled_for("claude") && !only.compiled_for("codex"));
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
