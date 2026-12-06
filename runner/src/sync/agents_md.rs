//! The managed section of `AGENTS.md` and the first line of `CLAUDE.md`.

use super::{AGENTS_TEMPLATE, Inputs, Output, fill, replace_block};
use crate::exit::HarnessError;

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
    if let Some(template) = inputs.current(AGENTS_TEMPLATE) {
        let filled = fill(&template, inputs.raw, &inputs.project.project.runner)?;
        // A new map gets the whole template; an existing one keeps all but the block.
        let text = match (managed(&filled), inputs.current(&root_map)) {
            (Some(block), Some(current)) if current.contains(START) => {
                replace_block(Some(&current), block, START, END)
            }
            (Some(block), Some(current)) if !current.trim().is_empty() => {
                after_title(&current, block)
            }
            _ => filled,
        };
        out.push(Output {
            path: root_map,
            text,
            executable: false,
            whole: false,
        });
    }
    if inputs.has_agent("claude") {
        let path = inputs.project.agents.claude_file.clone();
        let import = &inputs.project.agents.claude_import;
        let text = match inputs.current(&path) {
            Some(current) => {
                let rest = current.split_once('\n').map_or("", |(_, rest)| rest);
                format!("{import}\n{rest}")
            }
            None => format!("{import}\n"),
        };
        out.push(Output {
            path,
            text,
            executable: false,
            whole: false,
        });
    }
    Ok(out)
}

/// `current`, a map with no managed markers, with `block` placed after its title (ruling
/// R-17): after the first `# ` heading line and the blank line that follows it. A map with no
/// title gets the block at the end, so line 1 is never a marker; `agents-md` then reports the
/// missing title.
fn after_title(current: &str, block: &str) -> String {
    let mut offset = 0;
    let mut title_end = None;
    for line in current.split_inclusive('\n') {
        offset += line.len();
        if line.starts_with("# ") {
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
fn managed(text: &str) -> Option<&str> {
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
