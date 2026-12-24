//! The sections of `AGENTS.md` below the managed block.
//!
//! `init` writes them once. Then they are the project's own, and `sync` never changes them. So a
//! project kept the instructions of the day it was set up. An upgrade now brings the new text to
//! each section that nobody edited: it still holds a text that the template shipped before
//! (ruling `upgrade-brings-instructions`). A text that the project wrote stays.

use std::collections::BTreeSet;
use std::ops::Range;
use std::path::Path;

use crate::config::project::Project;
use crate::exit::HarnessError;
use crate::markdown::{self, MdKind};
use crate::scaffold::lock::digest;
use crate::scaffold::source::Source;
use crate::sync::agents_md::{END, marker};

/// The texts that the template shipped, one `<digest> <heading>` on a line.
const SHIPPED: &str = "migrations/agents-md-sections.txt";
/// How many characters of a digest the list holds.
const LENGTH: usize = 16;

/// What an upgrade does to the instructions of the project.
#[derive(Debug, Default)]
pub(super) struct Renewal {
    path: String,
    /// The new text, when a section changes.
    text: Option<String>,
    pub(super) lines: Vec<String>,
}

impl Renewal {
    pub(super) const fn is_due(&self) -> bool {
        self.text.is_some()
    }

    pub(super) fn apply(&self, root: &Path) -> Result<(), HarnessError> {
        match &self.text {
            Some(text) => crate::sync::write_inside(root, &self.path, text),
            None => Ok(()),
        }
    }
}

/// Compares the instructions of the project at `root` with those of `source`. `projected` is the
/// project file as the migrations leave it, when they change it.
///
/// # Errors
///
/// Returns the error of a file that cannot be read.
pub(super) fn plan(
    root: &Path,
    source: &Source,
    projected: Option<&str>,
) -> Result<Renewal, HarnessError> {
    let project = match projected {
        Some(text) => Project::parse(text, &root.join(crate::config::project::FILE))?,
        None => Project::load(root)?,
    };
    let path = project.agents.root_map.clone();
    let files = [
        root.join(&path),
        source.dir.join("template/AGENTS.md"),
        source.dir.join(SHIPPED),
    ];
    if !files.iter().all(|file| file.is_file()) {
        return Ok(Renewal::default());
    }
    let [current, template, shipped] = files.map(|file| crate::config::read(&file));
    let runner = &project.project.runner;
    let template = template?.replace("{{runner}}", runner);
    let (text, new, own) = renew(&current?, &template, &shipped?, runner);
    let mut lines = Vec::new();
    if !new.is_empty() {
        lines.push(format!("update       {path}: {}", new.join(", ")));
    }
    if !own.is_empty() {
        lines.push(format!(
            "upgrade: {path} keeps your own text in: {}. Compare it with template/AGENTS.md of \
             the template",
            own.join(", ")
        ));
    }
    Ok(Renewal {
        path,
        text: (!new.is_empty()).then_some(text),
        lines,
    })
}

/// The text of `current` with the new sections, the headings of those, and the headings of the
/// sections that the project wrote itself.
fn renew(
    current: &str,
    template: &str,
    shipped: &str,
    runner: &str,
) -> (String, Vec<String>, Vec<String>) {
    let shipped: BTreeSet<&str> = shipped.lines().collect();
    let theirs = sections(template);
    let (mut text, mut new, mut own) = (String::new(), Vec::new(), Vec::new());
    let mut from = 0;
    for (heading, range) in sections(current) {
        let ours = body(current, &range);
        let wanted = theirs
            .iter()
            .find(|(name, _)| *name == heading)
            .map(|(_, place)| body(template, place));
        if wanted == Some(ours) {
            continue;
        }
        if shipped.contains(row(&heading, ours, runner).as_str()) {
            text.push_str(current.get(from..range.start).unwrap_or_default());
            from = range.end;
            if let Some(wanted) = wanted {
                let gap = if wanted.is_empty() { "" } else { "\n\n" };
                text.extend(["## ", &heading, "\n\n", wanted, gap]);
            }
            new.push(heading);
        } else if wanted.is_some_and(|wanted| !wanted.is_empty()) {
            own.push(heading);
        }
    }
    text.push_str(current.get(from..).unwrap_or_default());
    let text = format!("{}\n", text.trim_end());
    (text, new, own)
}

