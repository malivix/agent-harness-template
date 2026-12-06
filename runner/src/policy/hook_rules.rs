//! The rules `hook policy` applies (findings S7 and S6).
//!
//! The hook judges each simple command of the normalized line ([`argv::commands`]): wrappers,
//! paths, nested shells and git's global options are taken off first, so `command gh release
//! create`, `/usr/bin/gh ...` and `bash -c "..."` meet the same rules as the plain command.
//! Words are compared without regard to ASCII case (git keys are case-blind, and so is a
//! default macOS file system).
//!
//! It applies every `deny` rule of the policy for the project's packs, whichever agents the rule
//! is compiled for: the hook is what both agents share. A rule without `enforced_by =
//! "hook:policy"` matches as a prefix of a simple command, as the agents' own matchers do. A
//! `hook:policy` rule (also `ask`, which denies here) matches anywhere: the pattern's words up
//! to its first flag or `*` word must start the command, and each later word may sit anywhere
//! after them, as its own word, as `--flag=value`, or for a short flag glued to its value
//! (`-XPOST`). Ruling R-4: a method flag (`-X`, `--method`) whose value is `GET` reads, so it
//! does not match.

use super::{Decision, Policy, Word, argv, parse_pattern, prefix_matches};

/// The method flags whose `GET` value is a read (ruling R-4).
const METHOD_FLAGS: &[&str] = &["-X", "--method"];

/// A denial: the rule ID and its reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Denial {
    /// The rule ID.
    pub id: String,
    /// Why.
    pub reason: String,
}

/// The first rule of `policy` that denies the shell line `command`, for a project with `packs`.
#[must_use]
pub fn denial(
    policy: &Policy,
    packs: &[String],
    default_branch: &str,
    command: &str,
) -> Option<Denial> {
    denial_in(policy, packs, default_branch, &argv::commands(command))
}

/// The first rule of `policy` that denies one of the normalized simple `commands`.
#[must_use]
pub fn denial_in(
    policy: &Policy,
    packs: &[String],
    default_branch: &str,
    commands: &[Vec<String>],
) -> Option<Denial> {
    let commands: Vec<Vec<String>> = commands
        .iter()
        .map(|words| words.iter().map(|word| word.to_lowercase()).collect())
        .collect();
    policy
        .rules_for(packs)
        .filter(|rule| {
            let hooked = rule.enforced_by.as_deref() == Some("hook:policy");
            rule.decision == Decision::Deny || (hooked && rule.decision == Decision::Ask)
        })
        .find(|rule| {
            let matcher = if rule.enforced_by.as_deref() == Some("hook:policy") {
                flag_pattern_matches
            } else {
                prefix_matches
            };
            rule.patterns.iter().any(|pattern| {
                let lowered = super::expand(pattern, default_branch).to_lowercase();
                parse_pattern(&lowered, default_branch)
                    .is_ok_and(|words| commands.iter().any(|given| matcher(&words, given)))
            })
        })
        .map(|rule| Denial {
            id: rule.id.clone(),
            reason: rule.reason.clone(),
        })
}

/// True when `given` starts with the words of `pattern` before its first flag or `*` word and
/// holds each later pattern word somewhere after them.
fn flag_pattern_matches(pattern: &[Word], given: &[String]) -> bool {
    let lead = pattern
        .iter()
        .position(|word| match word {
            Word::Any(choices) => choices.iter().any(|choice| choice.starts_with('-')),
            Word::Prefix(_) => true,
        })
        .unwrap_or(pattern.len());
    let (head, rest) = pattern.split_at(lead);
    if !prefix_matches(head, given) {
        return false;
    }
    let tail = given.get(head.len()..).unwrap_or_default();
    rest.iter().all(|word| flag_present(word, tail))
}

