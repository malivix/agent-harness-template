//! The message rules of one commit (QM-91, GIT-01, GIT-02).
//!
//! [`check`] reads a message and nothing else, so `commits` calls it for each branch commit
//! and `commit-msg` calls it for the message file. It checks:
//!
//! - the header form `type(scope)!: summary` or `type: summary`, a type from `[commits] types`, a
//!   summary that starts in lower case and ends with no period, and a blank line 2;
//! - the header length, at most `[commits] max_header` characters;
//! - the value of each trailer in `[commits] checked_trailers`: at least `[commits] trailer_min_words` words
//!   and not only blocklist words;
//! - a line that starts with a checked trailer key outside the last paragraph, where git
//!   reads no trailer.
//!
//! It does not check the scope against the crate names, because it has no workspace. It does
//! not check which diffs need a trailer: `test-integrity` does for `Test-change:`, and review
//! does for `No-test:` (GIT-02).
//!
//! Two values are exempt from the word floor:
//!
//! - an `Api-change:` value that names COMPAT-01 surface IDs, as in `Api-change: envelope`;
//! - a `Design:` value that is `ADR NNNN` or a plan or decision path. `Design: none, <reason>`
//!   keeps the floor. The `Design:` trailer is a Proposed row of GIT-02 and QM-91 that the owner
//!   has not approved. It is built so the commits that carry it do not fail.

use std::path::Path;

use crate::config::project::Commits;
use crate::record::Finding;
use crate::trailers;

/// The measure of a header finding, which gates.
pub const QM: &str = "QM-91";
/// The measure of a trailer finding, a report row (owner decision 2026-12-02).
pub const QM_TRAILERS: &str = "QM-91.trailers";
/// The fix line of a header with the wrong form.
pub const FIX_FORM: &str = "write the header as type(scope): summary";
/// The fix line of a header over the header limit.
pub const FIX_LENGTH: &str = "shorten the header to 72 characters";
/// The fix line of a trailer with too few words.
pub const FIX_SHORT: &str = "give the trailer at least 8 words";
/// The fix line of a trailer made only of blocklist words.
pub const FIX_BLOCKLIST: &str = "say the real reason in the trailer";
/// The fix line of a GIT-02 trailer line outside the last paragraph (plan 3 decision log).
pub const FIX_STRAY: &str = "move the trailer into the last paragraph with the other trailers, with no blank line \
     between them";
/// The fix line of a message with text on line 2.
pub const FIX_BLANK: &str = "leave line 2 of the message blank";
/// The fix line of a header whose scope is empty or has a character outside the allowed set.
pub const FIX_SCOPE: &str = "use a lower-case scope: a-z, 0-9, -, _ or .";

// The longest header, the types, the checked trailers, the COMPAT-01 surfaces and the
// design folders are `[commits]` of `harness/project.toml` (`Commits`); the defaults are
// nexo's: 72, the 11 GIT-01 types, the 7 GIT-02 trailers, the 12 COMPAT-01 surfaces and
// `docs/plans/`, `docs/decisions/`.

/// The first line of `message`.
fn header_of(message: &str) -> &str {
    message.lines().next().unwrap_or("")
}

/// The commit type of the header, when the header has the form of GIT-01 with a known type.
#[must_use]
pub fn commit_type(message: &str) -> Option<&str> {
    commit_type_with(message, &Commits::default())
}

/// [`commit_type`] with the types of `policy`.
#[must_use]
pub fn commit_type_with<'a>(message: &'a str, policy: &Commits) -> Option<&'a str> {
    form(header_of(message), policy).ok()
}

/// The reason of a header that is not in the form of GIT-01 or has an unknown type.
const SHAPE: &str = "is not in the form type(scope): summary";

/// The reason of a header with a known type and an empty scope or one with a character other
/// than a-z, 0-9, `-`, `_` and `.`.
const BAD_SCOPE: &str =
    "has a scope that is empty or has a character other than a-z, 0-9, -, _ or .";

