//! The `Cause` type of the `evidence` module, in its own file (CODE-13).

use std::path::PathBuf;

/// The most characters of a reason. A run has room for a few of them.
const REASON: usize = 300;

/// The most characters of the expected or the actual value.
const VALUE: usize = 120;

/// Where and why a test failed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cause {
    /// The file, relative to the repository when it is in it.
    pub path: Option<PathBuf>,
    /// The line, from 1.
    pub line: Option<u32>,
    /// The reason on one line. Empty when the output does not say it.
    pub reason: String,
}

impl Cause {
    /// A reason without a place.
    pub(crate) fn new(reason: &str) -> Self {
        Self {
            reason: one_line(reason),
            ..Self::default()
        }
    }

    /// At `place`.
    pub(super) fn at(mut self, place: Option<(PathBuf, u32)>) -> Self {
        if let Some((path, line)) = place {
            self.path = Some(path);
            self.line = Some(line);
        }
        self
    }
}

/// `text` on one line, cut when it is long.
fn one_line(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    // Two spaces in a value can be what is wrong, so only a line break becomes a space.
    let text = if text.contains(['\n', '\t', '\r']) {
        words.join(" ")
    } else {
        text.trim().to_owned()
    };
    cut(&text, REASON)
}

/// The first `most` characters of `text`.
pub(super) fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_owned(),
    }
}

/// Two values, each short enough to stand beside the other. Long ones start shortly before their
/// first difference.
pub(super) fn values(one: &str, other: &str) -> (String, String) {
    let is_long = |text: &str| text.chars().count() > VALUE;
    if !is_long(one) && !is_long(other) {
        return (one.to_owned(), other.to_owned());
    }
    let same = one.chars().zip(other.chars());
    let same = same.take_while(|(own, its)| own == its).count();
    let from = same.saturating_sub(VALUE / 4);
    let part = |text: &str| {
        let rest: String = text.chars().skip(from).collect();
        let start = if from > 0 { "..." } else { "" };
        format!("{start}{}", cut(&rest, VALUE))
    };
    (part(one), part(other))
}
