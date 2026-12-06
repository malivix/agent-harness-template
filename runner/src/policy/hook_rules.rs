//! The rules `hook policy` applies (findings S7 and S6, review findings 4 and 5).
//!
//! The hook judges each simple command of the normalized line ([`argv::commands`]): wrappers,
//! paths, nested shells and git's global options are taken off first, so `command gh release
//! create`, `/usr/bin/gh ...` and `bash -c "..."` meet the same rules as the plain command.
//! Words are compared without regard to ASCII case (git keys are case-blind, and so is a
//! default macOS file system).
//!
//! It applies every `deny` rule of the policy for the project's packs, whichever agents the rule
//! is compiled for: the hook is what both agents share. A rule's `patterns` match as a prefix
//! of a simple command, as the agents' own matchers do; a `hook:policy` rule (also `ask`, which
//! denies here) with no `when` entries matches its patterns anywhere: the pattern's words up to its first flag or `*`
//! word must start the command, and each later word may sit anywhere after them, as its own
//! word, as `--flag=value`, or for a short flag glued to its value (`-XPOST`). Ruling R-4: a
//! method flag (`-X`, `--method`) whose value is `GET` reads, so it does not match. A rule's
//! `when` entries ([`super::When`]) match the head words after any options between them, then
//! flags anywhere (clusters such as `-fd` included) and plain arguments by glob.
//!
//! `{default_branch}` expands to the trusted default branch and to `main` and `master`, so a
//! project file cannot rename the branch the rules guard (review finding 7).
//!
//! A word the shell decides when it runs ([`Dyn`]) at a position a rule reads makes the rule's
//! verdict unknown, and an unknown verdict denies with [`DYNAMIC`]: the hook fails closed on
//! what it cannot read. Compiled in besides the policy: a push of a tag ref, of `--tags` or
//! `--follow-tags`, or of a ref that names an existing tag ([`TAG_PUSH`]); and the code of an
//! inline interpreter, read as words, meets the rules too.

use super::argv::{self, Command, Dyn, Judged};
use super::{CommandRule, Decision, Policy, When, Word, parse_pattern};

pub use super::argv::{DYNAMIC, EXEC_ENV};

/// The ID of the compiled-in denial of a tag push.
pub const TAG_PUSH: &str = "tag-push";

/// The method flags whose `GET` value is a read (ruling R-4).
const METHOD_FLAGS: &[&str] = &["-x", "--method"];

/// The options, by program, that take the next word as their value where they sit between a
/// rule's head words (lowercase, as the words are compared).
const OPTION_VALUES: &[(&str, &[&str])] = &[
    ("gh", &["-r", "--repo", "--hostname"]),
    (
        "cargo",
        &[
            "--config",
            "-z",
            "--color",
            "-c",
            "--manifest-path",
            "--target-dir",
            "-j",
            "--jobs",
            "-p",
            "--package",
        ],
    ),
];

/// How many words of code after a program word the code scan reads.
const CODE_WINDOW: usize = 64;

/// A denial: the rule ID and its reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Denial {
    /// The rule ID.
    pub id: String,
    /// Why.
    pub reason: String,
}

/// What a rule makes of a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Verdict {
    /// It does not match.
    No,
    /// A word the rule reads is decided when the command runs.
    Unknown,
    /// It matches.
    Yes,
}

/// The first rule of `policy` that denies the shell line `command`, for a project with `packs`.
#[must_use]
pub fn denial(
    policy: &Policy,
    packs: &[String],
    default_branch: &str,
    command: &str,
) -> Option<Denial> {
    let none = |_: &str| false;
    denial_with(
        policy,
        packs,
        default_branch,
        &argv::commands(command),
        &none,
    )
}

/// The denial of the judged line `judged`: the first rule that matches one of its commands,
/// then a tag push (`tag_exists` says whether a name is an existing tag), then a rule that
/// matches the code of an inline interpreter, then a rule that cannot be decided, then the
/// refusals of the line itself.
#[must_use]
pub fn denial_with(
    policy: &Policy,
    packs: &[String],
    default_branch: &str,
    judged: &Judged,
    tag_exists: &dyn Fn(&str) -> bool,
) -> Option<Denial> {
    let rules = compile(policy, packs, default_branch);
    let mut unknown: Option<&str> = None;
    for command in &judged.commands {
        let lowered = lower(&command.words);
        for rule in &rules {
            match rule.verdict(&lowered, &command.dynamic) {
                Verdict::Yes => return Some(rule.denial("")),
                Verdict::Unknown => {
                    unknown.get_or_insert(&rule.rule.id);
                }
                Verdict::No => {}
            }
        }
    }
    if let Some(reason) = judged
        .commands
        .iter()
        .find_map(|command| tag_push(command, tag_exists))
    {
        return Some(Denial {
            id: TAG_PUSH.to_owned(),
            reason: format!("{reason}; only the owner publishes, tags or releases"),
        });
    }
    if let Some(found) = judged
        .code
        .iter()
        .find_map(|code| code_denial(&rules, code))
    {
        return Some(found);
    }
    if let Some(id) = unknown {
        return Some(Denial {
            id: DYNAMIC.to_owned(),
            reason: format!(
                "{}: rule {id} reads a word the shell decides when it runs",
                argv::DYNAMIC_REASON
            ),
        });
    }
    judged.refusals.first().map(|refusal| Denial {
        id: refusal.id.to_owned(),
        reason: refusal.reason.clone(),
    })
}

