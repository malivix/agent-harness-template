//! What the reader of style sheets gives.

use std::path::Path;
use std::sync::Arc;

use super::super::{FormatFile, Formats};
use crate::engine::Work;
use crate::engine::answer::{LineRange, Reason};
use crate::engine::facts::FactSet;

fn formats(path: &str, text: &str) -> Formats {
    let path: Arc<Path> = Arc::from(Path::new(path));
    let mut formats = Formats::default();
    let work = Work::new(1_000_000, None, FactSet::ALL);
    formats.read(&FormatFile { path: &path, text }, &work);
    formats
}

/// Each rule as `selector { name=value; ... } line`.
fn rows(path: &str, text: &str) -> Vec<String> {
    let formats = formats(path, text);
    assert_eq!(formats.gaps, []);
    let rules = formats.styles.iter();
    rules
        .map(|rule| {
            let entries = rule.entries.iter();
            let entries = entries.map(|one| format!("{}={}", one.name, one.value.reveal()));
            let entries: Vec<String> = entries.collect();
            format!("{} {{{}}} {}", rule.selector, entries.join("; "), rule.line)
        })
        .collect()
}

#[test]
fn css_gives_rules_with_their_conditions() {
    let text = "\
@import url(https://a.example/x;y.css);
:root { --Text: #777; --box: { a: b } }
@media (prefers-color-scheme: dark) {
  :root, a:hover { --Text:#ddd }
}
/* p { color: red } */
p::before { COLOR : var(--Text) !important; content: \"}\\\"\"; background: url( 'a.png' ) }
em {}
";
    let expected = [
        " {@import=url(https://a.example/x;y.css)} 1",
        ":root {--Text=#777; --box={ a: b }} 2",
        "@media (prefers-color-scheme: dark) :root, a:hover {--Text=#ddd} 4",
        "p::before {color=var(--Text) !important; content=\"}\\\"\"; \
         background=url( 'a.png' )} 7",
    ];
    assert_eq!(rows("a.css", text), expected);
}

/// Its rules are not those of CSS: without a reader of its own the file is named.
#[test]
fn scss_has_no_reader() {
    let formats = formats("a.scss", "a { b: c }");
    let reasons: Vec<Reason> = formats.gaps.iter().map(|gap| gap.reason).collect();
    assert_eq!((reasons, formats.styles), (vec![Reason::NotBuilt], vec![]));
}

#[test]
fn a_part_that_is_no_entry_is_a_gap_at_its_line() {
    let formats = formats("a.css", "a { color: red;\n b c; top: 0 }");
    let gap = &formats.gaps[0];
    assert_eq!(gap.lines, Some(LineRange::one(2)));
    assert_eq!(gap.reason, Reason::UnknownForm);
    assert_eq!(formats.styles[0].entries.len(), 2);
}

#[test]
fn what_does_not_end_is_a_gap() {
    for text in [
        "a {",
        "a { b: c } }",
        "a { b: (c }",
        "/* a",
        "a { b: \"c\n\" }",
    ] {
        let formats = formats("a.css", text);
        assert_eq!(formats.gaps[0].reason, Reason::UnknownForm, "{text}");
        assert_eq!(formats.styles, [], "{text}");
    }
}
