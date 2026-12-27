//! The parts of a document, with the answers of `CommonMark`.

use std::path::Path;
use std::sync::Arc;

use super::super::{Document, FormatFile, Formats};
use crate::counted::assert_linear;
use crate::engine::Work;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::FactSet;

fn formats(path: &str, text: &str) -> Formats {
    let path: Arc<Path> = Arc::from(Path::new(path));
    let mut formats = Formats::default();
    let work = Work::new(u64::MAX, None, FactSet::ALL);
    formats.read(&FormatFile { path: &path, text }, &work);
    formats
}

fn read(text: &str) -> Document {
    formats("a.md", text).documents.swap_remove(0)
}

fn headings(document: &Document) -> Vec<(u8, &str, u32)> {
    let rows = document.headings.iter();
    rows.map(|own| (own.level, own.text.as_str(), own.line))
        .collect()
}

fn paragraphs(document: &Document) -> Vec<(&str, u32, u32)> {
    let rows = document.paragraphs.iter();
    let rows = rows.map(|own| (own.text.as_str(), own.lines.first, own.lines.last));
    rows.collect()
}

fn links(document: &Document) -> Vec<(&str, u32)> {
    let rows = document.links.iter();
    rows.map(|own| (own.target.as_str(), own.line)).collect()
}

fn code(document: &Document) -> Vec<(Option<&str>, &str, u32, u32)> {
    let rows = document.code.iter();
    let rows = rows.map(|own| {
        let language = own.language.as_deref();
        (language, own.text.as_str(), own.lines.first, own.lines.last)
    });
    rows.collect()
}

#[test]
fn headings_have_two_forms() {
    let document =
        read("---\ntitle: x\n---\n# One #\ntext\n\nTwo\nlines\n===\nThree\n---\n#none\n\n---\n");
    let expected = [(1, "One", 4), (1, "Two lines", 7), (2, "Three", 10)];
    assert_eq!(headings(&document), expected);
    assert_eq!(paragraphs(&document), [("text", 5, 5), ("#none", 12, 12)]);
}

#[test]
fn a_text_has_no_marks_but_keeps_its_code() {
    let text = "A **bold** _word_, snake_case, 2 * 3 and `a*b`\nwith \\* <b>tag</b> &c.\n\n> quoted\n> text\n\n1. one\n2. two\n   more\n- [ ] three\n";
    let expected = [
        (
            "A bold word, snake_case, 2 * 3 and `a*b` with * tag &c.",
            1,
            2,
        ),
        ("quoted text", 4, 5),
        ("one", 7, 7),
        ("two more", 8, 9),
        ("three", 10, 10),
    ];
    assert_eq!(paragraphs(&read(text)), expected);
}

#[test]
fn a_number_in_a_text_starts_no_list() {
    assert_eq!(
        paragraphs(&read("It was in\n1914. Then\n")),
        [("It was in 1914. Then", 1, 2)]
    );
}

#[test]
fn links_have_their_line() {
    let text = "[a](b.md) and\n[![x](i.png \"t\")](<c d.md>) `[no](no)` \\[no](no)\n<https://example.com>\n[n][ref] f(x)[0]\n\n[ref]: docs/e.md 'title'\n[^1]: note\n\n## [h](g(1).md)\n";
    let document = read(text);
    let expected = [
        ("b.md", 1),
        ("i.png", 2),
        ("c d.md", 2),
        ("https://example.com", 3),
        ("docs/e.md", 6),
        ("g(1).md", 9),
    ];
    assert_eq!(links(&document), expected);
    assert_eq!(headings(&document), [(2, "h", 9)]);
}

#[test]
fn code_has_fences_or_stands_to_the_right() {
    let text = "````sh x\na\n```\n````\n\n    in\n\n     more\n\ntext\n    text\n- item\n\n  ~~~\n  b\n    c\n  ~~~\n\n      deep\n> ```\n> q\nafter\n";
    let document = read(text);
    let expected = [
        (Some("sh"), "a\n```\n", 2, 3),
        (None, "in\n\n more\n", 6, 8),
        (None, "b\n  c\n", 15, 16),
        (None, "deep\n", 19, 19),
        (None, "q\n", 21, 21),
    ];
    assert_eq!(code(&document), expected);
    let texts = [("text text", 10, 11), ("item", 12, 12), ("after", 22, 22)];
    assert_eq!(paragraphs(&document), texts);
}

#[test]
fn a_comment_is_no_text_and_a_row_of_a_table_is_one() {
    let text = "<!-- a\nb -->\n| a | b |\n|---|:-:|\n| [c](d) | e |\n";
    let document = read(text);
    assert_eq!(paragraphs(&document), [("a b", 3, 3), ("c e", 5, 5)]);
    assert_eq!(links(&document), [("d", 5)]);
}