/// `words` in lowercase.
fn lower(words: &[String]) -> Vec<String> {
    words.iter().map(|word| word.to_lowercase()).collect()
}

/// The branch names `{default_branch}` stands for: the trusted one, `main` and `master`.
fn branches(default_branch: &str) -> Vec<String> {
    let mut out = vec![default_branch.to_lowercase()];
    for name in ["main", "master"] {
        if !out.iter().any(|have| have == name) {
            out.push(name.to_owned());
        }
    }
    out
}

/// A rule ready to match: its patterns and `when` entries expanded for each branch name.
struct Compiled<'a> {
    rule: &'a CommandRule,
    hooked: bool,
    patterns: Vec<Vec<Word>>,
    whens: Vec<CompiledWhen>,
}

/// A `when` entry in lowercase, its globs expanded.
struct CompiledWhen {
    head: Vec<Word>,
    flags_any: Vec<String>,
    flags_none: Vec<String>,
    args_any: Vec<String>,
    value_flags: Vec<String>,
}

/// The deny rules of `policy` for `packs` (and the `ask` rules the hook enforces), compiled.
fn compile<'a>(policy: &'a Policy, packs: &'a [String], default_branch: &str) -> Vec<Compiled<'a>> {
    let names = branches(default_branch);
    policy
        .rules_for(packs)
        .filter(|rule| {
            let hooked = rule.enforced_by.as_deref() == Some("hook:policy");
            rule.decision == Decision::Deny || (hooked && rule.decision == Decision::Ask)
        })
        .map(|rule| {
            let mut patterns = Vec::new();
            for pattern in &rule.patterns {
                for name in &names {
                    let lowered = super::expand(pattern, name).to_lowercase();
                    if let Ok(words) = parse_pattern(&lowered, name)
                        && !patterns.contains(&words)
                    {
                        patterns.push(words);
                    }
                }
            }
            Compiled {
                rule,
                hooked: rule.enforced_by.as_deref() == Some("hook:policy") && rule.when.is_empty(),
                patterns,
                whens: rule
                    .when
                    .iter()
                    .filter_map(|when| compile_when(when, &names))
                    .collect(),
            }
        })
        .collect()
}

/// One `when` entry in lowercase, its `args_any` expanded for each branch name.
fn compile_when(when: &When, names: &[String]) -> Option<CompiledWhen> {
    let lowered = |items: &[String]| -> Vec<String> {
        items.iter().map(|item| item.to_lowercase()).collect()
    };
    let mut args_any = Vec::new();
    for glob in &when.args_any {
        for name in names {
            let expanded = super::expand(glob, name).to_lowercase();
            if !args_any.contains(&expanded) {
                args_any.push(expanded);
            }
        }
    }
    Some(CompiledWhen {
        head: parse_pattern(&when.head.to_lowercase(), "main").ok()?,
        flags_any: lowered(&when.flags_any),
        flags_none: lowered(&when.flags_none),
        args_any,
        value_flags: lowered(&when.value_flags),
    })
}

impl Compiled<'_> {
    /// The rule's verdict on the lowercase `words` of a command: the strongest of its patterns
    /// and `when` entries.
    fn verdict(&self, words: &[String], dynamic: &[Dyn]) -> Verdict {
        let patterns = self.patterns.iter().map(|pattern| {
            if self.hooked {
                flag_pattern_verdict(pattern, words, dynamic)
            } else {
                prefix_verdict(pattern, words, dynamic)
            }
        });
        let whens = self
            .whens
            .iter()
            .map(|when| when_verdict(when, words, dynamic));
        patterns.chain(whens).max().unwrap_or(Verdict::No)
    }

    fn denial(&self, context: &str) -> Denial {
        Denial {
            id: self.rule.id.clone(),
            reason: format!(
                "denied by harness/policy.toml rule {}{context}: {}",
                self.rule.id, self.rule.reason
            ),
        }
    }
}

/// True when the word at `index` is decided when the command runs.
fn decided_later(dynamic: &[Dyn], index: usize) -> bool {
    dynamic
        .get(index)
        .is_some_and(|level| *level != Dyn::Static)
}

/// The verdict of a prefix `pattern` on `words`: a dynamic word where a pattern word sits makes
/// it unknown.
fn prefix_verdict(pattern: &[Word], words: &[String], dynamic: &[Dyn]) -> Verdict {
    for (index, word) in pattern.iter().enumerate() {
        let Some(given) = words.get(index) else {
            return Verdict::No;
        };
        // A dynamic program word is refused on its own; a builtin such as `[` is not.
        if index > 0 && decided_later(dynamic, index) {
            return Verdict::Unknown;
        }
        if !word.matches(given) {
            return Verdict::No;
        }
    }
    Verdict::Yes
}

