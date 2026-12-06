//! A small Markdown reader for the docs checks: line kinds, heading anchors and sentences.
//!
//! It knows only what the checks need. A fenced block opens on a line that starts with three
//! backticks or three tildes and closes on the next fence of the same mark. A table row starts
//! with `|`. A heading starts with one to six `#` and a space. Every other line with text is
//! prose: list items and quotes included.

mod md_kind;
pub use md_kind::MdKind;

mod md_line;
pub use md_line::MdLine;

/// The word that stands for a code span or a link when a sentence is counted. Code or a link
/// counts as one word (WR-01).
const STAND_IN: &str = "CODE";

/// Every line of `text`, with its kind.
#[must_use]
pub fn lines(text: &str) -> Vec<MdLine> {
    scan(text).0
}

/// The line number of a fence that opens and never closes, or `None`. Every line below such
/// a fence reads as code, so the docs checks report it instead of reading nothing.
#[must_use]
pub fn unclosed_fence(text: &str) -> Option<u32> {
    scan(text).1
}

/// The fix line of a fence that never closes.
pub const FENCE_FIX: &str = "close the code fence";

/// Every line of `text` with its kind, and the line of a fence still open at the end.
fn scan(text: &str) -> (Vec<MdLine>, Option<u32>) {
    let mut found = Vec::new();
    let mut fence: Option<(char, usize, u32)> = None;
    for (index, line) in text.lines().enumerate() {
        let number = u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX);
        let trimmed = line.trim_start();
        let mark = fence_mark(trimmed);
        let kind = match (fence, mark) {
            (Some((open, length, _)), Some((close, run, info)))
                if open == close && run >= length && info.is_empty() =>
            {
                fence = None;
                MdKind::Code
            }
            (Some(_), _) => MdKind::Code,
            (None, Some((open, run, _))) => {
                fence = Some((open, run, number));
                MdKind::Code
            }
            (None, None) => kind_of(trimmed),
        };
        found.push(MdLine {
            number,
            kind,
            text: line.to_owned(),
        });
    }
    (found, fence.map(|(_, _, number)| number))
}

/// The mark, the run length and the info string of a fence line: a run of three or more
/// backticks or tildes at the start. A fence closes on a run of the same mark, at least as long
/// as the opener, with no info string.
fn fence_mark(trimmed: &str) -> Option<(char, usize, &str)> {
    let mark = trimmed.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let run = trimmed.chars().take_while(|c| *c == mark).count();
    let info = trimmed.get(run..).unwrap_or_default().trim();
    (run >= 3).then_some((mark, run, info))
}

fn kind_of(trimmed: &str) -> MdKind {
    if trimmed.is_empty() {
        MdKind::Blank
    } else if trimmed.starts_with('|') {
        MdKind::Table
    } else if let Some((level, _)) = heading(trimmed) {
        MdKind::Heading(level)
    } else {
        MdKind::Prose
    }
}

/// The level and the text of a heading line, or `None` for any other line.
#[must_use]
pub fn heading(line: &str) -> Option<(u8, &str)> {
    let trimmed = line.trim_start();
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    let rest = trimmed.get(hashes..)?;
    if !(1..=6).contains(&hashes) || !(rest.is_empty() || rest.starts_with(' ')) {
        return None;
    }
    let level = u8::try_from(hashes).ok()?;
    Some((level, rest.trim().trim_end_matches('#').trim_end()))
}

/// The anchor of every heading of `text` outside code, in the GitHub form: the heading text
/// without Markdown, in lower case, with punctuation dropped and spaces as dashes. A repeated
/// anchor gets `-1`, `-2` and so on.
#[must_use]
pub fn anchors(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in lines(text) {
        let MdKind::Heading(_) = line.kind else {
            continue;
        };
        let Some((_, title)) = heading(&line.text) else {
            continue;
        };
        let base = anchor_of(title);
        let mut anchor = base.clone();
        let mut count = 0_u32;
        while found.contains(&anchor) {
            count = count.saturating_add(1);
            anchor = format!("{base}-{count}");
        }
        found.push(anchor);
    }
    found
}

