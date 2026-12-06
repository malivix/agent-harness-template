//! Commit message trailers, in the form `git interpret-trailers` reads.
//!
//! A trailer is a `Key: value` line in the last paragraph of a message. That paragraph counts
//! only when it is not the header paragraph and every line in it is a trailer or a
//! continuation line, which starts with a space or a tab. So a `Key:` line in the body above is
//! never a trailer. Keys compare without case, as git compares them.
//!
//! This is stricter than git. `git interpret-trailers` also accepts a last paragraph where a
//! quarter of the lines are trailers and one is git-generated, such as `Signed-off-by:`. Here
//! one line that is neither a trailer nor a continuation makes the paragraph no trailer block.

/// Values that say nothing on their own (GIT-02, QM-91).
pub const BLOCKLIST: &[&str] = &["cleanup", "fix", "update", "tidy"];

/// The fewest words a trailer value has (QM-91).
pub const MIN_WORDS: usize = 8;

/// The values of every `key:` trailer in `message`, in order.
#[must_use]
pub fn find(message: &str, key: &str) -> Vec<String> {
    let paragraphs: Vec<Vec<&str>> = paragraphs(message);
    let Some((last, earlier)) = paragraphs.split_last() else {
        return Vec::new();
    };
    if earlier.is_empty() {
        return Vec::new();
    }
    let Some(trailers) = parse_block(last) else {
        return Vec::new();
    };
    trailers
        .into_iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case(key))
        .map(|(_, value)| value)
        .collect()
}

/// The lines of `message` outside its trailer block that start with one of `keys` and a
/// colon, without regard to case: any paragraph but the last, and the last one too when
/// it is no trailer block. git reads no trailer there, so such a line misleads.
#[must_use]
pub fn stray_lines<'a>(message: &'a str, keys: &[&str]) -> Vec<&'a str> {
    let paragraphs = paragraphs(message);
    let Some((last, earlier)) = paragraphs.split_last() else {
        return Vec::new();
    };
    let rejected = (!earlier.is_empty() && parse_block(last).is_none()).then_some(last);
    earlier
        .iter()
        .chain(rejected)
        .flatten()
        .copied()
        .filter(|line| {
            line.split_once(':')
                .is_some_and(|(key, _)| keys.iter().any(|wanted| wanted.eq_ignore_ascii_case(key)))
        })
        .collect()
}

/// The number of words in `value`, split on white space.
#[must_use]
pub fn word_count(value: &str) -> usize {
    value.split_whitespace().count()
}

/// True when `value` has at least [`MIN_WORDS`] words and is not made only of [`BLOCKLIST`]
/// words.
#[must_use]
pub fn meets_rules(value: &str) -> bool {
    meets_rules_with(value, MIN_WORDS, BLOCKLIST)
}

/// [`meets_rules`] with the floor `min_words` and the words of `blocklist`, as
/// `[commits]` of `harness/project.toml` gives them.
#[must_use]
pub fn meets_rules_with<S: AsRef<str>>(value: &str, min_words: usize, blocklist: &[S]) -> bool {
    word_count(value) >= min_words && !only_blocklist_with(value, blocklist)
}

/// True when every word of `value` is a [`BLOCKLIST`] word, ignoring case and punctuation.
///
/// GIT-02 says "a value made of a blocklist word fails". A value that only has a blocklist
/// word among others, such as `fix the expected value`, says more and passes.
#[must_use]
pub fn only_blocklist(value: &str) -> bool {
    only_blocklist_with(value, BLOCKLIST)
}

/// [`only_blocklist`] with the words of `blocklist`.
#[must_use]
pub fn only_blocklist_with<S: AsRef<str>>(value: &str, blocklist: &[S]) -> bool {
    value.split_whitespace().all(|word| {
        let bare = word
            .trim_matches(|c: char| c.is_ascii_punctuation())
            .to_ascii_lowercase();
        blocklist.iter().any(|item| item.as_ref() == bare)
    })
}

/// The paragraphs of `message`, each a list of lines. A blank line ends a paragraph. Comment
/// lines, which start with `#`, are dropped, as `git commit` drops them.
fn paragraphs(message: &str) -> Vec<Vec<&str>> {
    let mut found: Vec<Vec<&str>> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in message.lines() {
        if line.starts_with('#') {
            continue;
        }
        if line.trim().is_empty() {
            if !current.is_empty() {
                found.push(std::mem::take(&mut current));
            }
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        found.push(current);
    }
    found
}

/// The `(key, value)` pairs of a trailer block, or `None` when a line is neither a trailer nor
/// a continuation.
fn parse_block(lines: &[&str]) -> Option<Vec<(String, String)>> {
    let mut trailers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if line.starts_with([' ', '\t']) {
            let (_, value) = trailers.last_mut()?;
            value.push(' ');
            value.push_str(line.trim());
            continue;
        }
        let (key, value) = line.split_once(':')?;
        let valid = !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !valid {
            return None;
        }
        trailers.push((key.to_owned(), value.trim().to_owned()));
    }
    Some(trailers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_trailer_in_last_paragraph() {
        let message = "feat(x): add y\n\nWhy y is needed.\n\n\
            Test-change: the old test asserted a value the new spec drops on purpose\n\
            Co-Authored-By: A <a@example.invalid>\n";
        assert_eq!(
            find(message, "Test-change"),
            ["the old test asserted a value the new spec drops on purpose"]
        );
        assert_eq!(
            find(message, "test-change"),
            find(message, "Test-change"),
            "keys compare without case"
        );
        let folded = "feat(x): add y\n\nTest-change: one two three\n  four five\n";
        assert_eq!(find(folded, "Test-change"), ["one two three four five"]);
    }

    #[test]
    fn ignores_trailer_text_in_body() {
        let body = "feat(x): add y\n\n\
            Test-change: this line sits in the body, not the trailer block\n\
            and the paragraph goes on in prose.\n\n\
            Co-Authored-By: A <a@example.invalid>\n";
        assert_eq!(find(body, "Test-change"), Vec::<String>::new());
        assert_eq!(
            find("fix: the header alone is no trailer\n", "fix"),
            Vec::<String>::new()
        );
        assert_eq!(find("", "Test-change"), Vec::<String>::new());
    }

    #[test]
    fn counts_words() {
        assert_eq!(word_count("one two  three\tfour\n five"), 5);
        assert_eq!(word_count("   "), 0);
        assert!(meets_rules(
            "the old test checked a value the spec no longer has"
        ));
        assert!(!meets_rules("seven words are not quite enough here"));
        assert!(meets_rules("exactly eight words make a value long enough"));
        assert_eq!(
            word_count("exactly eight words make a value long enough"),
            MIN_WORDS
        );
        assert!(!meets_rules("Cleanup."));
        assert!(!meets_rules(
            "fix, fix, cleanup, update, tidy, fix, fix, fix."
        ));
        assert!(meets_rules(
            "fix the expected value because the old one came from a wrong spec"
        ));
    }
}
