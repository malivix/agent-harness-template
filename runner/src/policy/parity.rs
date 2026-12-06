//! The policy parity check (design acceptance test 4, finding S8): the files `harness sync`
//! emits, `.claude/settings.json` and `.codex/rules/project.rules`, are parsed back and each,
//! with the policy hook both agents run, must give the same answer to "is this denied?" on
//! every `match` and `not_match` example of the policy and on [`EXTRA`], a set of compound,
//! wrapper and alias commands.
//!
//! The Claude model splits a line into its simple commands as Claude Code does and takes the
//! strictest decision of the parts ([`claude::decide`]); the Codex model matches each simple
//! command, as written, against the parsed `prefix_rule` entries ([`codex::forbids`]).
//!
//! It also checks each rule against its own examples: a `match` example gets the rule's
//! decision (deny through the hook counts), and a `not_match` example is not matched by the
//! rule's own patterns. A rule with no `match` example needs a `no_examples` reason. A
//! difference on a rule whose `gap` or `agents` names it is a gap: reported, and the caller
//! compares the list with the gaps it expects.

use super::claude::{self, Permissions};
use super::codex::{self, PrefixRule};
use super::{Decision, Policy, Word, expand, hook_rules};

/// Commands every agent must deny through its permissions and the hook: compound lines,
/// wrappers, nested shells and git settings that run programs (finding S7).
pub const EXTRA: &[&str] = &[
    "git status && gh release create v1",
    "git status; git push --force",
    "command gh release create v1",
    "/usr/bin/gh release create v1",
    "env -i PATH=/bin gh release create v1",
    "sh -c \"gh release create v1\"",
    "bash -lc 'cd x && git tag v1'",
    "echo v1 | xargs gh release create",
    "timeout 60 git push --force",
    "echo $(gh release create v1)",
    "git -c alias.x='!gh release create v1' x",
    "git config alias.x '!sh'",
    "git --no-pager push --force",
    "git -c user.name=x push --mirror",
    "git config --global core.hooksPath /dev/null",
    "gh pr merge 12 --admin",
    "env -i script -q /dev/null harness trust",
    "python3 -c \"import os; os.system('gh release create v1')\"",
    "$'gh' release create v1",
];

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
    let denied_by = |command: &str| {
        hook_rules::denial(policy, packs, default_branch, command).map(|found| found.id)
    };
    let hook = |command: &str| denied_by(command).is_some();
    let unmatched = policy.defaults.unmatched;
    let judge = |command: &str| {
        let claude_decision = claude::decide(&emitted.claude, command, unmatched);
        let claude_denies = claude_decision == Decision::Deny || hook(command);
        let codex_denies = codex::forbids(&emitted.codex, command) || hook(command);
        (claude_decision, claude_denies, codex_denies)
    };
    let says = |denies| if denies { "denies" } else { "does not deny" };
    let found = Found {
        emitted,
        hook: &denied_by,
        default_branch,
    };
    let mut report = Report::default();
    for rule in policy.rules_for(packs) {
        if rule.matches.is_empty() && rule.no_examples.is_none() {
            report.failures.push(format!(
                "{}: no `match` example and no `no_examples` reason",
                rule.id
            ));
        }
        let excused = rule.gap.is_some() || !rule.agents.is_empty();
        let examples = rule.matches.iter().map(|example| (example, true));
        let examples = examples.chain(rule.not_match.iter().map(|example| (example, false)));
        for (example, is_match) in examples {
            report.examples += 1;
            let command = expand(example, default_branch);
            let (claude_decision, claude_denies, codex_denies) = judge(&command);
            if claude_denies != codex_denies {
                let line = format!(
                    "{}: `{command}`: Claude {}, Codex {}",
                    rule.id,
                    says(claude_denies),
                    says(codex_denies)
                );
                if excused {
                    report.gaps.push(line);
                } else {
                    report.failures.push(line);
                }
            }
            let kind = if is_match {
                Example::Match
            } else {
                Example::NotMatch
            };
            hook_checks(rule, &command, kind, &found, &mut report);
            let own = if is_match {
                let effective = if claude_denies {
                    Decision::Deny
                } else {
                    claude_decision
                };
                own_match_problem(rule.decision, claude_decision, effective)
            } else {
                own_not_match_problem(rule, &command, default_branch)
            };
            if let Some(problem) = own {
                report
                    .failures
                    .push(format!("{}: `{command}`: {problem}", rule.id));
            }
        }
    }
    for command in EXTRA {
        report.examples += 1;
        let (_, claude_denies, codex_denies) = judge(command);
        if !(claude_denies && codex_denies) {
            report.failures.push(format!(
                "extra: `{command}`: Claude {}, Codex {}; both must deny",
                says(claude_denies),
                says(codex_denies)
            ));
        }
    }
    report
}