/// The GitHub anchor of one heading text.
#[must_use]
pub fn anchor_of(title: &str) -> String {
    let plain = replace_links(&replace_code_spans(title, None), None).0;
    plain
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            _ if c.is_alphanumeric() => Some(c),
            _ => None,
        })
        .collect()
}

/// The contents of each code span of `text`, in order.
#[must_use]
pub fn code_spans(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    walk_code_spans(text, |piece| {
        if let Piece::Span(content) = piece {
            found.push(content.to_owned());
        }
    });
    found
}

/// `text` with each code span replaced by `stand_in`, or by its content when `None`.
#[must_use]
fn replace_code_spans(text: &str, stand_in: Option<&str>) -> String {
    let mut out = String::new();
    walk_code_spans(text, |piece| match piece {
        Piece::Text(plain) => out.push_str(plain),
        Piece::Span(content) => out.push_str(stand_in.unwrap_or(content)),
    });
    out
}

enum Piece<'a> {
    Text(&'a str),
    Span(&'a str),
}

/// Splits `text` into plain text and code spans. A run of backticks opens a span that the next
/// run of the same length closes. An unclosed run is plain text.
fn walk_code_spans<'a>(text: &'a str, mut visit: impl FnMut(Piece<'a>)) {
    let mut rest = text;
    while let Some(start) = rest.find('`') {
        let after_open = rest.get(start..).unwrap_or_default();
        let ticks = after_open.chars().take_while(|c| *c == '`').count();
        let body = after_open.get(ticks..).unwrap_or_default();
        let Some(end) = closing_run(body, ticks) else {
            visit(Piece::Text(
                rest.get(..start.saturating_add(ticks)).unwrap_or_default(),
            ));
            rest = body;
            continue;
        };
        visit(Piece::Text(rest.get(..start).unwrap_or_default()));
        visit(Piece::Span(body.get(..end).unwrap_or_default()));
        rest = body.get(end.saturating_add(ticks)..).unwrap_or_default();
    }
    visit(Piece::Text(rest));
}

/// The byte offset in `body` of the first run of exactly `ticks` backticks.
fn closing_run(body: &str, ticks: usize) -> Option<usize> {
    let bytes = body.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes.get(index) == Some(&b'`') {
            let run = bytes
                .get(index..)
                .unwrap_or_default()
                .iter()
                .take_while(|b| **b == b'`')
                .count();
            if run == ticks {
                return Some(index);
            }
            index = index.saturating_add(run);
        } else {
            index = index.saturating_add(1);
        }
    }
    None
}

/// The target of each inline link and image of `text`, outside code spans.
#[must_use]
pub fn link_targets(text: &str) -> Vec<String> {
    replace_links(&replace_code_spans(text, Some(STAND_IN)), None).1
}

/// `text` with each inline link `[label](target)` replaced by `stand_in`, or by its label when
/// `None`, and the list of targets.
fn replace_links(text: &str, stand_in: Option<&str>) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut targets = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let Some((label, target, used)) = link_at(rest.get(open..).unwrap_or_default()) else {
            out.push_str(rest.get(..=open).unwrap_or_default());
            rest = rest.get(open.saturating_add(1)..).unwrap_or_default();
            continue;
        };
        let before = rest.get(..open).unwrap_or_default();
        out.push_str(before.strip_suffix('!').unwrap_or(before));
        out.push_str(stand_in.unwrap_or(label));
        targets.push(target.to_owned());
        rest = rest.get(open.saturating_add(used)..).unwrap_or_default();
    }
    out.push_str(rest);
    (out, targets)
}

