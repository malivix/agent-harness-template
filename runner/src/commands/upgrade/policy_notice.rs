//! The notice of `harness upgrade` about `harness/policy.toml`. The file is the project's own,
//! so an upgrade never changes it (class `local`), and a refusal the template gained would go
//! unnoticed. That matters most where no question stands behind a missing refusal: with
//! `unmatched = "allow"` a command no rule names runs (ruling R-93).

use std::path::Path;

use crate::exit::HarnessError;
use crate::policy::claude::{self, Permissions};
use crate::policy::{Decision, FILE, Policy};
use crate::scaffold::source::Source;

/// The lines about what the template at `source` refuses and the policy of the project at
/// `root` does not. Empty when there is nothing to say, or when either has no policy file. A
/// file that does not load is said, never an error: a notice must not stop an upgrade half way,
/// and a newer template's policy may hold keys this runner does not know.
pub(super) fn with_project(
    root: &Path,
    source: &Source,
    project: Result<crate::config::project::Project, HarnessError>,
) -> Vec<String> {
    let template_root = source.dir.join("template");
    if !root.join(FILE).is_file() || !template_root.join(FILE).is_file() {
        return Vec::new();
    }
    project.and_then(|project| load_and_compare(root, &template_root, &project)).unwrap_or_else(|error| {
        vec![format!(
            "upgrade: could not compare {FILE} with the template's, so a missing refusal is not \
             named here: {error}"
        )]
    })
}

/// [`compare`] for the project at `root`, with the packs `harness sync` compiles rules for.
fn load_and_compare(
    root: &Path,
    template_root: &Path,
    project: &crate::config::project::Project,
) -> Result<Vec<String>, HarnessError> {
    let branch = project.workspace.default_branch.as_deref();
    Ok(compare(
        &Policy::load(root)?,
        &Policy::load(template_root)?,
        &project.all_packs(),
        branch.unwrap_or("main"),
    ))
}

/// [`lines`] for the policy `ours` of a project with `packs`, and the template's `theirs`.
fn compare(ours: &Policy, theirs: &Policy, packs: &[String], branch: &str) -> Vec<String> {
    let mut out = compare_rules(ours, theirs, packs, branch);
    if theirs.sandbox.claude == Some(true) && ours.sandbox.claude.is_none() {
        out.push(format!(
            "upgrade: the template now runs Claude Code's shell commands in its sandbox; to do \
             the same, add claude = true under [sandbox] in {FILE} and run harness sync"
        ));
    }
    out
}

/// The part of [`compare`] about refusals and questions.
fn compare_rules(ours: &Policy, theirs: &Policy, packs: &[String], branch: &str) -> Vec<String> {
    let have = claude::permissions(ours, packs, branch);
    let missing = missing_rules(&have, theirs, packs, branch);
    let asks = ours.defaults.unmatched != Decision::Allow;
    if !missing.is_empty() {
        let effect = if asks {
            "before the owner sets unmatched = \"allow\""
        } else {
            "now, since unmatched = \"allow\" runs those commands with no question"
        };
        return vec![format!(
            "upgrade: {FILE} refuses less than the template's; rules to copy: {}. Add their \
             patterns to your own rules and run harness sync, {effect}",
            missing.join(", ")
        )];
    }
    if asks && theirs.defaults.unmatched == Decision::Allow {
        return vec![format!(
            "upgrade: the template no longer asks before a command that no rule names; to do the \
             same, set unmatched = \"allow\" in {FILE} and run harness sync"
        )];
    }
    Vec::new()
}

/// The IDs of the deny rules of `theirs` that `have` does not cover whole.
fn missing_rules(
    have: &Permissions,
    theirs: &Policy,
    packs: &[String],
    branch: &str,
) -> Vec<String> {
    let commands = theirs
        .rules_for(packs)
        .filter(|rule| rule.decision == Decision::Deny && rule.for_agent("claude"))
        .filter(|rule| {
            let wanted = claude::rules_of(rule, branch);
            !wanted.iter().all(|text| covered(have, text))
        })
        .map(|rule| rule.id.clone());
    let paths = theirs
        .path_rules
        .iter()
        .filter(|rule| rule.decision == Decision::Deny && rule.compiled_for("claude"))
        .filter(|rule| {
            let mut wanted = rule.globs.iter().map(|glob| format!("Edit({glob})"));
            !wanted.all(|text| covered(have, &text))
        })
        .map(|rule| rule.id.clone());
    commands.chain(paths).collect()
}

