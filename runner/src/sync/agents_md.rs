//! The managed section of `AGENTS.md` and the import on the first line of `CLAUDE.md`.

use super::{AGENTS_TEMPLATE, Inputs, Output, fill, replace_block};
use crate::exit::HarnessError;
use crate::markdown::{self, MdKind};

/// The start marker of the `AGENTS.md` managed section.
pub const START: &str = "<!-- harness:managed:start -->";
/// The end marker of the `AGENTS.md` managed section.
pub const END: &str = "<!-- harness:managed:end -->";

/// `AGENTS.md` (when the template text is installed) and `CLAUDE.md` (when Claude is one of
/// the agents).
///
/// # Errors
///
/// Returns [`HarnessError::Config`] for a placeholder the project file lacks.
pub fn render(inputs: &Inputs<'_>) -> Result<Vec<Output>, HarnessError> {
    let mut out = Vec::new();
    let root_map = inputs.project.agents.root_map.clone();
    if let Some(template) = inputs.current(AGENTS_TEMPLATE)? {
        let filled = fill(&template, inputs.raw, &inputs.project.project.runner)?;
        // A new map gets the whole template; an existing one keeps all but the block.
        let text = match (managed(&filled), inputs.current(&root_map)?) {
            (Some(block), Some(current)) if marker(&current, START).is_some() => {
                let from = marker(&current, START).unwrap_or_default();
                let (head, tail) = current.split_at(from);
                format!("{head}{}", replace_block(Some(tail), block, START, END))
            }
            (Some(block), Some(current)) if !current.trim().is_empty() => {
                after_title(&current, block)
            }
            _ => filled,
        };
        out.push(Output {
            path: root_map,
            text,
            whole: false,
        });
    }
    if inputs.has_agent("claude") {
        let path = inputs.project.agents.claude_file.clone();
        let import = &inputs.project.agents.claude_import;
        let text = match inputs.current(&path)? {
            Some(current) => with_import(&current, import),
            None => format!("{import}\n"),
        };
        out.push(Output {
            path,
            text,
            whole: false,
        });
    }
    Ok(out)
}

/// Where the first line outside code that starts with `mark` begins.
pub(crate) fn marker(text: &str, mark: &str) -> Option<usize> {
    let mut offset = 0;
    for (line, read) in text.split_inclusive('\n').zip(markdown::lines(text)) {
        if read.kind != MdKind::Code && line.starts_with(mark) {
            return Some(offset);
        }
        offset += line.len();
    }
    None
}

/// `current`, a Claude file, with `import` as its first line. All other text stays; an import on
/// a later line, outside code, moves up.
fn with_import(current: &str, import: &str) -> String {
    let body = current.strip_prefix('\u{feff}').unwrap_or(current);
    if body.lines().next().map(str::trim_end) == Some(import) {
        return body.to_owned();
    }
    let rest: String = body
        .split_inclusive('\n')
        .zip(markdown::lines(body))
        .filter(|(line, read)| read.kind == MdKind::Code || line.trim_end() != import)
        .map(|(line, _)| line)
        .collect();
    match rest.trim_start_matches(['\n', '\r']) {
        "" => format!("{import}\n"),
        rest => format!("{import}\n\n{rest}"),
    }
}

/// `current`, a map with no managed markers, with `block` placed after its title (ruling
/// R-17): after the first `# ` heading line outside a code fence and the blank line that follows it. A map with no
/// title gets the block at the end, so line 1 is never a marker; `agents-md` then reports the
/// missing title.
fn after_title(current: &str, block: &str) -> String {
    let mut offset = 0;
    let mut title_end = None;
    for (line, read) in current.split_inclusive('\n').zip(markdown::lines(current)) {
        offset += line.len();
        if read.kind == MdKind::Heading(1) {
            title_end = Some(offset);
            break;
        }
    }
    let Some(end) = title_end else {
        let mut text = current.to_owned();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push('\n');
        text.push_str(block);
        return text;
    };
    let (head, rest) = current.split_at(end);
    let head = if head.ends_with('\n') {
        head.to_owned()
    } else {
        format!("{head}\n")
    };
    let rest = rest.trim_start_matches('\n');
    if rest.is_empty() {
        format!("{head}\n{block}")
    } else {
        format!("{head}\n{block}\n{rest}")
    }
}

/// The managed block of `text`, markers and the end marker's line break included.
pub(crate) fn managed(text: &str) -> Option<&str> {
    let begin = text.find(START)?;
    let end = text.get(begin..)?.find(END)? + begin + END.len();
    let end = if text.get(end..end + 1) == Some("\n") {
        end + 1
    } else {
        end
    };
    text.get(begin..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: &str = "<!-- harness:managed:start -->\n## Safety\n<!-- harness:managed:end -->\n";

    /// Ruling R-17: a map with no markers gets the block after its title, never on line 1.
    #[test]
    fn a_map_without_markers_keeps_its_title_first() {
        let current = "# My project\n\nWhat it is.\n\n## Notes\n\nmine\n";
        assert_eq!(
            after_title(current, BLOCK),
            "# My project\n\n<!-- harness:managed:start -->\n## Safety\n\
             <!-- harness:managed:end -->\n\nWhat it is.\n\n## Notes\n\nmine\n"
        );
        assert_eq!(
            after_title("# Only a title", BLOCK),
            format!("# Only a title\n\n{BLOCK}")
        );
        let untitled = after_title("Some notes\n", BLOCK);
        assert!(untitled.starts_with("Some notes\n"), "{untitled}");
        assert!(untitled.ends_with(BLOCK), "{untitled}");
    }

    /// No line of the project's is taken for the import, and a second run changes nothing.
    #[test]
    fn a_claude_file_gets_the_import_once() {
        for (current, wanted) in [
            ("", "@AGENTS.md\n"),
            ("@AGENTS.md", "@AGENTS.md"),
            ("@AGENTS.md\nours\n", "@AGENTS.md\nours\n"),
            ("@AGENTS.md\r\nours\r\n", "@AGENTS.md\r\nours\r\n"),
            ("\u{feff}@AGENTS.md\nours\n", "@AGENTS.md\nours\n"),
            ("ours", "@AGENTS.md\n\nours"),
            ("\nours\r\n", "@AGENTS.md\n\nours\r\n"),
            ("one\n@AGENTS.md\ntwo\n", "@AGENTS.md\n\none\ntwo\n"),
            (
                "see @AGENTS.md\n```\n@AGENTS.md\n```\n",
                "@AGENTS.md\n\nsee @AGENTS.md\n```\n@AGENTS.md\n```\n",
            ),
        ] {
            let once = with_import(current, "@AGENTS.md");
            assert_eq!(once, wanted);
            assert_eq!(with_import(&once, "@AGENTS.md"), once);
        }
    }

    /// A comment in a code fence is no title: the block never lands inside the fence.
    #[test]
    fn a_comment_in_a_code_fence_is_no_title() {
        let current = "```sh\n# setup\nmake\n```\n\n# Mine\n\ntext\n";
        assert_eq!(
            after_title(current, BLOCK),
            format!("```sh\n# setup\nmake\n```\n\n# Mine\n\n{BLOCK}\ntext\n")
        );
    }

    #[test]
    fn managed_block_is_cut_with_its_markers() {
        let text = "<!-- harness:managed:start -->\n# a\n<!-- harness:managed:end -->\n## Rest\n";
        assert_eq!(
            managed(text),
            Some("<!-- harness:managed:start -->\n# a\n<!-- harness:managed:end -->\n")
        );
        assert_eq!(managed("no block"), None);
    }
}
