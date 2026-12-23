//! Compiles the policy's deny rules into Codex `prefix_rule` entries (`.codex/rules/*.rules`).
//! The tests decide a command the way those entries do.
//!
//! Codex has no allow list; its sandbox and approval policy cover the rest, so only deny rules
//! become `decision = "forbidden"`. A prefix rule matches whole words, so a pattern with a
//! `*` word has no Codex form; it is left out and the rule's `gap` says so.

use super::{Decision, Policy, Word, parse_pattern};

/// One compiled prefix rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrefixRule {
    /// The policy rule ID.
    pub id: String,
    /// The words.
    pub pattern: Vec<Word>,
    /// The justification Codex shows.
    pub justification: String,
}

/// The prefix rules of `policy` for a project with `packs`.
#[must_use]
pub fn prefix_rules(policy: &Policy, packs: &[String], default_branch: &str) -> Vec<PrefixRule> {
    let mut out = Vec::new();
    for rule in policy
        .rules_for(packs)
        .filter(|rule| rule.decision == Decision::Deny && rule.for_agent("codex"))
    {
        for words in rule_prefixes(rule, default_branch) {
            out.push(PrefixRule {
                id: rule.id.clone(),
                pattern: words,
                justification: format!("deny:{} {}", rule.id, rule.reason),
            });
        }
    }
    out
}

/// The prefix-rule words the patterns of `rule` compile to; a pattern with a `*` word has none.
#[must_use]
pub fn rule_prefixes(rule: &super::CommandRule, default_branch: &str) -> Vec<Vec<Word>> {
    rule.patterns
        .iter()
        .filter_map(|pattern| parse_pattern(pattern, default_branch).ok())
        .filter(|words| !words.iter().any(|word| matches!(word, Word::Prefix(_))))
        .collect()
}

/// The text of `.codex/rules/project.rules` for `rules`.
#[must_use]
pub fn render(rules: &[PrefixRule]) -> String {
    let mut out = Vec::new();
    for rule in rules {
        let words: Vec<String> = rule
            .pattern
            .iter()
            .map(|word| match word {
                Word::Any(choices) if choices.len() == 1 => quote(&choices.join("")),
                Word::Any(choices) => format!(
                    "[{}]",
                    choices
                        .iter()
                        .map(|c| quote(c))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                Word::Prefix(prefix) => quote(prefix),
            })
            .collect();
        out.push(format!(
            "prefix_rule(\n    pattern = [{}],\n    decision = \"forbidden\",\n    justification = {},\n)\n\n",
            words.join(", "),
            quote(&rule.justification)
        ));
    }
    out.concat()
}

fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// True when Codex forbids `command` under `rules`: one simple command of it, as written (no
/// wrapper taken off), starts with a rule's words.
#[cfg(test)]
pub(super) fn forbids(rules: &[PrefixRule], command: &str) -> bool {
    super::argv::split(command).iter().any(|words| {
        rules
            .iter()
            .any(|rule| super::prefix_matches(&rule.pattern, words))
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn renders_the_source_form() {
        let text = "version = 1\n[tiers]\n[defaults]\nunmatched = \"ask\"\n[headless]\n\
                    [sandbox]\ndefault = true\nmode = \"m\"\nnetwork = true\n\
                    codex_approval_policy = \"a\"\ncodex_approvals_reviewer = \"r\"\n\
                    [[command]]\nid = \"git-push-delete\"\ntier = \"T2\"\ndecision = \"deny\"\n\
                    patterns = [\"git push --delete|-d\", \"git push origin +*\"]\n\
                    reason = \"deletes a remote branch\"\n";
        let policy = Policy::parse(text, Path::new("p")).unwrap();
        let rules = prefix_rules(&policy, &[], "main");
        assert_eq!(
            render(&rules),
            "prefix_rule(\n    pattern = [\"git\", \"push\", [\"--delete\", \"-d\"]],\n    \
             decision = \"forbidden\",\n    justification = \"deny:git-push-delete deletes a \
             remote branch\",\n)\n\n"
        );
        assert!(forbids(&rules, "cd x && git push -d origin feat/x"));
        assert!(!forbids(&rules, "git push origin +main"));
    }
}