/// The type of `header`, or the reason its form is wrong.
fn form<'a>(header: &'a str, policy: &Commits) -> Result<&'a str, &'static str> {
    let (head, summary) = header.split_once(": ").ok_or(SHAPE)?;
    let head = head.strip_suffix('!').unwrap_or(head);
    let (kind, scope) = match head.split_once('(') {
        Some((kind, rest)) => (kind, Some(rest.strip_suffix(')').ok_or(SHAPE)?)),
        None => (head, None),
    };
    let scope_ok = scope.is_none_or(|text| {
        !text.is_empty()
            && text.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.')
            })
    });
    if !policy.types.iter().any(|known| known == kind) {
        return Err(SHAPE);
    }
    if !scope_ok {
        return Err(BAD_SCOPE);
    }
    let first = summary.chars().next().ok_or(SHAPE)?;
    if first.is_whitespace() {
        return Err(SHAPE);
    }
    if first.is_uppercase() {
        return Err("has a summary that starts in upper case; start it in lower case");
    }
    if summary.ends_with('.') {
        return Err("has a summary that ends with a period; drop the period");
    }
    if summary != summary.trim_end() {
        return Err("has trailing white space; remove it");
    }
    Ok(kind)
}

/// The findings of the message rules for `message`. The path of each finding is empty.
#[must_use]
pub fn check(message: &str) -> Vec<Finding> {
    check_with(message, &Commits::default())
}

/// [`check`] with the policy of `[commits]` in `harness/project.toml`.
#[must_use]
pub fn check_with(message: &str, policy: &Commits) -> Vec<Finding> {
    let mut found = Vec::new();
    let header = header_of(message);
    if let Err(reason) = form(header, policy) {
        let fix = match reason {
            SHAPE => format!("{FIX_FORM}; types: {}", policy.types.join(", ")),
            BAD_SCOPE => FIX_SCOPE.to_owned(),
            _ => FIX_FORM.to_owned(),
        };
        found.push(finding(format!("the header `{header}` {reason}"), &fix));
    }
    let length = header.chars().count();
    let max = policy.max_header;
    if length > max {
        found.push(finding(
            format!("the header has {length} characters, over the limit of {max}"),
            &format!("shorten the header to {max} characters"),
        ));
    }
    if message
        .lines()
        .nth(1)
        .is_some_and(|line| !line.trim().is_empty())
    {
        found.push(finding(
            "line 2 of the message is not blank".to_owned(),
            FIX_BLANK,
        ));
    }
    for key in &policy.checked_trailers {
        for value in trailers::find(message, key) {
            found.extend(check_value(key, &value, policy));
        }
    }
    let checked: Vec<&str> = policy.checked_trailers.iter().map(String::as_str).collect();
    for line in trailers::stray_lines(message, &checked) {
        let key = line.split_once(':').map_or(line, |(key, _)| key);
        found.push(trailer_finding(
            format!("the {key}: line sits outside the trailer block, so git reads no trailer"),
            FIX_STRAY,
        ));
    }
    found
}

/// The finding of one trailer value, if any.
fn check_value(key: &str, value: &str, policy: &Commits) -> Option<Finding> {
    if exempt(key, value, policy) {
        return None;
    }
    let min_words = policy.trailer_min_words;
    if trailers::meets_rules_with(value, min_words, &policy.trailer_blocklist) {
        return None;
    }
    let words = trailers::word_count(value);
    if words > 0 && trailers::only_blocklist_with(value, &policy.trailer_blocklist) {
        return Some(trailer_finding(
            format!("the {key}: value `{value}` is made of blocklist words"),
            FIX_BLOCKLIST,
        ));
    }
    (words < min_words).then(|| {
        trailer_finding(
            format!("the {key}: value has {words} words, under the floor of {min_words}"),
            &format!("give the trailer at least {min_words} words"),
        )
    })
}

/// True when `value` of `key` is exempt from the word floor.
fn exempt(key: &str, value: &str, policy: &Commits) -> bool {
    if key.eq_ignore_ascii_case("Api-change") {
        return names_surfaces(value, &policy.api_surfaces);
    }
    key.eq_ignore_ascii_case("Design") && names_design_record(value, &policy.design_folders)
}

/// True when `value` is a list of COMPAT-01 surface IDs split by commas or spaces.
fn names_surfaces(value: &str, surfaces: &[String]) -> bool {
    let mut ids = value
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|id| !id.is_empty())
        .peekable();
    ids.peek().is_some() && ids.all(|id| surfaces.iter().any(|surface| surface == id))
}