/// True when a deny rule of `have` is `rule`, or a wider one that matches what `rule` does.
fn covered(have: &Permissions, rule: &str) -> bool {
    let command = rule
        .strip_prefix("Bash(")
        .and_then(|rest| rest.strip_suffix(')'))
        // `*` stands for any text, so no literal pattern of the project may match it.
        .map(|inner| inner.replace('*', "\u{1}"));
    // `Edit(**/.env.*)` covers each glob that only narrows its last `*`.
    let path = |own: &str| {
        own.starts_with("Edit(")
            && own
                .strip_suffix("*)")
                .and_then(|prefix| rule.strip_prefix(prefix))
                .is_some_and(|rest| !rest.contains('/'))
    };
    have.deny.iter().any(|own| {
        own == rule
            || path(own)
            || command
                .as_deref()
                .is_some_and(|command| claude::rule_matches(own, command))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATE: &str = include_str!("../../../../template/harness/policy.toml");

    fn policy(text: &str) -> Policy {
        Policy::parse(text, Path::new(FILE)).unwrap()
    }

    fn compare_to_template(ours: &str) -> Vec<String> {
        compare(
            &policy(ours),
            &policy(TEMPLATE),
            &["rust".to_owned()],
            "main",
        )
    }

    /// The template's text with the line that holds `pattern` replaced.
    fn edited(pattern: &str, with: &str) -> String {
        let text = TEMPLATE.replace(pattern, with);
        assert_ne!(text, TEMPLATE, "{pattern}");
        text
    }

    const ALLOW: &str = "unmatched = \"allow\"";
    const ASK: &str = "unmatched = \"ask\"";

    #[test]
    fn the_template_s_own_policy_gets_no_notice() {
        assert_eq!(compare_to_template(TEMPLATE), Vec::<String>::new());
    }

    /// An older policy that asks, with every refusal, hears how to stop the asking.
    #[test]
    fn a_policy_that_asks_hears_of_the_choice() {
        let lines = compare_to_template(&edited(ALLOW, ASK));
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("no longer asks"), "{lines:?}");
    }

    /// A policy from before the sandbox key hears how to turn the sandbox on, beside the rest.
    #[test]
    fn a_policy_without_the_sandbox_hears_of_it() {
        let older = edited("\nclaude = true\n", "\n");
        let lines = compare_to_template(&older);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("claude = true"), "{lines:?}");
        let asking = compare_to_template(&older.replace(ALLOW, ASK));
        assert_eq!(asking.len(), 2, "{asking:?}");
        let chosen = edited("\nclaude = true\n", "\nclaude = false\n");
        assert_eq!(compare_to_template(&chosen), Vec::<String>::new());
    }

    /// Missing refusals are named, and come before any advice to stop the asking.
    #[test]
    fn missing_refusals_are_named_first() {
        let narrow = edited("-r|-R|-rf|-fr|-Rf|-fR|--recursive", "-r|-R|--recursive");
        let asking = compare_to_template(&narrow.replace(ALLOW, ASK));
        assert_eq!(asking.len(), 1, "{asking:?}");
        assert!(
            asking[0].contains("rules to copy: rm-recursive-home-or-root. Add"),
            "{asking:?}"
        );
        assert!(asking[0].contains("before the owner"), "{asking:?}");
        let allowing = compare_to_template(&narrow);
        assert!(allowing[0].contains("with no question"), "{allowing:?}");
    }

    /// A path rule counts, and so does a rule the project only weakened to "ask".
    #[test]
    fn path_rules_and_weakened_rules_count() {
        let text = edited("\"**/*.pem\"", "\"**/*.other\"").replace(
            "id = \"show-secret\"\ntier = \"T4\"\ndecision = \"deny\"",
            "id = \"show-secret\"\ntier = \"T4\"\ndecision = \"ask\"",
        );
        let lines = compare_to_template(&text);
        assert!(
            lines[0].contains("rules to copy: show-secret, secrets."),
            "{lines:?}"
        );
    }

    /// A project from before `.env.example` was editable refuses more than the template.
    #[test]
    fn the_older_wider_rules_are_not_missing() {
        let wide = edited(
            "\"**/.env.[0-9A-Za-df-z]*\", \"**/.env.e[0-9a-wyz]*\"",
            "\"**/.env.*\"",
        )
        .replace("gh secret|variable set|delete|remove", "gh secret|variable")
        .replace("gh auth token|git-credential", "gh auth");
        assert_eq!(compare_to_template(&wide), Vec::<String>::new());
    }

    /// A refusal under another ID, or a wider one, is not missing; a rule of a pack the project
    /// does not use is not asked for.
    #[test]
    fn a_wider_refusal_and_another_pack_s_rule_are_not_missing() {
        let wider = edited("\"gh repo delete\"", "\"gh repo\"")
            .replace("id = \"forge-delete\"", "id = \"own-name\"");
        assert_eq!(compare_to_template(&wider), Vec::<String>::new());
        let ours = edited("\"cargo publish\"", "\"cargo yank\"");
        let missing = |packs: &[String]| compare(&policy(&ours), &policy(TEMPLATE), packs, "main");
        assert_eq!(missing(&["rust".to_owned()]).len(), 1);
        assert_eq!(missing(&[]), Vec::<String>::new());
    }

    fn compare_api_patterns(text: &str, patterns: &[&str]) -> Vec<String> {
        let mut older = policy(text);
        let rule = older
            .commands
            .iter_mut()
            .find(|rule| rule.id == "gh-api-write")
            .unwrap();
        rule.patterns = patterns
            .iter()
            .map(|pattern| (*pattern).to_owned())
            .collect();
        compare(&older, &policy(TEMPLATE), &["rust".to_owned()], "main")
    }

    #[test]
    fn an_uppercase_only_policy_gets_the_write_rule_notice() {
        let lines = compare_api_patterns(
            TEMPLATE,
            &[
                "gh api -X|--method POST|PUT|PATCH|DELETE",
                "gh api -f|-F|--input",
            ],
        );
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].contains("rules to copy: gh-api-write."),
            "{lines:?}"
        );
    }

    /// The short list of the template is inside that of 0.5.0, so an upgrade asks for no rule.
    #[test]
    fn the_longer_list_of_an_older_project_is_enough() {
        let older = edited(
            "\"gh auth login\"",
            "\"gh auth login|logout|refresh|switch\"",
        );
        assert_eq!(
            compare_api_patterns(&older, &["gh api -X|--method|-f|-F|--input"]),
            Vec::<String>::new()
        );
    }
}