#[test]
fn plain_text_has_only_paragraphs() {
    let formats = formats("a.txt", "# one\ntwo\n\n\n[a](b)\n");
    let document = &formats.documents[0];
    assert_eq!(
        paragraphs(document),
        [("# one two", 1, 2), ("[a](b)", 5, 5)]
    );
    assert_eq!((links(document), headings(document)), (vec![], vec![]));
}

#[test]
fn restructured_text_has_no_reader() {
    let path = Arc::from(Path::new("a.rst"));
    assert_eq!(
        formats("a.rst", "a").gaps,
        [Gap::file(&path, Reason::NotBuilt)]
    );
}

/// "The code block is closed when its container is": <https://spec.commonmark.org/0.31.2/#example-98>.
#[test]
fn a_block_without_an_end_stops_with_its_list_item() {
    let fence =
        "- item\n  ```rs\n  fn a() {}\n\n  ``` more\n## After\n[x](gone.md)\n- b\n    ```\n";
    let document = read(fence);
    assert_eq!(headings(&document), [(2, "After", 6)]);
    assert_eq!(links(&document), [("gone.md", 7)]);
    assert_eq!(
        code(&document)[0],
        (Some("rs"), "fn a() {}\n\n``` more\n", 3, 5)
    );
    for (text, expected) in [
        ("1. a\n   <!-- b\n\n# After\n", (1, "After", 4)),
        ("- a\n\n  - b\n    ~~~\n    c\n  # After\n", (1, "After", 6)),
        // The fence itself ends the item here, so nothing but its end closes it.
        ("- a\n```\n# no\n```\n# After\n", (1, "After", 5)),
        // It stands in the outer item, and so does its end.
        (
            "-   a\n\n    - b\n\n    ```\n    c\n    ```\n\n# After\n",
            (1, "After", 9),
        ),
        // Four signs to the right it is code, and no end.
        ("```\n    ```\n# no\n```\n# After\n", (1, "After", 5)),
    ] {
        assert_eq!(headings(&read(text)), [expected], "{text}");
    }
}

#[test]
fn a_definition_can_have_its_target_on_the_next_line() {
    let text = "[r]:\n  docs/a.svg\n[s]:\n<b c.md> 'title'\n\n[no]:\nmore words here\n\n[t]: this is text\n";
    let document = read(text);
    assert_eq!(links(&document), [("docs/a.svg", 1), ("b c.md", 3)]);
    let texts = [("no: more words here", 6, 7), ("t: this is text", 9, 9)];
    assert_eq!(paragraphs(&document), texts);
}

#[test]
fn too_many_marks_in_a_line_are_a_gap() {
    let path = Arc::from(Path::new("a.md"));
    for mark in ["- ", "> ", "1. "] {
        assert_eq!(formats("a.md", &(mark.repeat(200) + "x")).gaps, []);
        let gaps = formats("a.md", &(mark.repeat(300) + "x")).gaps;
        assert_eq!(gaps, [Gap::file(&path, Reason::TooDeep)]);
    }
    let text = "- ".repeat(200) + "x";
    let work = Work::new(1_000, None, FactSet::ALL);
    let mut formats = Formats::default();
    let file = FormatFile {
        path: &path,
        text: &text,
    };
    formats.read(&file, &work);
    assert_eq!(formats.gaps, [Gap::file(&path, Reason::WorkLimit)]);
}

/// Each text would take minutes with a search that starts again at each sign.
#[test]
fn a_hostile_text_takes_work_like_its_length() {
    let repeated = |part: &'static str, end: &'static str| {
        move |size: usize| part.repeat(size.div_ceil(part.len())) + end
    };
    // Rows of backticks, each longer than the last one. `size` is about the length of all.
    let ticks = |size: usize| {
        let rows = (1..=(2 * size).isqrt()).map(|count| "`".repeat(count) + " ");
        rows.collect::<String>()
    };
    let texts: [&dyn Fn(usize) -> String; 10] = [
        &repeated("[", ""),
        &repeated("[a](b \"", ""),
        &repeated("<a ", ""),
        &repeated("> ", ""),
        &repeated("- ", ""),
        &repeated("- ", "x"),
        &repeated("1. > ", "x"),
        &repeated("*a ", ""),
        &repeated("` `` ", ""),
        &ticks,
    ];
    for text in texts {
        assert_linear(20_000, |size| drop(formats("a.md", &text(size))));
    }
}