/// True when `value` is `ADR NNNN` or one path under `[commits] design_folders` that ends in `.md`.
fn names_design_record(value: &str, folders: &[String]) -> bool {
    if let Some(number) = value.strip_prefix("ADR ") {
        return number.len() == 4 && number.chars().all(|c| c.is_ascii_digit());
    }
    folders
        .iter()
        .any(|folder| value.starts_with(folder.as_str()))
        && Path::new(value)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        && !value.contains(char::is_whitespace)
}

/// A trailer finding: the same fields as [`finding`], on [`QM_TRAILERS`].
fn trailer_finding(message: String, fix: &str) -> Finding {
    Finding {
        qm: QM_TRAILERS.to_owned(),
        ..finding(message, fix)
    }
}

fn finding(message: String, fix: &str) -> Finding {
    Finding {
        qm: QM.to_owned(),
        path: None,
        line: None,
        value: None,
        limit: None,
        message,
        fix: fix.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Git strips trailing white space when it commits, so these tests read the message
    /// directly, as `commit-msg` does before git cleans it.
    fn header_finding(message: &str) -> Finding {
        let found = check(message);
        assert_eq!(found.len(), 1, "{found:?}");
        found[0].clone()
    }

    #[test]
    fn rejects_text_on_line_two() {
        let found = header_finding("feat(x): add y\nmore text\n");
        assert_eq!(found.fix, "leave line 2 of the message blank");
    }

    #[test]
    fn mixed_api_change_value_keeps_the_floor() {
        let found = header_finding("feat(x): add y\n\nWhy.\n\nApi-change: envelope and more\n");
        assert_eq!(found.fix, "give the trailer at least 8 words");
        assert_eq!(
            check("feat(x): add y\n\nWhy.\n\nApi-change: envelope, cli\n"),
            []
        );
    }

    #[test]
    fn trailer_key_in_the_body_is_a_finding() {
        let found = header_finding(
            "feat(x): add y\n\nFails-first: cargo test --locked printed one failing line \
             here\n\nCo-Authored-By: A <a@example.com>\n",
        );
        assert_eq!(found.fix, FIX_STRAY);
        assert!(found.message.contains("Fails-first:"), "{}", found.message);
        assert_eq!(
            check("feat(x): add y\n\nThe Fails-first: rule is old.\n"),
            []
        );
    }

    #[test]
    fn trailer_key_in_a_rejected_last_paragraph_is_a_finding() {
        let found = header_finding(
            "feat(x): add y\n\nWhy.\n\nThis line is no trailer.\nNo-test: a pure rename that no \
             test can tell apart\n",
        );
        assert_eq!(found.fix, FIX_STRAY);
        assert!(found.message.contains("No-test:"), "{}", found.message);
    }

    #[test]
    fn rejects_trailing_space() {
        let found = header_finding("feat(x): add y \n");
        assert_eq!(found.fix, "write the header as type(scope): summary");
        assert!(found.message.contains("trailing white space"));
    }

    #[test]
    fn rejects_trailing_tab() {
        let found = header_finding("feat(x): add y\t\n");
        assert_eq!(found.fix, "write the header as type(scope): summary");
        assert!(found.message.contains("trailing white space"));
    }

    #[test]
    fn unknown_type_lists_the_types() {
        let found = header_finding("feature: add y\n");
        assert_eq!(
            found.fix,
            "write the header as type(scope): summary; types: feat, fix, chore, docs, refactor, \
             test, perf, ci, build, style, revert"
        );
    }

    /// Review of PR 284: a bad scope names the scope rule, not the types, and an unknown type
    /// with a good scope still lists the types.
    #[test]
    fn bad_scope_names_the_scope_rule() {
        for header in [
            "feat(Bad): add y\n",
            "feat(): add y\n",
            "feat(a b): add y\n",
        ] {
            let found = header_finding(header);
            assert_eq!(found.fix, FIX_SCOPE, "{header}");
            assert!(found.message.contains("has a scope"), "{}", found.message);
            assert!(!found.fix.contains("types:"), "{}", found.fix);
        }
        let found = header_finding("feature(x): add y\n");
        assert!(found.fix.contains("types: feat, fix"), "{}", found.fix);
        assert!(!found.message.contains("has a scope"), "{}", found.message);
    }
}
