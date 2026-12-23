//! The policy parity check (design acceptance test 4, finding S8): the files `harness sync`
//! emits, `.claude/settings.json` and `.codex/rules/project.rules`, are parsed back and each
//! must decide every `match` and `not_match` example of the policy as its rule says.
//!
//! The Claude model splits a line into its simple commands as Claude Code does and takes the
//! strictest decision of the parts ([`claude::decide`]); the Codex model matches each simple
//! command against the parsed `prefix_rule` entries ([`codex::forbids`]).
//!
//! A `match` example gets the rule's decision, and a `not_match` example is not matched by the
//! rule's own patterns. A rule with no `match` example needs a `no_examples` reason. A deny
//! that one agent misses is a gap when the rule's `gap` or `agents` names it and the rule's
//! own patterns have no form for that agent: reported, and the caller compares the list with
//! the gaps it expects.

use super::claude::{self, Permissions};
use super::codex::{self, PrefixRule};
use super::{CommandRule, Decision, Policy, Word, expand};

/// What the check found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Differences no rule explains.
    pub failures: Vec<String>,
    /// Differences a rule's `gap` or `agents` names.
    pub gaps: Vec<String>,
    /// How many examples were checked.
    pub examples: usize,
}

/// The permission and prefix rules as `harness sync` wrote them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Emitted {
    /// `permissions` of `.claude/settings.json`.
    pub claude: Permissions,
    /// The `prefix_rule` entries of `.codex/rules/project.rules`.
    pub codex: Vec<PrefixRule>,
}

/// Parses the permission lists of a `.claude/settings.json` text.
///
/// # Errors
///
/// Returns the reason when the text is not JSON or a list holds a value that is not text.
pub fn parse_settings(text: &str) -> Result<Permissions, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|error| format!("settings: {error}"))?;
    let list = |key: &str| -> Result<Vec<String>, String> {
        let Some(items) = value.pointer(&format!("/permissions/{key}")) else {
            return Ok(Vec::new());
        };
        items
            .as_array()
            .ok_or_else(|| format!("settings: permissions.{key} is not a list"))?
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("settings: permissions.{key} holds {item}"))
            })
            .collect()
    };
    Ok(Permissions {
        allow: list("allow")?,
        ask: list("ask")?,
        deny: list("deny")?,
    })
}

/// Parses the `prefix_rule(pattern = [...], justification = "deny:<id> ...")` entries of a
/// Codex rules text.
///
/// # Errors
///
/// Returns the reason for a `pattern` or `justification` value that does not parse.
pub fn parse_codex_rules(text: &str) -> Result<Vec<PrefixRule>, String> {
    let mut out = Vec::new();
    let mut pattern: Option<Vec<Word>> = None;
    for line in text.lines().map(str::trim) {
        if let Some(value) = line.strip_prefix("pattern = ") {
            let value: serde_json::Value = serde_json::from_str(value.trim_end_matches(','))
                .map_err(|error| format!("rules: pattern {value}: {error}"))?;
            pattern = Some(words_of(&value)?);
        } else if let Some(value) = line.strip_prefix("justification = ") {
            let justification: String = serde_json::from_str(value.trim_end_matches(','))
                .map_err(|error| format!("rules: justification {value}: {error}"))?;
            let id = justification
                .strip_prefix("deny:")
                .and_then(|rest| rest.split_whitespace().next())
                .unwrap_or_default()
                .to_owned();
            let words = pattern
                .take()
                .ok_or_else(|| format!("rules: justification `{justification}` has no pattern"))?;
            out.push(PrefixRule {
                id,
                pattern: words,
                justification,
            });
        }
    }
    Ok(out)
}

/// The words of one parsed `pattern` list: a text is one word, a list is a choice.
fn words_of(value: &serde_json::Value) -> Result<Vec<Word>, String> {
    let items = value
        .as_array()
        .ok_or_else(|| format!("rules: pattern {value} is not a list"))?;
    items
        .iter()
        .map(|item| match item {
            serde_json::Value::String(word) => Ok(Word::Any(vec![word.clone()])),
            serde_json::Value::Array(choices) => choices
                .iter()
                .map(|choice| {
                    choice
                        .as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| format!("rules: choice {choice} is not text"))
                })
                .collect::<Result<Vec<_>, _>>()
                .map(Word::Any),
            other @ (serde_json::Value::Null
            | serde_json::Value::Bool(_)
            | serde_json::Value::Number(_)
            | serde_json::Value::Object(_)) => {
                Err(format!("rules: pattern word {other} is not text"))
            }
        })
        .collect()
}