/// True when `word` appears in `tail` as a flag, apart from a method flag set to `GET`.
fn flag_present(word: &Word, tail: &[String]) -> bool {
    let Word::Any(choices) = word else {
        return tail.iter().any(|given| word.matches(given));
    };
    tail.iter().enumerate().any(|(index, given)| {
        choices.iter().any(|flag| {
            let value = if given == flag {
                Some(tail.get(index + 1).map_or("", String::as_str))
            } else if let Some(value) = given.strip_prefix(&format!("{flag}=")) {
                Some(value)
            } else if flag.len() == 2 && flag.starts_with('-') && given.starts_with(flag.as_str()) {
                given.get(2..)
            } else {
                None
            };
            value.is_some_and(|value| {
                let method = METHOD_FLAGS
                    .iter()
                    .any(|method| method.eq_ignore_ascii_case(flag));
                !(method && value.eq_ignore_ascii_case("GET"))
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn policy() -> Policy {
        Policy::parse(
            include_str!("../../../template/harness/policy.toml"),
            Path::new("policy.toml"),
        )
        .unwrap()
    }

    #[test]
    fn a_write_method_anywhere_is_denied_and_get_is_a_read() {
        let policy = policy();
        let deny = |command: &str| denial(&policy, &[], "main", command).map(|found| found.id);
        assert_eq!(
            deny("gh api repos/o/r -X POST").as_deref(),
            Some("gh-api-write")
        );
        assert_eq!(
            deny("gh api --method=PATCH repos/o/r").as_deref(),
            Some("gh-api-write")
        );
        assert_eq!(
            deny("gh api -XDELETE repos/o/r").as_deref(),
            Some("gh-api-write")
        );
        assert_eq!(
            deny("cd a && gh api repos/o/r -f title=x").as_deref(),
            Some("gh-api-write")
        );
        assert_eq!(deny("gh api -X GET repos/o/r/pulls/1/comments"), None);
        assert_eq!(deny("gh api repos/o/r/pulls/12/comments"), None);
        assert_eq!(deny("gh pr view -X"), None);
    }

    /// Finding S7: a wrapper, an absolute path, a nested shell, a compound command or a git
    /// alias must not hide a denied command from the hook. Each line names one bypass.
    #[test]
    fn wrappers_aliases_and_compound_commands_are_judged_per_part() {
        let policy = policy();
        let deny = |command: &str| denial(&policy, &[], "main", command).map(|found| found.id);
        for (command, id) in [
            ("command gh release create v1", "gh-release"),
            ("/usr/bin/gh release create v1", "gh-release"),
            ("env -i PATH=/bin gh release create v1", "gh-release"),
            ("env -u HOME -C /tmp gh release create v1", "gh-release"),
            ("sh -c \"gh release create v1\"", "gh-release"),
            ("bash -lc 'cd x && gh release create v1'", "gh-release"),
            ("zsh -c 'git push --force'", "git-force-push"),
            ("echo v1 | xargs -I{} gh release create {}", "gh-release"),
            ("xargs -n1 gh release create < tags", "gh-release"),
            (
                "builtin exec nice -n 5 timeout -s KILL 60 gh release create v1",
                "gh-release",
            ),
            ("nohup sudo -u me gh release create v1", "gh-release"),
            ("git status && gh release create v1", "gh-release"),
            ("git status; git push --force", "git-force-push"),
            ("true || git tag v1", "git-tag"),
            ("echo $(gh release create v1)", "gh-release"),
            ("echo \"`git push --force`\"", "git-force-push"),
            ("(gh release create v1)", "gh-release"),
            ("if true; then git push -f; fi", "git-force-push"),
            ("eval 'gh release create v1'", "gh-release"),
            (
                "find . -name x -exec gh release create v1 \\;",
                "gh-release",
            ),
            ("GH_HOST=x \\gh 're'lease create v1", "gh-release"),
            ("git --no-pager push --force", "git-force-push"),
            ("git -c user.name=x push --force", "git-force-push"),
            ("git --git-dir=.git --work-tree . tag v1", "git-tag"),
            (
                "git -c alias.x='!gh release create v1' x",
                "git-exec-setting",
            ),
            (
                "git -c core.pager='gh release create v1' log",
                "git-exec-setting",
            ),
            ("git --config-env=alias.x=VAR x", "git-exec-setting"),
            ("cat <<< x\ngh release create v1", "gh-release"),
            ("time -p gh release create v1", "gh-release"),
            (
                "git config alias.x '!gh release create v1'",
                "git-exec-config",
            ),
            ("git config --add alias.x '!sh'", "git-exec-config"),
            (
                "git config set core.sshCommand 'sh -c x'",
                "git-exec-config",
            ),
            ("git config --global user.name x", "git-config-global"),
            ("git config --system core.editor vi", "git-config-global"),
            ("git -c core.hooksPath=/dev/null commit -m x", "skip-hooks"),
            ("git -c CORE.HOOKSPATH=/dev/null commit -m x", "skip-hooks"),
            ("GH release create v1", "gh-release"),
        ] {
            assert_eq!(deny(command).as_deref(), Some(id), "{command}");
        }
    }

    /// The nearest valid inputs of the bypasses above pass.
    #[test]
    fn plain_work_with_wrappers_and_quoted_text_passes() {
        let policy = policy();
        let deny = |command: &str| denial(&policy, &[], "main", command).map(|found| found.id);
        for command in [
            "git status && git push -u origin feat/x",
            "timeout 600 git push --force-with-lease origin feat/x",
            "git commit -m 'do not git push --force; gh release create'",
            "git commit -m \"$(cat <<'EOF'\nfix: x\n\ngit push --force is denied\nEOF\n)\"",
            "git -C ../w log --oneline -3",
            "git -c color.ui=never diff",
            "git config user.name",
            "git config --local user.email a@b",
            "sh -c 'gh release view v1'",
            "env FOO=1 gh pr view 12",
            "echo '$(gh release create v1)'",
            "rg 'git push --force' docs",
            "git grep -c include",
            "git log -c --grep alias.x",
            "cat <<< 'gh release create v1'",
        ] {
            assert_eq!(deny(command), None, "{command}");
        }
    }

    /// A Codex argv reaches the same rules as a line: each word stays one word.
    #[test]
    fn an_argv_is_normalized_like_a_line() {
        let policy = policy();
        let deny = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
            denial_in(&policy, &[], "main", &argv::normalize(&words)).map(|found| found.id)
        };
        assert_eq!(
            deny(&["/bin/bash", "-e", "-c", "gh release create v1"]).as_deref(),
            Some("gh-release")
        );
        assert_eq!(
            deny(&["env", "-i", "git", "push", "--force"]).as_deref(),
            Some("git-force-push")
        );
        assert_eq!(
            deny(&["git", "commit", "-m", "a; gh release create v1"]),
            None
        );
    }
}
