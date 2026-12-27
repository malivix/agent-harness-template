//! The join of requirements, with hand-made documents: their reader is not built yet.

use std::path::Path;
use std::sync::Arc;

use super::{id_of, open_requirements, plain};
use crate::engine::answer::LineRange;
use crate::formats::{Document, Heading, Paragraph};

fn document(headings: &[(u32, &str)], paragraphs: &[(u32, &str)]) -> Document {
    let heading = |(line, text): &(u32, &str)| Heading {
        level: 2,
        text: (*text).to_owned(),
        line: *line,
    };
    let paragraph = |(line, text): &(u32, &str)| Paragraph {
        text: (*text).to_owned(),
        lines: LineRange::one(*line),
    };
    Document {
        path: Arc::from(Path::new("docs/requirements.md")),
        headings: headings.iter().map(heading).collect(),
        links: Vec::new(),
        code: Vec::new(),
        paragraphs: paragraphs.iter().map(paragraph).collect(),
    }
}

#[test]
fn a_requirement_that_is_checked_by_hand_needs_no_test() {
    let made = document(
        &[
            (1, "REQ-1 Log in"),
            (4, "REQ-2: Print"),
            (7, "Notes on ADR-3"),
        ],
        &[
            (2, "Checked by hand."),
            (5, "By a test."),
            (8, "Checked by hand."),
        ],
    );
    let open: Vec<&str> = open_requirements(&made).map(|(_, id)| id).collect();
    assert_eq!(open, ["REQ-2"]);
}

#[test]
fn an_id_is_a_whole_word() {
    assert_eq!(id_of("12.3 NFR-7 Speed"), Some("NFR-7"));
    assert_eq!(id_of("REQ- and REQ-x"), None);
    assert!(plain("shop::req_1_adds").contains(&plain("REQ-1")));
    assert!(!plain("shop::req_12_adds").contains(&plain("REQ-1")));
    assert!(!plain("shop::prereq_1").contains(&plain("REQ-1")));
}