/// The verdict of a `hook:policy` pattern: the words before its first flag or `*` word start
/// the command, and each later pattern word sits somewhere after them. An unquoted expansion in
/// the tail may hold the flag, so it makes the verdict unknown.
fn flag_pattern_verdict(pattern: &[Word], words: &[String], dynamic: &[Dyn]) -> Verdict {
    let lead = pattern
        .iter()
        .position(|word| match word {
            Word::Any(choices) => choices.iter().any(|choice| choice.starts_with('-')),
            Word::Prefix(_) => true,
        })
        .unwrap_or(pattern.len());
    let (head, rest) = pattern.split_at(lead);
    let start = prefix_verdict(head, words, dynamic);
    if start != Verdict::Yes {
        return start;
    }
    let tail = words.get(head.len()..).unwrap_or_default();
    if rest.iter().all(|word| flag_present(word, tail)) {
        return Verdict::Yes;
    }
    let bare = dynamic
        .get(head.len()..)
        .unwrap_or_default()
        .contains(&Dyn::Bare);
    if bare { Verdict::Unknown } else { Verdict::No }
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
                let method = METHOD_FLAGS.contains(&flag.as_str());
                !(method && value.eq_ignore_ascii_case("GET"))
            })
        })
    })
}

/// The verdict of the head words of a `when` entry and the index after them: the program,
/// then each word after any options between (an option of [`OPTION_VALUES`] takes its value,
/// and cargo's `+toolchain` is skipped too).
fn head_verdict(head: &[Word], words: &[String], dynamic: &[Dyn]) -> (Verdict, usize) {
    let (Some(first), Some(program)) = (head.first(), words.first()) else {
        return (Verdict::No, 0);
    };
    if !first.matches(program) {
        return (Verdict::No, 0);
    }
    let values = OPTION_VALUES
        .iter()
        .find(|(name, _)| name == program)
        .map_or(&[][..], |(_, values)| *values);
    let mut at = 1;
    for word in &head[1..] {
        while let Some(given) = words.get(at).filter(|_| !decided_later(dynamic, at)) {
            let option = given.starts_with('-') && given != "-";
            let toolchain = program == "cargo" && given.starts_with('+');
            if !option && !toolchain {
                break;
            }
            at += if values.contains(&given.as_str()) {
                2
            } else {
                1
            };
        }
        let Some(given) = words.get(at) else {
            return (Verdict::No, at);
        };
        if decided_later(dynamic, at) {
            return (Verdict::Unknown, at);
        }
        if !word.matches(given) {
            return (Verdict::No, at);
        }
        at += 1;
    }
    (Verdict::Yes, at)
}

/// The words after a rule's head: option words, plain words, and whether an unquoted expansion
/// sits among them (it may become any flag or argument).
#[derive(Default)]
struct Rest<'a> {
    flags: Vec<&'a str>,
    plain: Vec<&'a str>,
    bare: bool,
}

/// Splits `words` after a head; an option of `value_flags` takes the next word as its value.
fn rest_of<'a>(words: &'a [String], dynamic: &[Dyn], value_flags: &[String]) -> Rest<'a> {
    let mut out = Rest::default();
    let mut at = 0;
    let mut options = true;
    while let Some(word) = words.get(at) {
        let level = dynamic.get(at).copied().unwrap_or_default();
        at += 1;
        out.bare |= level == Dyn::Bare;
        if options && word == "--" {
            options = false;
        } else if options && word.starts_with('-') && word != "-" {
            out.flags.push(word);
            if argv::takes_value(word, value_flags) {
                at += 1;
            }
        } else {
            out.plain.push(word);
        }
    }
    out
}

/// True when the option word `word` is `flag`: the same word, `--flag=value`, or for a short
/// flag, its letter in a cluster before any letter that takes a value (`-am` holds no `-n`).
fn flag_matches(word: &str, flag: &str, value_flags: &[String]) -> bool {
    if word == flag
        || word
            .strip_prefix(flag)
            .is_some_and(|rest| rest.starts_with('='))
    {
        return true;
    }
    let Some(letter) = flag.strip_prefix('-').filter(|letter| letter.len() == 1) else {
        return false;
    };
    if word.starts_with("--") || !word.starts_with('-') {
        return false;
    }
    for found in word[1..].chars() {
        if found.to_string() == letter {
            return true;
        }
        if value_flags
            .iter()
            .any(|value| value[1..] == found.to_string())
        {
            return false;
        }
    }
    false
}

