//! Locations from the structured result, separate from the human output.
use super::{Level, RunText, plain};
use crate::checks::secrets::hidden;

/// Limit the number of job annotations. Keep all findings in their records.
const MAX: usize = 10;

fn data(text: &str) -> String {
    hidden(&plain(text))
        .replace('%', "%25")
        .replace("##[", "## [")
}

fn property(text: &str) -> String {
    data(text).replace(':', "%3A").replace(',', "%2C")
}

pub(crate) fn annotations(text: &RunText) -> Vec<String> {
    let errors = text
        .blocks
        .iter()
        .filter(|block| block.level == Level::Error);
    let problems = errors.flat_map(|block| &block.problems);
    problems
        .filter_map(|problem| {
            let place = problem.place.as_ref()?;
            let file = property(&place.path);
            if file.is_empty() {
                return None;
            }
            let line = place
                .line
                .map_or_else(String::new, |line| format!(",line={line}"));
            let col = place
                .columns
                .map_or_else(String::new, |(col, _)| format!(",col={col}"));
            let title = property(problem.check.as_deref().unwrap_or("verify"));
            let fact = data(&problem.fact);
            Some(format!(
                "::error file={file}{line}{col},title={title}::{fact}"
            ))
        })
        .take(MAX)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{Block, Place, Problem};
    use std::path::Path;

    #[test]
    fn annotation_text_is_data_and_warnings_are_not_errors() {
        let fault =
            Problem::new("x:y", "a\n::error::100%").at(Some(Place::new(Path::new("a:b,c%"), None)));
        let warning = Block {
            level: Level::Warning,
            problems: vec![fault.clone()],
            ..Block::default()
        };
        let run = RunText {
            blocks: vec![warning, Block::error(vec![fault])],
            ..RunText::default()
        };
        assert_eq!(
            annotations(&run),
            ["::error file=a%3Ab%2Cc%25,title=x%3Ay::a ::error::100%25"]
        );
    }
}