/// Runs the check on the `emitted` files of a project with `packs`.
#[must_use]
pub fn check(policy: &Policy, packs: &[String], default_branch: &str, emitted: &Emitted) -> Report {
    let mut report = Report::default();
    for rule in policy.rules_for(packs) {
        if rule.matches.is_empty() && rule.no_examples.is_none() {
            report.failures.push(format!(
                "{}: no `match` example and no `no_examples` reason",
                rule.id
            ));
        }
        for example in &rule.matches {
            report.examples += 1;
            let command = expand(example, default_branch);
            let decision = claude::decide(&emitted.claude, &command, policy.defaults.unmatched);
            if rule.decision == Decision::Deny {
                deny_example(rule, &command, default_branch, emitted, &mut report);
            } else if decision != rule.decision {
                report.failures.push(format!(
                    "{}: `{command}`: the rule decides {:?}, the generated rules {decision:?}",
                    rule.id, rule.decision
                ));
            }
        }
        for example in &rule.not_match {
            report.examples += 1;
            let command = expand(example, default_branch);
            for agent in ["claude", "codex"] {
                if expresses(rule, agent, &command, default_branch) {
                    report.failures.push(format!(
                        "{}: `{command}`: a not_match example matches the rule's own {agent} rules",
                        rule.id
                    ));
                }
            }
        }
    }
    report
}

/// Records each agent whose emitted rules miss `command`, a `match` example of a deny rule.
fn deny_example(
    rule: &CommandRule,
    command: &str,
    default_branch: &str,
    emitted: &Emitted,
    report: &mut Report,
) {
    let claude = claude::decide(&emitted.claude, command, Decision::Allow) == Decision::Deny;
    let codex = codex::forbids(&emitted.codex, command);
    for (agent, denies) in [("claude", claude), ("codex", codex)] {
        if denies {
            continue;
        }
        let line = format!(
            "{}: `{command}`: the emitted {agent} rules miss it",
            rule.id
        );
        if is_gap(rule, agent, command, default_branch) {
            report.gaps.push(line);
        } else {
            report.failures.push(line);
        }
    }
}

/// True when the miss of `command` by `agent` is one the rule admits: the rule is not compiled
/// for the agent, or it names a gap and its own patterns have no form for the agent.
fn is_gap(rule: &CommandRule, agent: &str, command: &str, default_branch: &str) -> bool {
    !rule.for_agent(agent)
        || (rule.gap.is_some() && !expresses(rule, agent, command, default_branch))
}

