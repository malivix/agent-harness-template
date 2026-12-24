//! Compiles the policy into Claude Code permission rules. The tests decide a command the way those
//! rules do.
//!
//! A pattern becomes one rule per choice of its `a|b` words. A pattern with a last `*` word
//! becomes `Bash(<words>*)`, a prefix match. Any other pattern becomes two rules,
//! `Bash(<words>)` for the bare command and `Bash(<words> *)` for the command with arguments,
//! since a ` *` rule does not match the bare command in every Claude Code version (the
//! source harness's deny list missed the bare forms).

use super::{CommandRule, Decision, Policy, Word, parse_pattern};

/// The permission lists of `.claude/settings.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Permissions {
    /// `permissions.allow`.
    pub allow: Vec<String>,
    /// `permissions.ask`.
    pub ask: Vec<String>,
    /// `permissions.deny`.
    pub deny: Vec<String>,
}

impl Permissions {
    fn list(&mut self, decision: Decision) -> &mut Vec<String> {
        match decision {
            Decision::Allow => &mut self.allow,
            Decision::Ask => &mut self.ask,
            Decision::Deny => &mut self.deny,
        }
    }
}

/// The Claude rules of `rule`, in order, with no duplicates.
#[must_use]
pub fn rules_of(rule: &CommandRule, default_branch: &str) -> Vec<String> {
    let mut out: Vec<String> = rule.tools.clone();
    for pattern in &rule.patterns {
        let Ok(words) = parse_pattern(pattern, default_branch) else {
            continue;
        };
        for choice in choices(&words) {
            if choice.last().is_some_and(|word| word.ends_with('*')) {
                out.push(format!("Bash({})", choice.join(" ")));
            } else {
                let text = choice.join(" ");
                out.push(format!("Bash({text})"));
                out.push(format!("Bash({text} *)"));
            }
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    out.retain(|item| seen.insert(item.clone()));
    out
}

/// Every word list a pattern stands for; a prefix word keeps its `*`.
fn choices(words: &[Word]) -> Vec<Vec<String>> {
    let mut all: Vec<Vec<String>> = vec![Vec::new()];
    for word in words {
        let options: Vec<String> = match word {
            Word::Any(choices) => choices.clone(),
            Word::Prefix(prefix) => vec![format!("{prefix}*")],
        };
        all = all
            .into_iter()
            .flat_map(|head| {
                options.iter().map(move |option| {
                    let mut next = head.clone();
                    next.push(option.clone());
                    next
                })
            })
            .collect();
    }
    all
}

/// The rule that allows every shell command. Deny and ask rules still come first.
const ANY_COMMAND: &str = "Bash";

/// The permissions of `policy` for a project with `packs`.
#[must_use]
pub fn permissions(policy: &Policy, packs: &[String], default_branch: &str) -> Permissions {
    let mut out = Permissions::default();
    for rule in policy
        .rules_for(packs)
        .filter(|rule| rule.for_agent("claude"))
    {
        let rules = rules_of(rule, default_branch);
        out.list(rule.decision).extend(rules);
    }
    for rule in &policy.path_rules {
        if rule.compiled_for("claude") {
            let rules = rule.globs.iter().map(|glob| format!("Edit({glob})"));
            out.list(rule.decision).extend(rules);
        }
    }
    if policy.defaults.unmatched == Decision::Allow {
        out.allow.push(ANY_COMMAND.to_owned());
    }
    for list in [&mut out.allow, &mut out.ask, &mut out.deny] {
        let mut seen = std::collections::BTreeSet::new();
        list.retain(|item| seen.insert(item.clone()));
    }
    out
}

/// True when the Claude rule `rule` matches the shell command `command`.
#[must_use]
pub fn rule_matches(rule: &str, command: &str) -> bool {
    if rule == ANY_COMMAND {
        return true;
    }
    let Some(inner) = rule
        .strip_prefix("Bash(")
        .and_then(|rest| rest.strip_suffix(')'))
    else {
        return false;
    };
    let command = command.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(prefix) = inner.strip_suffix(" *") {
        return command == prefix || command.starts_with(&format!("{prefix} "));
    }
    if let Some(prefix) = inner.strip_suffix('*') {
        return command.starts_with(prefix);
    }
    command == inner
}

/// The decision Claude Code gives `command` under `permissions`. Claude Code splits a compound
/// line into its simple commands ([`super::argv::split`]) and each part gets deny, then ask,
/// then allow, else `unmatched`; the line gets the strictest decision of its parts.
#[cfg(test)]
pub(super) fn decide(permissions: &Permissions, command: &str, unmatched: Decision) -> Decision {
    super::argv::split(command)
        .iter()
        .map(|words| decide_part(permissions, &words.join(" "), unmatched))
        .max()
        .unwrap_or(unmatched)
}

/// The decision of one simple command.
#[cfg(test)]
fn decide_part(permissions: &Permissions, command: &str, unmatched: Decision) -> Decision {
    let hit = |list: &[String]| list.iter().any(|rule| rule_matches(rule, command));
    if hit(&permissions.deny) {
        Decision::Deny
    } else if hit(&permissions.ask) {
        Decision::Ask
    } else if hit(&permissions.allow) {
        Decision::Allow
    } else {
        unmatched
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_gives_the_bare_and_the_argument_forms() {
        let rule = CommandRule {
            id: "x".to_owned(),
            tier: "T1".to_owned(),
            decision: Decision::Deny,
            patterns: vec![
                "git push -f|--force".to_owned(),
                "git push origin +*".to_owned(),
            ],
            tools: Vec::new(),
            reason: String::new(),
            matches: crate::config::Retired,
            not_match: crate::config::Retired,
            agents: Vec::new(),
            gap: None,
            enforced_by: None,
            pack: None,
            no_examples: crate::config::Retired,
            when: crate::config::Retired,
        };
        assert_eq!(
            rules_of(&rule, "main"),
            [
                "Bash(git push -f)",
                "Bash(git push -f *)",
                "Bash(git push --force)",
                "Bash(git push --force *)",
                "Bash(git push origin +*)",
            ]
        );
    }

    #[test]
    fn rules_match_as_claude_code_reads_them() {
        assert!(rule_matches("Bash(git push -f *)", "git push -f origin x"));
        assert!(rule_matches("Bash(git push -f)", "git  push -f"));
        assert!(!rule_matches(
            "Bash(git push --force *)",
            "git push --force-with-lease o x"
        ));
        assert!(rule_matches(
            "Bash(git push origin +*)",
            "git push origin +main"
        ));
        assert!(!rule_matches("Edit(**/.env)", "git status"));
    }

    #[test]
    fn no_static_rule_holds_a_placeholder() {
        let text = include_str!("../../../template/harness/policy.toml");
        let policy = Policy::parse(text, std::path::Path::new(crate::policy::FILE)).unwrap();
        let out = permissions(&policy, &[], "main");
        let all: Vec<&String> = out.allow.iter().chain(&out.ask).chain(&out.deny).collect();
        assert!(all.iter().any(|rule| rule.starts_with("Edit(")));
        assert!(
            all.iter().all(|rule| !rule.contains("{repo}")),
            "a literal {{repo}} rule: {all:?}"
        );
    }

    /// Claude Code's sandbox turns an `Edit(<glob>)` deny into a filesystem write deny that
    /// sandboxed Bash, and so the runner, also meets. `harness-state` is no path rule of the
    /// template (ruling R-89), so the runner can still write `.harness/`; other path rules stay.
    #[test]
    fn harness_state_is_no_static_edit_deny() {
        let text = include_str!("../../../template/harness/policy.toml");
        let policy = Policy::parse(text, std::path::Path::new(crate::policy::FILE)).unwrap();
        let out = permissions(&policy, &[], "main");
        let all: Vec<&String> = out.allow.iter().chain(&out.ask).chain(&out.deny).collect();
        assert!(
            all.iter().all(|rule| !rule.contains(".harness")),
            "a static .harness rule: {all:?}"
        );
        assert!(out.deny.iter().any(|rule| rule == "Edit(**/.env)"));
    }

    /// The same sandbox effect stopped `git add` and `git commit` from writing `.git/index.lock`
    /// in a Claude project, so `.git/` is no path rule either (ruling R-90).
    #[test]
    fn git_internals_is_no_static_edit_deny() {
        let text = include_str!("../../../template/harness/policy.toml");
        let policy = Policy::parse(text, std::path::Path::new(crate::policy::FILE)).unwrap();
        let out = permissions(&policy, &[], "main");
        let all: Vec<&String> = out.allow.iter().chain(&out.ask).chain(&out.deny).collect();
        assert!(
            all.iter().all(|rule| !rule.contains(".git/")),
            "a static .git rule: {all:?}"
        );
    }
}
