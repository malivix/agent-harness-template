//! The `## Safety` section of `AGENTS.md`, which `xtask pinned` and `xtask hook pinned`
//! print after a compaction.

/// The heading line that opens the section.
const HEADING: &str = "## Safety";

/// The lines under the `## Safety` heading of `agents_md`, up to the next `## ` heading.
///
/// Lines inside a fenced code block, opened by three backticks or three tildes, are never
/// headings. Blank lines at the start and end of the section are left out. The answer is
/// `None` when no `## Safety` heading sits outside a code fence.
#[must_use]
pub fn safety_section(agents_md: &str) -> Option<&str> {
    let mut fence: Option<&str> = None;
    let mut start: Option<usize> = None;
    let mut offset = 0;
    for line in agents_md.split_inclusive('\n') {
        let here = offset;
        offset += line.len();
        let bare = line.trim_end();
        if let Some(open) = fence {
            if bare.trim_start().starts_with(open) {
                fence = None;
            }
            continue;
        }
        if let Some(open) = fence_marker(bare) {
            fence = Some(open);
            continue;
        }
        match start {
            None if bare == HEADING => start = Some(offset),
            Some(from) if bare == "##" || bare.starts_with("## ") => {
                return Some(trim_blank(&agents_md[from..here]));
            }
            _ => {}
        }
    }
    start.map(|from| trim_blank(&agents_md[from..]))
}

/// The marker of a fence line, three backticks or three tildes, or `None`.
fn fence_marker(line: &str) -> Option<&'static str> {
    let text = line.trim_start();
    ["```", "~~~"]
        .into_iter()
        .find(|marker| text.starts_with(marker))
}

fn trim_blank(text: &str) -> &str {
    text.trim_matches(|c| c == '\n' || c == '\r')
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGENTS: &str = "# nexo\n\nIntro.\n\n## Safety\n\n- Rule one.\n- Rule two.\n\n## Commands\n\n- `cargo xtask verify fast`\n";

    #[test]
    fn returns_lines_under_safety() {
        assert_eq!(safety_section(AGENTS), Some("- Rule one.\n- Rule two."));
    }

    #[test]
    fn stops_at_next_heading() {
        let text = "## Safety\n- Only rule.\n### Detail\n- Kept.\n## Next\n- Not kept.\n";
        assert_eq!(
            safety_section(text),
            Some("- Only rule.\n### Detail\n- Kept.")
        );
        assert_eq!(safety_section("## Safety\n- Last.\n"), Some("- Last."));
    }

    #[test]
    fn none_without_section() {
        assert_eq!(safety_section("# nexo\n\n## Commands\n- x\n"), None);
        assert_eq!(safety_section("## Safety rules\n- x\n"), None);
        assert_eq!(safety_section(""), None);
    }

    #[test]
    fn ignores_safety_inside_code_fence() {
        let fenced = "# nexo\n\n```markdown\n## Safety\n- Fake.\n```\n\n## Other\n";
        assert_eq!(safety_section(fenced), None);
        let inner = "## Safety\n- Real.\n~~~text\n## Not a heading\n~~~\n- Also real.\n## End\n";
        assert_eq!(
            safety_section(inner),
            Some("- Real.\n~~~text\n## Not a heading\n~~~\n- Also real.")
        );
    }
}