/// True when a pattern of `rule`, in the form `agent` gets, matches a part of `command`.
fn expresses(rule: &CommandRule, agent: &str, command: &str, default_branch: &str) -> bool {
    super::argv::split(command).iter().any(|words| {
        if agent == "claude" {
            let part = words.join(" ");
            claude::rules_of(rule, default_branch)
                .iter()
                .any(|own| claude::rule_matches(own, &part))
        } else {
            codex::rule_prefixes(rule, default_branch)
                .iter()
                .any(|prefix| super::prefix_matches(prefix, words))
        }
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::config::project::Project;
    use crate::fixture::Fixture;
    use crate::sync::Inputs;

    const POLICY: &str = include_str!("../../../template/harness/policy.toml");

    #[test]
    fn new_projects_leave_git_to_the_forge() {
        let policy = Policy::parse(POLICY, Path::new("policy.toml")).unwrap();
        let found = emitted("parity_git_forge", &policy, &["rust"]);
        for command in [
            "git push --force origin feat/change",
            "git push origin +main",
            "git push --force-with-lease origin feat/change",
            "git push --delete origin feat/change",
            "git push origin main",
            "git merge --ff-only origin/main",
            "git branch -u main",
            "git reset --hard HEAD",
            "git clean -fdx",
            "git checkout .",
            "git restore .",
            "git config --global user.name example",
            "git -c core.pager=less log",
            "git config alias.x status",
            "git commit --no-verify",
            "git tag --list",
        ] {
            assert_eq!(
                claude::decide(&found.claude, command, Decision::Ask),
                Decision::Allow,
                "{command}"
            );
            assert!(!codex::forbids(&found.codex, command), "{command}");
        }
        for command in [
            "gh pr review --approve 12",
            "gh pr merge --admin 12",
            "gh release create v1",
            "cargo publish",
        ] {
            assert_eq!(
                claude::decide(&found.claude, command, Decision::Ask),
                Decision::Deny,
                "{command}"
            );
            assert!(codex::forbids(&found.codex, command), "{command}");
        }
    }

    #[test]
    fn new_projects_allow_pr_edits_but_keep_secret_rules() {
        let policy = Policy::parse(POLICY, Path::new("policy.toml")).unwrap();
        let rules = emitted("parity_pr_edits", &policy, &[]).claude.deny;
        for path in [
            "/harness/policy.toml",
            "/.github/workflows/**",
            "/harness/quality.toml",
            "/.github/CODEOWNERS",
        ] {
            assert!(!rules.contains(&format!("Edit({path})")), "{path}");
        }
        for path in ["**/.env", "**/*.pem", "**/*.key"] {
            assert!(rules.contains(&format!("Edit({path})")), "{path}");
        }
    }

    /// `pkill -f cat` also matches `/Applications/...` and stops unrelated programs.
    #[test]
    fn no_agent_stops_programs_by_name() {
        for (name, text) in [("parity_pkill", POLICY), ("parity_pkill_local", LOCAL)] {
            let policy = Policy::parse(text, Path::new("policy.toml")).unwrap();
            let found = emitted(name, &policy, &[]);
            for command in ["pkill -f cat", "git status; pkill -x node", "killall node"] {
                assert_eq!(
                    claude::decide(&found.claude, command, Decision::Allow),
                    Decision::Deny,
                    "{name}: {command}"
                );
            }
            assert!(codex::forbids(&found.codex, "pkill -f cat"), "{name}");
            assert!(codex::forbids(&found.codex, "killall node"), "{name}");
            assert!(!codex::forbids(&found.codex, "pgrep -f cat"), "{name}");
        }
    }

    // A project may keep its own Git rules. Exercise this repo's stricter local policy too.
    const LOCAL: &str = include_str!("../../../harness/policy.toml");

    /// The gaps of the local policy.
    const EXPECTED_GAPS: &[&str] = &[
        "git-force-push-plus: `git push origin +feat/x`: the emitted codex rules miss it",
        "git-force-push-plus: `git push origin +main`: the emitted codex rules miss it",
        "skip-hooks: `git -c core.hooksPath=/dev/null commit`: the emitted codex rules miss it",
        "git-exec-setting: `git -c alias.x='!gh release create v1' x`: the emitted codex rules miss it",
        "git-exec-setting: `git -c core.pager=less log`: the emitted codex rules miss it",
        "git-exec-config: `git config alias.x '!sh'`: the emitted codex rules miss it",
    ];

    /// Finding S8: the check fails each rule whose file should have carried it.
    #[test]
    fn empty_emitted_deny_lists_fail_the_check() {
        let policy = Policy::parse(LOCAL, Path::new("policy.toml")).unwrap();
        let mut found = emitted("parity_empty_denies", &policy, &[]);
        found.claude.deny.clear();
        found.codex.clear();
        let report = check(&policy, &[], "main", &found);
        for id in ["git-tag", "gh-release", "git-force-push"] {
            for agent in ["claude", "codex"] {
                assert!(
                    report
                        .failures
                        .iter()
                        .any(|line| line.starts_with(&format!("{id}: "))
                            && line.contains(&format!("the emitted {agent} rules miss it"))),
                    "{id} {agent}: {:?}",
                    report.failures
                );
            }
        }
    }

    /// The settings and Codex rules `harness sync` renders for a project with `packs`.
    fn emitted(name: &str, policy: &Policy, packs: &[&str]) -> Emitted {
        let fixture = Fixture::new(name);
        let mut project = Project::default();
        project.project.packs = packs.iter().map(|pack| (*pack).to_owned()).collect();
        let raw = toml::Table::new();
        let inputs = Inputs {
            root: fixture.root(),
            project: &project,
            raw: &raw,
            policy,
            git: true,
        };
        let settings = crate::sync::settings::render(&inputs).unwrap();
        let rules = crate::sync::codex::render(&inputs)
            .unwrap()
            .into_iter()
            .find(|output| output.path == crate::sync::codex::RULES)
            .unwrap();
        Emitted {
            claude: parse_settings(&settings.text).unwrap(),
            codex: parse_codex_rules(&rules.text).unwrap(),
        }
    }

    #[test]
    fn local_policy_has_parity_in_the_emitted_files_for_every_pack_set() {
        let policy = Policy::parse(LOCAL, Path::new("policy.toml")).unwrap();
        for packs in [vec![], vec!["rust"]] {
            let found = emitted("parity_local", &policy, &packs);
            assert!(found.claude.deny.contains(&"Bash(git tag)".to_owned()));
            assert!(found.codex.iter().any(|rule| rule.id == "git-tag"));
            let owned: Vec<String> = packs.iter().map(|pack| (*pack).to_owned()).collect();
            let report = check(&policy, &owned, "main", &found);
            assert_eq!(report.failures, Vec::<String>::new(), "packs {packs:?}");
            assert!(report.examples > 70, "{}", report.examples);
            assert_eq!(report.gaps, EXPECTED_GAPS, "packs {packs:?}");
        }
    }

    #[test]
    fn template_policy_has_parity_in_the_emitted_files_for_every_pack_set() {
        let policy = Policy::parse(POLICY, Path::new("policy.toml")).unwrap();
        for packs in [vec![], vec!["rust"]] {
            let found = emitted("parity_template", &policy, &packs);
            assert!(
                !found
                    .claude
                    .deny
                    .iter()
                    .any(|rule| rule.starts_with("Bash(git "))
            );
            assert!(!found.codex.iter().any(|rule| rule.pattern.first().is_some_and(|word| matches!(word, Word::Any(words) if words.iter().any(|token| token == "git")))));
            let owned: Vec<String> = packs.iter().map(|pack| (*pack).to_owned()).collect();
            let report = check(&policy, &owned, "main", &found);
            assert_eq!(report.failures, Vec::<String>::new(), "packs {packs:?}");
            assert!(report.examples > 70, "{}", report.examples);
            assert!(report.gaps.is_empty(), "{:?}", report.gaps);
        }
    }

    /// Ruling R-93: no question before a command no rule names, and the denies still hold.
    #[test]
    fn the_template_never_asks() {
        let policy = Policy::parse(POLICY, Path::new("policy.toml")).unwrap();
        let claude = emitted("parity_never_asks", &policy, &[]).claude;
        assert_eq!(claude.ask, Vec::<String>::new());
        let decide = |command| claude::decide(&claude, command, Decision::Ask);
        for command in ["sed -i s/a/b/ file", "python3 build.py", "make | tee log"] {
            assert_eq!(decide(command), Decision::Allow, "{command}");
        }
        for command in [
            "rm -rf ~",
            "gh pr merge --admin 12",
            "make && gh release create v1",
        ] {
            assert_eq!(decide(command), Decision::Deny, "{command}");
        }
    }

    /// A policy that still asks gets no rule that allows every command.
    #[test]
    fn an_asking_policy_still_asks() {
        let text = POLICY.replace("unmatched = \"allow\"", "unmatched = \"ask\"");
        let policy = Policy::parse(&text, Path::new("policy.toml")).unwrap();
        let claude = emitted("parity_asks", &policy, &[]).claude;
        assert_eq!(
            claude::decide(&claude, "python3 build.py", Decision::Ask),
            Decision::Ask
        );
    }

    #[test]
    fn a_rule_without_examples_fails() {
        let text = POLICY.replace(
            "no_examples = \"a tool rule; tools are not shell commands\"\n",
            "",
        );
        let policy = Policy::parse(&text, Path::new("policy.toml")).unwrap();
        let found = emitted("parity_no_examples", &policy, &[]);
        let report = check(&policy, &[], "main", &found);
        assert!(
            report
                .failures
                .iter()
                .any(|line| line.starts_with("web: no `match` example")),
            "{:?}",
            report.failures
        );
    }

    #[test]
    fn codex_rules_parse_back_to_their_words() {
        let text = "prefix_rule(\n    pattern = [\"git\", \"push\", [\"--delete\", \"-d\"]],\n    \
                    decision = \"forbidden\",\n    justification = \"deny:git-push-delete a \\\"b\\\"\",\n)\n";
        let rules = parse_codex_rules(text).unwrap();
        assert_eq!(rules[0].id, "git-push-delete");
        assert_eq!(rules[0].justification, "deny:git-push-delete a \"b\"");
        assert_eq!(
            rules[0].pattern[2],
            Word::Any(vec!["--delete".to_owned(), "-d".to_owned()])
        );
        parse_codex_rules("pattern = [1],\n").unwrap_err();
    }
}