/// Records where an emitted file alone misses the `match` example `command` of the deny rule
/// `rule`: a gap when the rule names one or is not compiled for that agent, else a failure.
/// The hook must then deny it, which the own-match check holds.
fn static_misses(rule: &super::CommandRule, command: &str, found: &Found<'_>, report: &mut Report) {
    let emitted = found.emitted;
    let claude = claude::decide(&emitted.claude, command, Decision::Allow) == Decision::Deny;
    let codex = codex::forbids(&emitted.codex, command);
    let parts = super::argv::split(command);
    let own_claude = claude::rules_of(rule, found.default_branch);
    let claude_can = parts.iter().any(|words| {
        let part = words.join(" ");
        own_claude
            .iter()
            .any(|item| claude::rule_matches(item, &part))
    });
    let own_codex = codex::rule_prefixes(rule, found.default_branch);
    let codex_can = parts.iter().any(|words| {
        own_codex
            .iter()
            .any(|pattern| super::prefix_matches(pattern, words))
    });
    let agents = [
        ("Claude", "claude", claude, claude_can),
        ("Codex", "codex", codex, codex_can),
    ];
    for (name, agent, denies, expressible) in agents {
        if denies {
            continue;
        }
        let then = if (found.hook)(command).is_some() {
            "the hook denies it"
        } else {
            "the hook misses it too"
        };
        let line = format!(
            "{}: `{command}`: the emitted {name} rules miss it; {then}",
            rule.id
        );
        // A miss the rule's own patterns express is the emitted file's fault, gap or not.
        let own = expressible && rule.for_agent(agent);
        if !own && (rule.gap.is_some() || !rule.for_agent(agent)) {
            report.gaps.push(line);
        } else {
            report.failures.push(line);
        }
    }
}

/// What [`static_misses`] reads besides the rule and the command.
struct Found<'a> {
    emitted: &'a Emitted,
    /// The rule ID the policy hook denies a command by.
    hook: &'a dyn Fn(&str) -> Option<String>,
    default_branch: &'a str,
}

/// Which list of a rule an example comes from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Example {
    Match,
    NotMatch,
}

/// The checks of one example against the policy hook: where the emitted files alone miss a
/// deny rule's `match` example, a `not_match` example the rule itself denies in the hook, and
/// an `allow` rule's `match` example the hook denies at all.
fn hook_checks(
    rule: &super::CommandRule,
    command: &str,
    kind: Example,
    found: &Found<'_>,
    report: &mut Report,
) {
    if kind == Example::Match && rule.decision == Decision::Deny {
        static_misses(rule, command, found, report);
    }
    let Some(id) = (found.hook)(command) else {
        return;
    };
    let problem = match kind {
        Example::NotMatch if id == rule.id => {
            "the policy hook denies a not_match example by this rule".to_owned()
        }
        Example::Match if rule.decision == Decision::Allow => {
            format!("the policy hook denies an allowed example ({id})")
        }
        Example::Match | Example::NotMatch => return,
    };
    report
        .failures
        .push(format!("{}: `{command}`: {problem}", rule.id));
}

/// The fault of a `match` example: the Claude decision (`effective` counts the policy hook)
/// is not the rule's.
fn own_match_problem(want: Decision, got: Decision, effective: Decision) -> Option<String> {
    let ok = match want {
        Decision::Deny => effective == Decision::Deny,
        Decision::Allow | Decision::Ask => got == want,
    };
    (!ok).then(|| format!("the rule decides {want:?}, the generated rules {got:?}"))
}

