//! Makes one harmless line of a text that a tool or a file name brought.

/// The most characters of a line that the harness did not write alone.
const LINE: usize = 400;

/// One full fact may use four UTF-8 bytes per character.
pub(super) const FACT_BYTES: usize = LINE * char::MAX.len_utf8();

/// Avoid moving a marker by shortening or sanitising the text before it.
pub(crate) fn fits_source(line: &str) -> bool {
    line.chars().count() <= LINE && line.split('\t').all(|part| plain(part) == part)
}

/// The same for one line of many, in a run that is cut.
const BRIEF: usize = 120;

/// `text` on one line: no command for a terminal, no line break, no other control character. A line
/// break in a file name could start a line that a CI worker runs as a command.
pub(crate) fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.trim_end().chars().peekable();
    while let Some(char) = rest.next() {
        match char {
            '\u{1b}' => skip_command(&mut rest),
            '\r' if rest.peek() == Some(&'\n') => {}
            '\n' | '\r' | '\t' | '\u{2028}' | '\u{2029}' => out.push(' '),
            char if char.is_control() || turns_around(char) => out.push('?'),
            char => out.push(char),
        }
    }
    out
}

/// Skips the rest of a command for a terminal, whose escape character is read.
fn skip_command(rest: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    match rest.next() {
        // A colour, or a place of the cursor. It ends at its first letter.
        Some('[') => while rest.next().is_some_and(|own| !('@'..='~').contains(&own)) {},
        // A link or a title. It ends with a bell or with an escape and a backslash.
        Some(']' | 'P' | 'X' | '^' | '_') => {
            while let Some(own) = rest.next() {
                if own == '\u{7}' || (own == '\u{1b}' && rest.next_if_eq(&'\\').is_some()) {
                    break;
                }
            }
        }
        // A character set.
        Some(' '..='/') => while rest.next().is_some_and(|own| (' '..='/').contains(&own)) {},
        _ => {}
    }
}

/// True for a mark that lets a text look other than it is, such as a file name that seems to end
/// with another suffix.
fn turns_around(char: char) -> bool {
    matches!(char, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// [`plain`], and cut when it is very long. The cut says how much is missing.
pub(super) fn short(text: &str) -> String {
    cut(text, LINE)
}

/// [`short`] for a run that is cut.
pub(super) fn brief(text: &str) -> String {
    cut(text, BRIEF)
}

fn cut(text: &str, most: usize) -> String {
    let is_long = |line: &str| line.chars().count() > most;
    let mut text = plain(text);
    if is_long(&text) {
        // A cut can leave so much of a token that nobody knows its form any more.
        text = crate::checks::secrets::hidden(&text);
    }
    if !is_long(&text) {
        return text;
    }
    let count = text.chars().count();
    let start: String = text.chars().take(most).collect();
    format!("{start} ... ({} more characters)", count - most)
}

/// A name that stands alone on its line. A CI worker ignores the spaces before a command.
pub(super) fn name(text: &str) -> String {
    let text = short(text);
    if text.trim_start().starts_with("::") || text.trim_start().starts_with("##[") {
        format!("`{text}`")
    } else {
        text
    }
}
