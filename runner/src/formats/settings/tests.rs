//! Names, values and lines of settings, against what the usual readers of each form give.

use std::path::Path;
use std::sync::Arc;

use super::super::{FormatFile, Formats};
use super::{Node, json, toml};
use crate::engine::Work;
use crate::engine::answer::Reason;
use crate::engine::facts::FactSet;

type Row = (String, String, u32);

fn read(path: &str, text: &str) -> Result<Vec<Row>, Reason> {
    let path: Arc<Path> = Arc::from(Path::new(path));
    let mut formats = Formats::default();
    let work = Work::new(u64::MAX, None, FactSet::ALL);
    formats.read(&FormatFile { path: &path, text }, &work);
    if let Some(gap) = formats.gaps.first() {
        return Err(gap.reason);
    }
    let rows = formats.settings.swap_remove(0).entries.into_iter();
    let rows = rows.map(|row| (row.name, row.value.reveal().to_owned(), row.line));
    Ok(rows.collect())
}

fn rows(expected: &[(&str, &str, u32)]) -> Vec<Row> {
    let rows = expected.iter();
    let rows = rows.map(|(name, value, line)| ((*name).to_owned(), (*value).to_owned(), *line));
    rows.collect()
}

#[test]
fn json_has_comments_and_a_last_comma() {
    let text = "\u{feff}{\n  // one\n  \"a\": {\"b\": [1, -2.5e3,],}, /* two\n */ \"c\\n\": \"\\u00e9//\",\n  \"d\": {}, \"e\": [],\n  \"f\": null\n}\n";
    let expected = [
        ("a.b.0", "1", 3),
        ("a.b.1", "-2.5e3", 3),
        ("c\n", "é//", 4),
        ("d", "{}", 5),
        ("e", "[]", 5),
        ("f", "null", 6),
    ];
    assert_eq!(read("a.json", text), Ok(rows(&expected)));
}

#[test]
fn json_that_is_broken_is_not_known() {
    for text in [
        "",
        "{",
        "{,}",
        "[1 2]",
        "{\"a\" 1}",
        "{\"a\": }",
        "{} {}",
        "\"a",
        "\"a\nb\"",
        "tru",
        "01",
        "[1,,2]",
        "/* a",
        "{a: 1}",
        "\"\\x\"",
        "é",
    ] {
        assert_eq!(read("a.json", text), Err(Reason::UnknownForm), "{text}");
    }
    let deep = "[".repeat(100_000);
    assert_eq!(read("a.json", &deep), Err(Reason::TooDeep));
}

#[test]
fn names_that_repeat_a_long_name_do_not_fill_the_memory() {
    let fields: Vec<String> = (0..10_000).map(|at| format!("\"{at}\":1")).collect();
    let text = format!("{{\"{}\":{{{}}}}}", "n".repeat(100_000), fields.join(","));
    assert_eq!(read("a.json", &text), Err(Reason::OutOfFuel));
}

#[test]
fn toml_keeps_the_order_and_the_lines() {
    let text = "z = 1\n[b]\ny = \"t\"\nx.w = [true, 2020-01-02]\n[[a]]\nk = 0x10\n[[a]]\n";
    let expected = [
        ("z", "1", 1),
        ("b.y", "t", 3),
        ("b.x.w.0", "true", 4),
        ("b.x.w.1", "2020-01-02", 4),
        ("a.0.k", "0x10", 6),
        ("a.1", "{}", 7),
    ];
    let found = read("a.toml", text);
    let names: Vec<(String, u32)> = found
        .iter()
        .flatten()
        .map(|row| (row.0.clone(), row.2))
        .collect();
    let wanted: Vec<(String, u32)> = expected
        .iter()
        .map(|row| (row.0.to_owned(), row.2))
        .collect();
    assert_eq!(names, wanted);
    assert_eq!(found.unwrap()[1].1, "t");
    assert_eq!(read("a.toml", "a = "), Err(Reason::UnknownForm));
}

#[test]
fn the_last_of_two_equal_keys_counts() {
    let node = json("{\"a\": 1, \"a\": {\"b\": \"c\"}}").unwrap();
    assert_eq!(node.text_at(&["a", "b"]), Some("c"));
    let flags = toml("a.b = true").unwrap();
    assert_eq!(flags.flag_at(&["a", "b"]), Some(true));
    assert_eq!(flags.at(&["a", "c"]).and_then(Node::text), None);
}

#[test]
fn an_environment_file_has_quotes_and_notes() {
    let text = "# note\nexport A=1 # note\nB = \"x # y\" # note\nC='z'\nD=\nE=a#b\n";
    let expected = [
        ("A", "1", 2),
        ("B", "x # y", 3),
        ("C", "z", 4),
        ("D", "", 5),
        ("E", "a#b", 6),
    ];
    assert_eq!(read(".env.example", text), Ok(rows(&expected)));
    for broken in ["A", "A=\"x\ny\"", "A=\"x\"y", "A=\"x\\\"y\""] {
        assert_eq!(read(".env", broken), Err(Reason::UnknownForm), "{broken}");
    }
}

#[test]
fn ini_has_sections_and_long_values() {
    let text = "top = 0\n[a]\n; note\nx = 1\ny : p\n  q=2\n[b.c]\nz=\n\tw\n";
    let expected = [
        ("top", "0", 1),
        ("a.x", "1", 4),
        ("a.y", "p\nq=2", 5),
        ("b.c.z", "\nw", 8),
    ];
    assert_eq!(read("a.ini", text), Ok(rows(&expected)));
    assert_eq!(read("a.cfg", "[a]\nword\n"), Err(Reason::UnknownForm));
    assert_eq!(read("a.cfg", "[a\n"), Err(Reason::UnknownForm));
}

#[test]
fn properties_end_the_name_at_a_space() {
    let text = "! note\na=1\nb : 2\nc 3 = 4\nd\n";
    let expected = [
        ("a", "1", 2),
        ("b", "2", 3),
        ("c", "3 = 4", 4),
        ("d", "", 5),
    ];
    assert_eq!(read("a.properties", text), Ok(rows(&expected)));
    assert_eq!(read("a.properties", "a=\\\nb"), Err(Reason::UnknownForm));
}
