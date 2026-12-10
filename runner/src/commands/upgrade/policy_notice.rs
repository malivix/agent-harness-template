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
/// `root` does not. Empty when there is nothing to say, or when either has no policy file.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] when a policy file or the project file does not load.
pub(super) fn lines(
    root: &Path,
    source: &Source,
    packs: &[String],
) -> Result<Vec<String>, HarnessError> {
    let template_root = source.dir.join("template");
    if !root.join(FILE).is_file() || !template_root.join(FILE).is_file() {
        return Ok(Vec::new());
    }
    let project = crate::config::project::Project::load(root)?;
    let branch = project.workspace.default_branch.as_deref();
    Ok(compare(
        &Policy::load(root)?,
        &Policy::load(&template_root)?,
        packs,
        branch.unwrap_or("main"),
    ))
}

/// [`lines`] for the policy `ours` of a project with `packs`, and the template's `theirs`.
fn compare(ours: &Policy, theirs: &Policy, packs: &[String], branch: &str) -> Vec<String> {
    let have = claude::permissions(ours, packs, branch);
    let missing = missing_rules(&have, theirs, packs, branch);
    let asks = ours.defaults.unmatched != Decision::Allow;
    if !missing.is_empty() {
        let effect = if asks {
            "copy them before you set unmatched = \"allow\""
        } else {
            "unmatched = \"allow\" runs those commands with no question, so copy them now"
        };
        return vec![format!(
            "upgrade: {FILE} refuses less than the template's; rules to copy: {}; {effect}",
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
        .map(|inner| inner.replace('*', "x"));
    have.deny.iter().any(|own| {
        own == rule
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

    /// Missing refusals are named, and come before any advice to stop the asking.
    #[test]
    fn missing_refusals_are_named_first() {
        let narrow = edited("-r|-R|-rf|-fr|-Rf|-fR|--recursive", "-r|-R|--recursive");
        let asking = compare_to_template(&narrow.replace(ALLOW, ASK));
        assert_eq!(asking.len(), 1, "{asking:?}");
        assert!(
            asking[0].contains("rules to copy: rm-recursive-home-or-root; copy them before"),
            "{asking:?}"
        );
        let allowing = compare_to_template(&narrow);
        assert!(allowing[0].contains("with no question"), "{allowing:?}");
    }

    /// A path rule counts, and so does a rule the project only weakened to "ask".
    #[test]
    fn path_rules_and_weakened_rules_count() {
        let text = edited("\"**/*.pem\"", "\"**/*.other\"").replace(
            "id = \"git-reset-hard\"\ntier = \"T1\"\ndecision = \"deny\"",
            "id = \"git-reset-hard\"\ntier = \"T1\"\ndecision = \"ask\"",
        );
        let lines = compare_to_template(&text);
        assert!(
            lines[0].contains("rules to copy: git-reset-hard, secrets;"),
            "{lines:?}"
        );
    }

    /// A refusal under another ID, or a wider one, is not missing; a rule of a pack the project
    /// does not use is not asked for.
    #[test]
    fn a_wider_refusal_and_another_pack_s_rule_are_not_missing() {
        let wider = edited(
            "patterns = [\"git reset --hard\"]",
            "patterns = [\"git reset\"]",
        )
        .replace("id = \"git-reset-hard\"", "id = \"own-name\"");
        assert_eq!(compare_to_template(&wider), Vec::<String>::new());
        let no_publish = edited("[\"cargo publish\"]", "[\"cargo yank\"]");
        assert_ne!(compare_to_template(&no_publish), Vec::<String>::new());
        let none: &[String] = &[];
        assert_eq!(
            compare(&policy(&no_publish), &policy(TEMPLATE), none, "main"),
            Vec::<String>::new()
        );
    }
}