/// The fault of a `not_match` example: the rule's own Claude rules match a part of it.
fn own_not_match_problem(
    rule: &super::CommandRule,
    command: &str,
    default_branch: &str,
) -> Option<String> {
    let own = claude::rules_of(rule, default_branch);
    let parts: Vec<String> = super::argv::split(command)
        .iter()
        .map(|words| words.join(" "))
        .collect();
    own.iter()
        .find(|item| parts.iter().any(|part| claude::rule_matches(item, part)))
        .map(|item| format!("a not_match example matches the rule's own `{item}`"))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::config::project::Project;
    use crate::fixture::Fixture;
    use crate::sync::Inputs;

    const POLICY: &str = include_str!("../../../template/harness/policy.toml");

    /// The static gaps of the template policy, each closed by the hook.
    const EXPECTED_GAPS: &[&str] = &[
        "git-reset-hard: `git reset HEAD~1 --hard`: the emitted Claude rules miss it; the hook denies it",
        "git-reset-hard: `git reset HEAD~1 --hard`: the emitted Codex rules miss it; the hook denies it",
        "git-clean: `git clean -fd`: the emitted Claude rules miss it; the hook denies it",
        "git-clean: `git clean -fd`: the emitted Codex rules miss it; the hook denies it",
        "git-clean: `git clean -d -f`: the emitted Claude rules miss it; the hook denies it",
        "git-clean: `git clean -d -f`: the emitted Codex rules miss it; the hook denies it",
        "git-discard-tree: `git checkout -- .`: the emitted Claude rules miss it; the hook denies it",
        "git-discard-tree: `git checkout -- .`: the emitted Codex rules miss it; the hook denies it",
        "git-discard-tree: `git checkout HEAD -- .`: the emitted Claude rules miss it; the hook denies it",
        "git-discard-tree: `git checkout HEAD -- .`: the emitted Codex rules miss it; the hook denies it",
        "git-discard-tree: `git restore --staged --worktree .`: the emitted Claude rules miss it; the hook denies it",
        "git-discard-tree: `git restore --staged --worktree .`: the emitted Codex rules miss it; the hook denies it",
        "rm-recursive-home-or-root: `rm -rf ~`: the emitted Claude rules miss it; the hook denies it",
        "rm-recursive-home-or-root: `rm -rf ~`: the emitted Codex rules miss it; the hook denies it",
        "rm-recursive-home-or-root: `rm -rf /`: the emitted Claude rules miss it; the hook denies it",
        "rm-recursive-home-or-root: `rm -rf /`: the emitted Codex rules miss it; the hook denies it",
        "rm-recursive-home-or-root: `rm -fr $HOME`: the emitted Claude rules miss it; the hook denies it",
        "rm-recursive-home-or-root: `rm -fr $HOME`: the emitted Codex rules miss it; the hook denies it",
        "git-force-push: `git push origin feat/x --force`: the emitted Claude rules miss it; the hook denies it",
        "git-force-push: `git push origin feat/x --force`: the emitted Codex rules miss it; the hook denies it",
        "git-force-push: `git push -u origin feat/x -f`: the emitted Claude rules miss it; the hook denies it",
        "git-force-push: `git push -u origin feat/x -f`: the emitted Codex rules miss it; the hook denies it",
        "git-force-push: `git push -uf origin feat/x`: the emitted Claude rules miss it; the hook denies it",
        "git-force-push: `git push -uf origin feat/x`: the emitted Codex rules miss it; the hook denies it",
        "git-force-push-plus: `git push origin +feat/x`: the emitted Codex rules miss it; the hook denies it",
        "git-force-push-plus: `git push origin +main`: the emitted Codex rules miss it; the hook denies it",
        "git-force-push-plus: `git push -u origin +feat/x`: the emitted Claude rules miss it; the hook denies it",
        "git-force-push-plus: `git push -u origin +feat/x`: the emitted Codex rules miss it; the hook denies it",
        "git-push-delete: `git push origin feat/x --delete`: the emitted Claude rules miss it; the hook denies it",
        "git-push-delete: `git push origin feat/x --delete`: the emitted Codex rules miss it; the hook denies it",
        "git-push-delete: `git push origin :feat/x`: the emitted Claude rules miss it; the hook denies it",
        "git-push-delete: `git push origin :feat/x`: the emitted Codex rules miss it; the hook denies it",
        "git-push-default-branch: `git push origin feat/x:main`: the emitted Claude rules miss it; the hook denies it",
        "git-push-default-branch: `git push origin feat/x:main`: the emitted Codex rules miss it; the hook denies it",
        "git-push-default-branch: `git push --set-upstream origin main`: the emitted Claude rules miss it; the hook denies it",
        "git-push-default-branch: `git push --set-upstream origin main`: the emitted Codex rules miss it; the hook denies it",
        "skip-hooks: `git -c core.hooksPath=/dev/null commit`: the emitted Codex rules miss it; the hook denies it",
        "skip-hooks: `git commit -m x --no-verify`: the emitted Claude rules miss it; the hook denies it",
        "skip-hooks: `git commit -m x --no-verify`: the emitted Codex rules miss it; the hook denies it",
        "skip-hooks: `git commit -am x -n`: the emitted Claude rules miss it; the hook denies it",
        "skip-hooks: `git commit -am x -n`: the emitted Codex rules miss it; the hook denies it",
        "skip-hooks: `git push origin feat/x --no-verify`: the emitted Claude rules miss it; the hook denies it",
        "skip-hooks: `git push origin feat/x --no-verify`: the emitted Codex rules miss it; the hook denies it",
        "skip-hooks: `git config --local core.hooksPath /dev/null`: the emitted Claude rules miss it; the hook denies it",
        "skip-hooks: `git config --local core.hooksPath /dev/null`: the emitted Codex rules miss it; the hook denies it",
        "skip-hooks: `git config set core.hooksPath x`: the emitted Claude rules miss it; the hook denies it",
        "skip-hooks: `git config set core.hooksPath x`: the emitted Codex rules miss it; the hook denies it",
        "git-exec-setting: `git -c alias.x='!gh release create v1' x`: the emitted Codex rules miss it; the hook denies it",
        "git-exec-setting: `git -c core.pager=less log`: the emitted Codex rules miss it; the hook denies it",
        "git-exec-config: `git config alias.x '!sh'`: the emitted Codex rules miss it; the hook denies it",
        "git-exec-config: `git config --add core.sshCommand x`: the emitted Claude rules miss it; the hook denies it",
        "git-exec-config: `git config --add core.sshCommand x`: the emitted Codex rules miss it; the hook denies it",
        "gh-pr-approve: `gh pr review 12 --approve`: the emitted Claude rules miss it; the hook denies it",
        "gh-pr-approve: `gh pr review 12 --approve`: the emitted Codex rules miss it; the hook denies it",
        "gh-owner-approval: `gh pr edit 12 --add-label owner-approved`: the emitted Claude rules miss it; the hook denies it",
        "gh-owner-approval: `gh pr edit 12 --add-label owner-approved`: the emitted Codex rules miss it; the hook denies it",
        "gh-owner-approval: `gh issue edit 12 --add-label bug,owner-approved`: the emitted Claude rules miss it; the hook denies it",
        "gh-owner-approval: `gh issue edit 12 --add-label bug,owner-approved`: the emitted Codex rules miss it; the hook denies it",
        "gh-owner-approval: `gh label create owner-approved`: the emitted Claude rules miss it; the hook denies it",
        "gh-owner-approval: `gh label create owner-approved`: the emitted Codex rules miss it; the hook denies it",
        "gh-owner-approval: `gh pr comment 12 --body /approve`: the emitted Claude rules miss it; the hook denies it",
        "gh-owner-approval: `gh pr comment 12 --body /approve`: the emitted Codex rules miss it; the hook denies it",
        "gh-owner-approval: `gh pr comment 12 -b '/approve 4975e80'`: the emitted Claude rules miss it; the hook denies it",
        "gh-owner-approval: `gh pr comment 12 -b '/approve 4975e80'`: the emitted Codex rules miss it; the hook denies it",
        "gh-owner-approval: `gh issue comment 12 --body '/approve'`: the emitted Claude rules miss it; the hook denies it",
        "gh-owner-approval: `gh issue comment 12 --body '/approve'`: the emitted Codex rules miss it; the hook denies it",
        "gh-pr-merge-admin: `gh pr merge 12 --admin`: the emitted Claude rules miss it; the hook denies it",
        "gh-pr-merge-admin: `gh pr merge 12 --admin`: the emitted Codex rules miss it; the hook denies it",
        "gh-pr-merge-admin: `gh pr merge -R o/r 12 --squash --admin`: the emitted Claude rules miss it; the hook denies it",
        "gh-pr-merge-admin: `gh pr merge -R o/r 12 --squash --admin`: the emitted Codex rules miss it; the hook denies it",
        "git-tag: `git push origin --follow-tags`: the emitted Claude rules miss it; the hook denies it",
        "git-tag: `git push origin --follow-tags`: the emitted Codex rules miss it; the hook denies it",
        "git-tag: `git push origin refs/tags/v1`: the emitted Claude rules miss it; the hook denies it",
        "git-tag: `git push origin refs/tags/v1`: the emitted Codex rules miss it; the hook denies it",
        "git-tag: `git push origin HEAD:refs/tags/v1`: the emitted Claude rules miss it; the hook denies it",
        "git-tag: `git push origin HEAD:refs/tags/v1`: the emitted Codex rules miss it; the hook denies it",
        "git-tag: `git update-ref refs/tags/v1 HEAD`: the emitted Claude rules miss it; the hook denies it",
        "git-tag: `git update-ref refs/tags/v1 HEAD`: the emitted Codex rules miss it; the hook denies it",
        "gh-release: `gh release -R o/r create v1`: the emitted Claude rules miss it; the hook denies it",
        "gh-release: `gh release -R o/r create v1`: the emitted Codex rules miss it; the hook denies it",
        "gh-release: `gh -R o/r release create v1`: the emitted Claude rules miss it; the hook denies it",
        "gh-release: `gh -R o/r release create v1`: the emitted Codex rules miss it; the hook denies it",
        "forge-settings: `gh -R o/r secret set TOKEN`: the emitted Claude rules miss it; the hook denies it",
        "forge-settings: `gh -R o/r secret set TOKEN`: the emitted Codex rules miss it; the hook denies it",
    ];

    /// The static gaps the rust pack adds.
    const RUST_GAPS: &[&str] = &[
        "publish: `cargo +stable publish`: the emitted Claude rules miss it; the hook denies it",
        "publish: `cargo +stable publish`: the emitted Codex rules miss it; the hook denies it",
        "publish: `cargo -q publish`: the emitted Claude rules miss it; the hook denies it",
        "publish: `cargo -q publish`: the emitted Codex rules miss it; the hook denies it",
    ];

    /// Finding S8: with the emitted deny lists empty, the hook still denies every example,
    /// but the check fails each rule whose file should have carried it.
    #[test]
    fn empty_emitted_deny_lists_fail_the_check() {
        let policy = Policy::parse(POLICY, Path::new("policy.toml")).unwrap();
        let mut found = emitted("parity_empty_denies", &policy, &[]);
        found.claude.deny.clear();
        found.codex.clear();
        let report = check(&policy, &[], "main", &found);
        for id in ["git-tag", "gh-release", "git-force-push"] {
            assert!(
                report
                    .failures
                    .iter()
                    .any(|line| line.starts_with(&format!("{id}: "))
                        && line.contains("the emitted Claude rules miss it")),
                "{id}: {:?}",
                report.failures
            );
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
    fn template_policy_has_parity_in_the_emitted_files_for_every_pack_set() {
        let policy = Policy::parse(POLICY, Path::new("policy.toml")).unwrap();
        for packs in [vec![], vec!["rust"]] {
            let found = emitted("parity_template", &policy, &packs);
            assert!(found.claude.deny.contains(&"Bash(git tag)".to_owned()));
            assert!(found.codex.iter().any(|rule| rule.id == "git-tag"));
            let owned: Vec<String> = packs.iter().map(|pack| (*pack).to_owned()).collect();
            let report = check(&policy, &owned, "main", &found);
            assert_eq!(report.failures, Vec::<String>::new(), "packs {packs:?}");
            assert!(report.examples > 70, "{}", report.examples);
            // Where an emitted file alone misses a deny rule's example; each rule names the
            // gap, and the hook denies every one.
            let mut expected: Vec<&str> = EXPECTED_GAPS.to_vec();
            if !packs.is_empty() {
                expected.extend(RUST_GAPS);
            }
            assert_eq!(report.gaps, expected, "packs {packs:?}");
        }
    }

    /// The check fails a rule with no example and no reason, and an extra command that an
    /// emitted file and the hook let through.
    #[test]
    fn a_rule_without_examples_and_a_missed_extra_fail() {
        let text = POLICY.replace(
            "no_examples = \"a tool rule; tools are not shell commands\"\n",
            "",
        );
        let policy = Policy::parse(&text, Path::new("policy.toml")).unwrap();
        let report = check(
            &policy,
            &[],
            "main",
            &emitted("parity_no_examples", &policy, &[]),
        );
        assert!(
            report
                .failures
                .iter()
                .any(|line| line.starts_with("web: no `match` example")),
            "{:?}",
            report.failures
        );
        let loose = POLICY.replace(
            "id = \"gh-release\"\ntier = \"T4\"\ndecision = \"deny\"",
            "id = \"gh-release\"\ntier = \"T4\"\ndecision = \"allow\"",
        );
        let loose = Policy::parse(&loose, Path::new("policy.toml")).unwrap();
        let missed = check(&loose, &[], "main", &emitted("parity_loose", &loose, &[]));
        assert!(
            missed
                .failures
                .iter()
                .any(|line| line.starts_with("extra: `command gh release create v1`")),
            "{:?}",
            missed.failures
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