/// The text below the heading of the section at `range`.
fn body<'a>(text: &'a str, range: &Range<usize>) -> &'a str {
    let section = text.get(range.clone()).unwrap_or_default();
    section.split_once('\n').map_or("", |(_, body)| body.trim())
}

/// The line of [`SHIPPED`] for a section. The list holds the texts with the runner `harness`.
fn row(heading: &str, body: &str, runner: &str) -> String {
    let body = body.replace(&format!("`{runner} "), "`harness ");
    let digest = digest(body.as_bytes());
    format!("{} {heading}", digest.get(..LENGTH).unwrap_or_default())
}

/// The `##` sections of `text` below the managed block, with the place of each.
fn sections(text: &str) -> Vec<(String, Range<usize>)> {
    let below = marker(text, END).unwrap_or_default();
    let mut found: Vec<(String, Range<usize>)> = Vec::new();
    let mut offset = 0;
    for (line, read) in text.split_inclusive('\n').zip(markdown::lines(text)) {
        if offset >= below && matches!(read.kind, MdKind::Heading(1 | 2)) {
            if let Some((_, last)) = found.last_mut() {
                last.end = last.end.min(offset);
            }
            if let (MdKind::Heading(2), Some((_, title))) = (read.kind, markdown::heading(line)) {
                found.push((title.trim().to_owned(), offset..text.len()));
            }
        }
        offset += line.len();
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATE: &str = include_str!("../../../../template/AGENTS.md");
    const LIST: &str = include_str!("../../../../migrations/agents-md-sections.txt");

    /// Without its line, no later upgrade can replace the present text.
    #[test]
    fn every_section_of_the_template_is_in_the_list() {
        let template = TEMPLATE.replace("{{runner}}", "harness");
        let found = sections(&template);
        assert!(found.len() >= 3, "{found:?}");
        for (heading, range) in found {
            let wanted = row(&heading, body(&template, &range), "harness");
            assert!(
                LIST.lines().any(|line| line == wanted),
                "add this line to {SHIPPED}: {wanted}"
            );
        }
    }

    #[test]
    fn an_unedited_section_gets_the_new_text_and_an_edited_one_stays() {
        let list = [
            row("How", "Run `harness verify`.", "harness"),
            row("Old", "Gone.", "harness"),
            row("Where", "Look here.", "harness"),
        ]
        .join("\n");
        let template = format!(
            "# T\n\n{END}\n\n## Where\n\n## How\n\nRun `tool verify fast`.\n\n## Done\n\nReport.\n"
        );
        let current = format!(
            "# Mine\n\n## How\n\nabove the block\n\n{END}\n\nIntro.\n\n## Where\n\nLook here.\n\n\
             ## How\n\nRun `tool verify`.\n\n## Team\n\nOurs.\n\n```md\n## Old\n```\n\n\
             ## Old\n\nGone.\n\n## Done\n\nOur own words.\n"
        );
        let (text, new, own) = renew(&current, &template, &list, "tool");
        assert_eq!(
            text,
            format!(
                "# Mine\n\n## How\n\nabove the block\n\n{END}\n\nIntro.\n\n## Where\n\n\
                 ## How\n\nRun `tool verify fast`.\n\n## Team\n\nOurs.\n\n```md\n## Old\n```\n\n\
                 ## Done\n\nOur own words.\n"
            )
        );
        assert_eq!(new, ["Where", "How", "Old"]);
        assert_eq!(own, ["Done"]);
        // A second upgrade finds nothing to do.
        let again = renew(&text, &template, &list, "tool");
        assert_eq!(again, (text, Vec::new(), vec!["Done".to_owned()]));
    }
}