/// True when `glob` matches `text`; `*` stands for any text.
fn glob_matches(glob: &str, text: &str) -> bool {
    let parts: Vec<&str> = glob.split('*').collect();
    if parts.len() == 1 {
        return glob == text;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !text.starts_with(first) || text.len() < first.len() + last.len() || !text.ends_with(last) {
        return false;
    }
    let mut rest = &text[first.len()..text.len() - last.len()];
    for part in &parts[1..parts.len() - 1] {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    true
}

/// The verdict of one `when` entry on `words`.
fn when_verdict(when: &CompiledWhen, words: &[String], dynamic: &[Dyn]) -> Verdict {
    let (head, at) = head_verdict(&when.head, words, dynamic);
    if head != Verdict::Yes {
        return head;
    }
    let rest = rest_of(
        words.get(at..).unwrap_or_default(),
        dynamic.get(at..).unwrap_or_default(),
        &when.value_flags,
    );
    let any_flag = |flags: &[String]| {
        rest.flags.iter().any(|word| {
            flags
                .iter()
                .any(|flag| flag_matches(word, flag, &when.value_flags))
        })
    };
    let found = |hit: bool| match (hit, rest.bare) {
        (true, _) => Verdict::Yes,
        (false, true) => Verdict::Unknown,
        (false, false) => Verdict::No,
    };
    let flags = if when.flags_any.is_empty() {
        Verdict::Yes
    } else {
        found(any_flag(&when.flags_any))
    };
    let none = if any_flag(&when.flags_none) {
        Verdict::No
    } else {
        Verdict::Yes
    };
    let args = if when.args_any.is_empty() {
        Verdict::Yes
    } else {
        found(
            rest.plain
                .iter()
                .any(|word| when.args_any.iter().any(|glob| glob_matches(glob, word))),
        )
    };
    flags.min(none).min(args)
}

/// Why `command` pushes a tag, when it does: a tag ref or the word `tag` among its refspecs,
/// `--tags`, `--follow-tags` or `--mirror`, a refspec side that names an existing tag, or a git
/// setting that makes a plain push send tags.
fn tag_push(command: &Command, tag_exists: &dyn Fn(&str) -> bool) -> Option<String> {
    let words = &command.words;
    if words
        .first()
        .is_none_or(|program| !program.eq_ignore_ascii_case("git"))
    {
        return None;
    }
    let lowered = lower(words);
    let sub = lowered.get(1).map_or("", String::as_str);
    if sub == "-c" || sub == "config" {
        let setting = lowered.iter().skip(2).any(|word| {
            word.starts_with("push.followtags")
                || (word.starts_with("remote.")
                    && (word.contains(".push") || word.contains(".mirror")))
        });
        return setting.then(|| "a git setting that pushes tags".to_owned());
    }
    if sub != "push" {
        return None;
    }
    let mut plain = Vec::new();
    let mut at = 2;
    while let Some(word) = words.get(at) {
        at += 1;
        let low = word.to_lowercase();
        if matches!(low.as_str(), "--tags" | "--follow-tags" | "--mirror") {
            return Some(format!("`{low}` pushes tags"));
        }
        if matches!(
            low.as_str(),
            "--repo" | "-o" | "--push-option" | "--receive-pack" | "--exec"
        ) {
            at += 1;
        } else if !low.starts_with('-') {
            plain.push(word.as_str());
        }
    }
    plain.iter().skip(1).find_map(|spec| {
        let spec = spec.trim_start_matches('+');
        let (source, target) = spec.split_once(':').unwrap_or((spec, spec));
        let named = [source, target].into_iter().find(|side| {
            side.to_lowercase().starts_with("refs/tags/")
                || side.eq_ignore_ascii_case("tag")
                || (!side.is_empty() && tag_exists(side))
        });
        named.map(|side| format!("`{spec}` pushes the tag ref `{side}`"))
    })
}

/// The words of a code text: runs of characters that can make a shell word.
fn code_tokens(code: &str) -> Vec<String> {
    code.split(|c: char| {
        !(c.is_alphanumeric()
            || matches!(c, '-' | '_' | '.' | '/' | ':' | '@' | '+' | '=' | '~' | '$'))
    })
    .filter(|token| !token.is_empty())
    .map(str::to_lowercase)
    .collect()
}

/// The denial of a rule that matches the code `code`, read as words from each word on.
fn code_denial(rules: &[Compiled<'_>], code: &str) -> Option<Denial> {
    let tokens = code_tokens(code);
    let fixed = vec![Dyn::Static; tokens.len()];
    (0..tokens.len()).find_map(|start| {
        let end = (start + CODE_WINDOW).min(tokens.len());
        let words = &tokens[start..end];
        rules
            .iter()
            .find(|rule| rule.verdict(words, &fixed[start..end]) == Verdict::Yes)
            .map(|rule| rule.denial(" (in inline code)"))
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

    /// Review finding 5: lexer gaps. Each line hides a denied command from a lexer that does
    /// not read quotes inside `$(...)`, quoted here-document delimiters, arithmetic, ANSI-C
    /// quotes, functions, traps, runners, git's program-running subcommands, git settings in the
    /// environment or inline interpreter code.
    #[test]
    fn lexer_gaps_are_judged() {
        let policy = policy();
        let deny = |command: &str| denial(&policy, &[], "main", command).map(|found| found.id);
        for (command, id) in [
            ("echo \"$(echo ')'; gh release create v1)\"", "gh-release"),
            ("echo `echo \\` ; gh release create v1`", "gh-release"),
            (
                "cat <<\"E OF\"\nx\nE OF\ngh release create v1",
                "gh-release",
            ),
            ("((x=1<<2))\ngh release create v1", "gh-release"),
            ("echo $((1<<2))\ngh release create v1", "gh-release"),
            ("$'gh' release create v1", "gh-release"),
            ("$'\\x67h' release create v1", "gh-release"),
            ("$\"gh\" release create v1", "gh-release"),
            ("function f { gh release create v1; }; f", "gh-release"),
            ("f() { gh release create v1; }; f", "gh-release"),
            ("coproc gh release create v1", "gh-release"),
            ("trap 'gh release create v1' EXIT", "gh-release"),
            ("env -S'gh release create v1'", "gh-release"),
            ("env --split-string='gh release create v1'", "gh-release"),
            ("env -P /usr/bin gh release create v1", "gh-release"),
            ("sudo -iu root gh release create v1", "gh-release"),
            ("xargs --max-args 1 gh release create", "gh-release"),
            ("caffeinate -i gh release create v1", "gh-release"),
            ("arch -arm64 gh release create v1", "gh-release"),
            ("script -q /dev/null gh release create v1", "gh-release"),
            ("script -c 'gh release create v1' /dev/null", "gh-release"),
            ("csh -c 'gh release create v1'", "gh-release"),
            ("tcsh -c 'gh release create v1'", "gh-release"),
            ("fish -c 'gh release create v1'", "gh-release"),
            ("busybox sh -c 'gh release create v1'", "gh-release"),
            ("chrt -f 10 gh release create v1", "gh-release"),
            ("ionice -c 3 gh release create v1", "gh-release"),
            ("taskset 0x1 gh release create v1", "gh-release"),
            ("git rebase -x 'gh release create v1' main", "gh-release"),
            (
                "git rebase --exec='git push --force' main",
                "git-force-push",
            ),
            ("git bisect run gh release create v1", "gh-release"),
            ("git submodule foreach 'gh release create v1'", "gh-release"),
            (
                "git filter-branch --tree-filter 'gh release create v1'",
                "gh-release",
            ),
            ("git difftool -x 'gh release create v1'", "gh-release"),
            (
                "python3 -c \"import os; os.system('gh release create v1')\"",
                "gh-release",
            ),
            (
                "node -e \"require('child_process').execSync('git push --force')\"",
                "git-force-push",
            ),
            ("perl -e 'system(\"gh release create v1\")'", "gh-release"),
            ("ruby -e '`gh release create v1`'", "gh-release"),
            (
                "osascript -e 'do shell script \"gh release create v1\"'",
                "gh-release",
            ),
            ("cat <<EOF\n$(gh release create v1)\nEOF", "gh-release"),
            ("bash <<'EOF'\ngh release create v1\nEOF", "gh-release"),
            ("sh <<< 'gh release create v1'", "gh-release"),
            ("tee >(gh release create v1)", "gh-release"),
            ("ls 2>&1 | gh release create v1", "gh-release"),
        ] {
            assert_eq!(deny(command).as_deref(), Some(id), "{command}");
        }
    }

    /// Review finding 5: a command word the lexer cannot resolve (an expansion, a brace or a
    /// glob), a script read from stdin, and a git setting in the environment are denied.
    #[test]
    fn dynamic_commands_and_git_settings_in_the_environment_are_denied() {
        let policy = policy();
        let deny = |command: &str| denial(&policy, &[], "main", command).map(|found| found.id);
        for (command, id) in [
            ("{gh,} release create v1", DYNAMIC),
            ("/opt/homebrew/bin/g[h] release create v1", DYNAMIC),
            ("$(echo gh) release create v1", DYNAMIC),
            ("$GH release create v1", DYNAMIC),
            ("echo release | xargs -I{} gh {} create v1", DYNAMIC),
            ("echo create v1 | xargs gh release", DYNAMIC),
            ("gh $(echo release) create v1", DYNAMIC),
            ("echo gh release create v1 | sh", DYNAMIC),
            ("echo 'it", DYNAMIC),
            ("git push origin \"$(echo main)\"", DYNAMIC),
            (
                "GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=alias.x GIT_CONFIG_VALUE_0='!sh' git x",
                EXEC_ENV,
            ),
            ("GIT_PAGER='gh release create v1' git log", EXEC_ENV),
            ("GIT_SSH_COMMAND='sh -c x' git fetch", EXEC_ENV),
            ("GIT_EDITOR=x git commit", EXEC_ENV),
            ("GIT_EXTERNAL_DIFF=x git diff", EXEC_ENV),
            ("GIT_SEQUENCE_EDITOR=x git rebase -i main", EXEC_ENV),
            ("export GIT_PAGER=x; git log", EXEC_ENV),
            ("env GIT_PAGER=x git log", EXEC_ENV),
        ] {
            assert_eq!(deny(command).as_deref(), Some(id), "{command}");
        }
    }

    /// The nearest valid inputs of the lexer gaps pass.
    #[test]
    fn plain_lines_near_the_lexer_gaps_pass() {
        let policy = policy();
        let deny = |command: &str| denial(&policy, &[], "main", command).map(|found| found.id);
        for command in [
            "git commit -m \"$(cat <<'EOF'\nfix: don't stop (yet)\nEOF\n)\"",
            "echo \"$(date)\" && ls 2>&1",
            "x=$(git rev-parse HEAD) && echo \"$x\"",
            "[ -f x ] && [[ -n $x ]] && echo y",
            "find . -name '*.rs' -exec rustfmt {} +",
            "GIT_PAGER=cat git log && PAGER=cat git diff",
            "python3 -c 'print(1)'",
            "echo $((1<<2))",
            "cat <<\"E OF\"\ngh release create v1\nE OF",
            "$'ls' -la",
            "echo release | xargs -I{} echo {}",
            "cargo test 2>&1 | tail -5",
            "git push -u origin HEAD",
        ] {
            assert_eq!(deny(command), None, "{command}");
        }
    }

    /// Review finding 4: a flag after the operands, a global option before the subcommand or
    /// short flags glued together must not hide a denied command.
    #[test]
    fn flags_anywhere_and_global_options_are_judged() {
        let policy = policy();
        let deny = |command: &str| {
            denial(&policy, &["rust".to_owned()], "main", command).map(|found| found.id)
        };
        for (command, id) in [
            ("gh pr merge 12 --admin", "gh-pr-merge-admin"),
            ("gh pr review 12 --approve", "gh-pr-approve"),
            ("git push origin feat/x --force", "git-force-push"),
            ("git push -u origin x -f", "git-force-push"),
            ("git push -uf origin x", "git-force-push"),
            ("git commit -m x --no-verify", "skip-hooks"),
            ("git commit -am x -n", "skip-hooks"),
            ("git reset HEAD~1 --hard", "git-reset-hard"),
            ("git clean -fd", "git-clean"),
            ("rm -rf ~", "rm-recursive-home-or-root"),
            ("rm -rf /", "rm-recursive-home-or-root"),
            ("rm -fr $HOME", "rm-recursive-home-or-root"),
            ("git checkout -- .", "git-discard-tree"),
            ("git checkout HEAD -- .", "git-discard-tree"),
            ("git restore --staged --worktree .", "git-discard-tree"),
            ("git restore .", "git-discard-tree"),
            ("gh release -R o/r create v1", "gh-release"),
            ("gh -R o/r release create v1", "gh-release"),
            ("cargo +stable publish", "publish"),
            ("cargo -q publish", "publish"),
            (
                "git update-ref refs/tags/v1 HEAD && git push origin v1",
                "git-tag",
            ),
            ("git push origin refs/tags/v1", "git-tag"),
            ("git push origin HEAD:refs/tags/v1", "git-tag"),
            ("git push origin --follow-tags", "git-tag"),
            ("git push origin feat/x:main", "git-push-default-branch"),
            (
                "git push origin x --set-upstream main",
                "git-push-default-branch",
            ),
        ] {
            assert_eq!(deny(command).as_deref(), Some(id), "{command}");
        }
        for command in [
            "gh pr merge 12 --squash --auto",
            "git push --force-with-lease origin feat/x",
            "git push -u origin feat/x",
            "git commit -m 'no verify needed'",
            "git commit -m -n",
            "git commit -mnew",
            "git reset --soft HEAD~1",
            "git clean -n",
            "rm -rf target/tmp",
            "git restore --staged .",
            "git checkout feat/x",
            "gh release -R o/r view v1",
            "cargo +stable build",
            "git push origin feat/x",
        ] {
            assert_eq!(deny(command), None, "{command}");
        }
    }

    /// A git push of a ref that names an existing tag is denied (compiled in), as is a tag ref.
    #[test]
    fn a_push_of_an_existing_tag_is_denied() {
        let policy = policy();
        let tags = |name: &str| name == "v1";
        let judged = argv::commands("git push origin v1");
        let found = denial_with(&policy, &[], "main", &judged, &tags).map(|found| found.id);
        assert_eq!(found.as_deref(), Some(TAG_PUSH));
        let other = argv::commands("git push origin feat/x");
        assert_eq!(denial_with(&policy, &[], "main", &other, &tags), None);
        let older = Policy::parse(
            &include_str!("../../../template/harness/policy.toml")
                .replace("id = \"git-tag\"", "id = \"old-tag\"\nagents = [\"none\"]"),
            Path::new("policy.toml"),
        )
        .unwrap();
        let tag_ref = argv::commands("git push origin refs/tags/v2");
        assert!(denial_with(&older, &[], "main", &tag_ref, &tags).is_some());
    }

    /// The `{default_branch}` rules hold for the trusted branch and for `main` and `master`.
    #[test]
    fn the_default_branch_rules_cover_main_and_master() {
        let policy = policy();
        let deny = |command: &str| denial(&policy, &[], "trunk", command).map(|found| found.id);
        for command in [
            "git push origin trunk",
            "git push origin main",
            "git push origin master",
        ] {
            assert_eq!(
                deny(command).as_deref(),
                Some("git-push-default-branch"),
                "{command}"
            );
        }
    }

    /// PR 6 review finding B1: a line nested past the lexer's depth cap, or longer than its
    /// length cap, is refused, not read until the stack overflows. Each form names one of the
    /// lexer's recursive paths: `${...}` in `${...}`, `$(...)` in a double-quoted word in
    /// `$(...)`, `$((...))` in `$((...))`, and a `script` wrapper in a `script` wrapper.
    #[test]
    fn a_line_nested_past_the_caps_is_refused_not_overflowed() {
        let policy = policy();
        let deny = |command: &str| denial(&policy, &[], "main", command).map(|found| found.id);
        let nest = |open: &str, middle: &str, close: &str, depth: usize| {
            format!("{}{middle}{}", open.repeat(depth), close.repeat(depth))
        };
        for depth in [10_000, 100_000] {
            for line in [
                format!("echo {}", nest("${a:-", "x", "}", depth)),
                format!("echo {}", nest("\"$(", "x", ")\"", depth)),
                format!("echo {}", nest("$((", "1", "))", depth)),
                format!("{}ls", "script x ".repeat(depth)),
            ] {
                assert_eq!(deny(&line).as_deref(), Some(DYNAMIC), "{depth}");
            }
        }
        let release = format!(
            "gh release create v1; echo {}",
            nest("${a:-", "x", "}", 100_000)
        );
        assert!(deny(&release).is_some());
        let long = format!("echo {}", "x".repeat(argv::lex::MAX_LINE));
        assert_eq!(deny(&long).as_deref(), Some(DYNAMIC));
        assert_eq!(deny(&format!("echo {}", nest("${a:-", "x", "}", 32))), None);
        assert_eq!(
            deny(&format!("echo {}", nest("\"$(echo ", "x", ")\"", 4))),
            None
        );
    }

    /// PR 6 review finding S1: a script nested past the depth cap by `script` wrappers is
    /// refused, not skipped, before a `find -exec` or a git program option runs.
    #[test]
    fn a_program_option_nested_past_the_depth_cap_is_refused() {
        let policy = policy();
        let deny = |command: &str| denial(&policy, &[], "main", command).map(|found| found.id);
        let deep = "script x ".repeat(9);
        for tail in [
            "find . -exec gh release create v1 \\;",
            "git rebase --exec 'gh release create v1' main",
            "gh release create v1",
        ] {
            let line = format!("{deep}{tail}");
            assert!(deny(&line).is_some(), "{line}");
        }
        assert_eq!(deny(&format!("{}ls", "script x ".repeat(3))), None);
    }

    /// PR 6 review finding S2: a script word that the shell, `xargs` or `find` decides is
    /// refused, not read as literal text.
    #[test]
    fn a_dynamic_script_word_is_refused() {
        let policy = policy();
        let deny = |command: &str| denial(&policy, &[], "main", command).map(|found| found.id);
        for command in [
            "echo 'gh release create v1' | xargs -I{} sh -c {}",
            "echo 'gh release create v1' | xargs sh -c",
            "find . -exec sh -c {} \\;",
            "X='gh release create v1'; bash -c \"$X\"",
            "bash -c \"echo $X\"",
            "echo 'gh release create v1' | xargs -I{} eval {}",
            "find . -exec su -c {} \\;",
            "find . -exec git rebase --exec {} main \\;",
        ] {
            assert_eq!(deny(command).as_deref(), Some(DYNAMIC), "{command}");
        }
        for command in [
            "sh -c 'echo $HOME'",
            "bash -lc 'cargo test'",
            "find . -name x -exec sh -c 'echo found' \\;",
        ] {
            assert_eq!(deny(command), None, "{command}");
        }
    }

    /// PR 6 review finding S4: git's work tree and git folder passed in the environment are
    /// refused, as other git settings in the environment are.
    #[test]
    fn a_git_work_tree_in_the_environment_is_refused() {
        let policy = policy();
        let deny = |command: &str| denial(&policy, &[], "main", command).map(|found| found.id);
        for command in [
            "GIT_WORK_TREE=harness git checkout HEAD -- policy.toml",
            "GIT_DIR=../x/.git git checkout HEAD -- policy.toml",
            "export GIT_WORK_TREE=harness; git checkout HEAD -- policy.toml",
            "env GIT_DIR=x git status",
        ] {
            assert_eq!(deny(command).as_deref(), Some(EXEC_ENV), "{command}");
        }
    }

    /// PR 6 review finding S5: `core.hooksPath` set by any form of `git config` is denied.
    #[test]
    fn any_git_config_form_of_the_hooks_path_is_denied() {
        let policy = policy();
        let deny = |command: &str| denial(&policy, &[], "main", command).map(|found| found.id);
        for command in [
            "git config core.hooksPath /dev/null",
            "git config --local core.hooksPath /dev/null",
            "git config --add core.hooksPath x",
            "git config set core.hooksPath x",
            "git config --file .git/config core.hooksPath x",
            "git config --worktree CORE.HOOKSPATH x",
            "git -C . config core.hooksPath x",
        ] {
            assert_eq!(deny(command).as_deref(), Some("skip-hooks"), "{command}");
        }
        for command in ["git config user.name x", "git config --get core.editor"] {
            assert_ne!(deny(command).as_deref(), Some("skip-hooks"), "{command}");
        }
    }

    /// PR 6 review finding S6: programs that run their arguments as a command or a script are
    /// judged like the other wrappers.
    #[test]
    fn programs_that_run_their_arguments_are_judged() {
        let policy = policy();
        let deny = |command: &str| denial(&policy, &[], "main", command).map(|found| found.id);
        for command in [
            "tmux new -d 'gh release create v1'",
            "tmux new-session -d -s x gh release create v1",
            "tmux split-window -c /tmp 'gh release create v1'",
            "parallel ::: 'gh release create v1'",
            "parallel gh release create ::: v1",
            "flock /tmp/l gh release create v1",
            "flock -w 5 /tmp/l -c 'gh release create v1'",
            "strace -f gh release create v1",
            "strace -o /tmp/t -e trace=open gh release create v1",
            "ltrace -f gh release create v1",
            "sandbox-exec -n x gh release create v1",
            "sandbox-exec -f p.sb gh release create v1",
            "uv run gh release create v1",
            "uv run --with x gh release create v1",
            "uvx gh release create v1",
            "npx -y gh release create v1",
            "npx -p x gh release create v1",
            "npm exec -- gh release create v1",
            "pnpm dlx gh release create v1",
            "bunx gh release create v1",
            "poetry run gh release create v1",
            "bundle exec gh release create v1",
            "screen -dmS x gh release create v1",
            "nix-shell --run 'gh release create v1'",
            "uv -q run gh release create v1",
            "npm --prefix x exec gh release create v1",
            "pnpm --silent exec gh release create v1",
        ] {
            assert_eq!(deny(command).as_deref(), Some("gh-release"), "{command}");
        }
        for command in [
            "echo 'gh release create v1' | parallel",
            "tmux send-keys -t x 'gh release' ' create v1' Enter",
            "tmux new -d \"$CMD\"",
        ] {
            assert_eq!(deny(command).as_deref(), Some(DYNAMIC), "{command}");
        }
        for command in [
            "uv pip install ruff",
            "uv run pytest -q",
            "npx prettier --check .",
            "tmux ls",
            "tmux new -d -s dev 'cargo watch'",
            "parallel gzip ::: a b",
            "flock /tmp/l cargo test",
            "strace -f ls",
        ] {
            assert_eq!(deny(command), None, "{command}");
        }
    }

    /// The command a runner or wrapper runs is judged past any number of options, and a `-c`
    /// of the wrapped program is not read as the wrapper's own.
    #[test]
    fn a_runner_or_wrapper_option_cannot_hide_the_program() {
        let policy = policy();
        let deny = |command: &str| denial(&policy, &[], "main", command).map(|found| found.id);
        let options = "--with a ".repeat(16);
        let release = format!("uv run {options}gh release create v1");
        assert_eq!(deny(&release).as_deref(), Some("gh-release"));
        for command in [
            "flock /tmp/l git -c a=b push --force",
            "script -q /dev/null git -c a=b push --force",
        ] {
            assert_eq!(
                deny(command).as_deref(),
                Some("git-force-push"),
                "{command}"
            );
        }
        assert_eq!(
            deny("flock /tmp/l -c 'git push --force'").as_deref(),
            Some("git-force-push")
        );
        assert_eq!(
            deny("npx eslint a b c d e f g h i j k l m n o p q r s"),
            None
        );
    }

    /// A line whose runners or wrappers fan out is refused within a work budget, in bounded
    /// time, not judged until the hook hangs.
    #[test]
    fn a_line_that_fans_out_is_refused_in_bounded_time() {
        let policy = policy();
        let deny = |command: &str| denial(&policy, &[], "main", command).map(|found| found.id);
        for line in [
            format!("{}gh release create v1", "npx ".repeat(60)),
            format!("{}gh release create v1", "tmux ".repeat(60)),
            format!("{}gh release create v1", "parallel ::: ".repeat(30)),
            format!("{}gh release create v1", "env ".repeat(65_000)),
        ] {
            let start = std::time::Instant::now();
            assert!(deny(&line).is_some(), "{}", &line[..40]);
            let took = start.elapsed();
            assert!(took < std::time::Duration::from_secs(20), "{took:?}");
        }
    }

    /// A Codex argv reaches the same rules as a line: each word stays one word.
    #[test]
    fn an_argv_is_normalized_like_a_line() {
        let policy = policy();
        let deny = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
            let none = |_: &str| false;
            denial_with(&policy, &[], "main", &argv::normalize(&words), &none).map(|found| found.id)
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