/// Reads `[label](target)` at the start of `text`: the label, the target and the bytes used.
fn link_at(text: &str) -> Option<(&str, &str, usize)> {
    let mut depth = 0_u32;
    let mut close = None;
    for (index, c) in text.char_indices() {
        match c {
            '[' => depth = depth.saturating_add(1),
            ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    close = Some(index);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    let after = text.get(close.saturating_add(1)..)?;
    let inner = after.strip_prefix('(')?;
    let mut parens = 1_u32;
    let end = inner.char_indices().find_map(|(index, c)| {
        match c {
            '(' => parens = parens.saturating_add(1),
            ')' => parens = parens.saturating_sub(1),
            _ => {}
        }
        (parens == 0).then_some(index)
    })?;
    let body = inner.get(..end)?.trim_start();
    let target = match body.strip_prefix('<') {
        Some(angled) => angled.split_once('>').map_or(angled, |(target, _)| target),
        None => body.split_whitespace().next().unwrap_or_default(),
    };
    let label = text.get(1..close)?;
    Some((label, target, close.saturating_add(end).saturating_add(3)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_a_fence_that_never_closes() {
        assert_eq!(unclosed_fence("# A\n\n```rust\nx\n"), Some(3));
        assert_eq!(unclosed_fence("```\nx\n```\n"), None);
        assert_eq!(unclosed_fence("````\nx\n```\n"), Some(1));
    }

    #[test]
    fn splits_headings_code_tables() {
        let text = "# Title\n\nSome text.\n```text\n# not a heading\n| not a table |\n```\n\
                    | a | b |\n## Two ##\n~~~\n```\n~~~\n- item\n";
        let kinds: Vec<MdKind> = lines(text).iter().map(|line| line.kind).collect();
        assert_eq!(
            kinds,
            [
                MdKind::Heading(1),
                MdKind::Blank,
                MdKind::Prose,
                MdKind::Code,
                MdKind::Code,
                MdKind::Code,
                MdKind::Code,
                MdKind::Table,
                MdKind::Heading(2),
                MdKind::Code,
                MdKind::Code,
                MdKind::Code,
                MdKind::Prose,
            ]
        );
        assert_eq!(lines(text)[2].number, 3);
        assert_eq!(heading("## Two ##"), Some((2, "Two")));
        assert_eq!(heading("#hashtag"), None);
    }

    #[test]
    fn anchor_of_heading_with_punctuation() {
        let text = "### HAR-05 Only the owner accepts\n## 8.5 Harness checks\n\
                    ### STD-04 A checked number lives in quality-measures.md\n\
                    ## `check:x` and [a link](y.md), too!\n## Again\n## Again\n";
        assert_eq!(
            anchors(text),
            [
                "har-05-only-the-owner-accepts",
                "85-harness-checks",
                "std-04-a-checked-number-lives-in-quality-measuresmd",
                "checkx-and-a-link-too",
                "again",
                "again-1",
            ]
        );
    }

    #[test]
    fn fence_closes_only_on_a_long_enough_bare_run() {
        let text = "````markdown\n```\n```rust\n# inside\n````\n# Out\n~~~~\n~~~\n~~~~~\nText\n";
        let kinds: Vec<MdKind> = lines(text).iter().map(|line| line.kind).collect();
        assert_eq!(
            kinds,
            [
                MdKind::Code,
                MdKind::Code,
                MdKind::Code,
                MdKind::Code,
                MdKind::Code,
                MdKind::Heading(1),
                MdKind::Code,
                MdKind::Code,
                MdKind::Code,
                MdKind::Prose,
            ]
        );
    }

    #[test]
    fn angle_targets_keep_their_spaces() {
        assert_eq!(
            link_targets("[a](<docs/Release Steps.md> \"t\") [b](c.md)"),
            ["docs/Release Steps.md", "c.md"]
        );
    }

    #[test]
    fn link_targets_skip_code_spans() {
        assert_eq!(
            link_targets("[a](x.md#top \"t\") `[b](no.md)` ![c](img.png)"),
            ["x.md#top", "img.png"]
        );
        assert_eq!(code_spans("a ``b ` c`` d `e`"), ["b ` c", "e"]);
    }
}
