//! What the YAML reader gives. The expected nodes are those of `PyYAML`.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use super::super::{FormatFile, Formats, SettingText};
use crate::engine::Work;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::FactSet;
use crate::fixture::Random;

fn formats(path: &str, text: &str) -> Formats {
    let path: Arc<Path> = Arc::from(Path::new(path));
    let mut formats = Formats::default();
    let work = Work::new(10_000_000, None, FactSet::ALL);
    formats.read(&FormatFile { path: &path, text }, &work);
    formats
}

/// Each node in short: its place, its text and its line.
fn nodes(text: &str) -> Vec<String> {
    let formats = formats("a.yaml", text);
    assert_eq!(formats.gaps, [], "{text}");
    let nodes = &formats.yaml[0].nodes;
    let mut places: Vec<String> = Vec::new();
    let mut rows = Vec::new();
    for node in nodes {
        let before = node.parent.map_or("", |parent| &places[parent as usize]);
        let place = format!("{before}/{}", node.key.as_deref().unwrap_or("-"));
        let value = node.value.as_ref().map(SettingText::reveal);
        rows.push(match value {
            Some(value) => format!("{place}={value:?} {}", node.line),
            None => format!("{place} {}", node.line),
        });
        places.push(place);
    }
    rows
}

/// The value of the only entry of a map.
fn value(text: &str) -> String {
    let formats = formats("a.yaml", text);
    assert_eq!(formats.gaps, [], "{text}");
    let node = &formats.yaml[0].nodes[1];
    let value = node.value.as_ref().map(|value| value.reveal().to_owned());
    value.unwrap_or_default()
}

fn reason(path: &str, text: &str) -> Option<Reason> {
    let formats = formats(path, text);
    let is_empty = formats.yaml.is_empty() && formats.contracts.is_empty();
    assert!(is_empty || formats.gaps.is_empty(), "{text}");
    formats.gaps.first().map(|gap: &Gap| gap.reason)
}

#[test]
fn a_workflow_gives_its_nodes_with_their_lines() {
    let text = "\
# A comment
on: [push, {branches: main}]
jobs:
  test: # another one
    steps:
    - uses: org/act@v3
      with: {a: 1, b: }
    -
      run: |
        make
         all

    timeout-minutes: 5
";
    let expected = [
        "/- 2",
        "/-/on 2",
        "/-/on/-=\"push\" 2",
        "/-/on/- 2",
        "/-/on/-/branches=\"main\" 2",
        "/-/jobs 3",
        "/-/jobs/test 4",
        "/-/jobs/test/steps 5",
        "/-/jobs/test/steps/- 6",
        "/-/jobs/test/steps/-/uses=\"org/act@v3\" 6",
        "/-/jobs/test/steps/-/with 7",
        "/-/jobs/test/steps/-/with/a=\"1\" 7",
        "/-/jobs/test/steps/-/with/b=\"\" 7",
        "/-/jobs/test/steps/- 8",
        "/-/jobs/test/steps/-/run=\"make\\n all\\n\" 9",
        "/-/jobs/test/timeout-minutes=\"5\" 13",
    ];
    assert_eq!(nodes(text), expected);
}

#[test]
fn texts_are_joined_as_yaml_says() {
    for (text, expected) in [
        ("a: b c  # d", "b c"),
        ("a: b#c:d", "b#c:d"),
        ("a: one\n  two\n\n  three", "one two\nthree"),
        ("a: 'it''s'", "it's"),
        ("a: \"x\\ty\\u00e9\\x41\"", "x\ty\u{e9}A"),
        ("a: \"\\ud83d\\ude00\"", "\u{1f600}"),
        ("a: \"one  \n  two\\\n   three\"", "one twothree"),
        (
            "a: >\n  one\n  two\n\n  three\n   four\n",
            "one two\nthree\n four\n",
        ),
        ("a: >-\n  one\n  two\n", "one two"),
        ("a: |+\n  one\n\n", "one\n\n"),
        ("a: |2\n   one\n", " one\n"),
        ("a: |\r\n  one\r\n  two\r\n", "one\ntwo\n"),
        ("a: !!str 5", "5"),
        ("a: ~", "~"),
        ("a:", ""),
        ("\"a\": ${{ b.c }}", "${{ b.c }}"),
    ] {
        assert_eq!(value(text), expected, "{text}");
    }
}

#[test]
fn an_alias_is_a_copy_and_a_merge_key_stays() {
    let text = "a: &x\n  b: [1]\nc: *x\nd:\n  <<: *x\n";
    let expected = [
        "/- 1",
        "/-/a 1",
        "/-/a/b 2",
        "/-/a/b/-=\"1\" 2",
        "/-/c 3",
        "/-/c/b 2",
        "/-/c/b/-=\"1\" 2",
        "/-/d 4",
        "/-/d/<< 5",
        "/-/d/<</b 2",
        "/-/d/<</b/-=\"1\" 2",
    ];
    assert_eq!(nodes(text), expected);
}

#[test]
fn an_anchor_before_a_key_belongs_to_the_key() {
    assert_eq!(
        nodes("&x a: 1\nb: 2"),
        ["/- 1", "/-/a=\"1\" 1", "/-/b=\"2\" 2"]
    );
    assert_eq!(
        reason("a.yaml", "&x a: 1\nb: *x"),
        Some(Reason::UnknownForm)
    );
}

#[test]
fn each_document_has_a_root() {
    let text = "%YAML 1.2\n---\na: 1\n...\n--- text\n---\n- b\n";
    // The root has the line of its marker.
    let expected = [
        "/- 2",
        "/-/a=\"1\" 3",
        "/-=\"text\" 5",
        "/- 6",
        "/-/-=\"b\" 7",
    ];
    assert_eq!(nodes(text), expected);
    assert_eq!(nodes(""), [""; 0]);
}

#[test]
fn json_is_read_too() {
    let text = "{\n\t\"a\": [1.5, true, null],\n\t\"b\":\"c\\/d\"\n}";
    let expected = [
        "/- 1",
        "/-/a 2",
        "/-/a/-=\"1.5\" 2",
        "/-/a/-=\"true\" 2",
        "/-/a/-=\"null\" 2",
        "/-/b=\"c/d\" 3",
    ];
    assert_eq!(nodes(text), expected);
}

#[test]
fn what_is_not_known_is_a_gap() {
    for text in [
        "a: b: c",
        "a: {{ b }}",
        "? a\n: b",
        "!Ref a: b",
        "a: 1\n!Ref b: 2",
        "{!Ref a: b}",
        "a:\tb",
        "a: 'b",
        "a: [b",
        "a:\n    b: 1\n  c: 2",
        "a: *b",
        "a: - b",
        "a: \"b\" c",
        "- a\nb: 1",
        "a: @b",
        "a: \"\\q\"",
        "a: \u{1}",
        "a: b\rc: d",
        "[a\n---\n]",
        "%YAML 1.2\na: 1",
    ] {
        assert_eq!(reason("a.yaml", text), Some(Reason::UnknownForm), "{text}");
    }
}

/// The value stands there as written, and the tag says that it means something else.
#[test]
fn an_own_tag_is_noted_at_its_node() {
    let text = "a: !Ref b\nc: !Join [x, !Sub y]\nd: !Map\n  e: 1\nf: !!str g\nh: &i !Ref j\nk: *i\nl: !Empty\nm:\n- !Sub |\n  n\n";
    let formats = formats("a.yaml", text);
    assert_eq!(formats.gaps, []);
    let nodes = formats.yaml[0].nodes.iter();
    let tags = nodes.filter_map(|node| {
        let value = node.value.as_ref().map(SettingText::reveal);
        Some((node.line, node.tag.as_deref()?, value))
    });
    let tags: Vec<_> = tags.collect();
    let expected = [
        (1, "!Ref", Some("b")),
        (2, "!Join", None),
        (2, "!Sub", Some("y")),
        (3, "!Map", None),
        (6, "!Ref", Some("j")),
        (7, "!Ref", Some("j")),
        (8, "!Empty", Some("")),
        (10, "!Sub", Some("n\n")),
    ];
    assert_eq!(tags, expected);
}

#[test]
fn copies_of_copies_and_deep_nesting_end() {
    let mut text = "a0: &a0 [x, x, x, x, x, x, x, x, x, x]\n".to_owned();
    for level in 1..12 {
        let before = format!("*a{}, ", level - 1).repeat(10);
        writeln!(text, "a{level}: &a{level} [{before}]").unwrap();
    }
    assert_eq!(reason("a.yaml", &text), Some(Reason::OutOfFuel));
    for (path, open) in [
        ("a.yaml", "- "),
        ("a.yaml", "["),
        ("a.yaml", "{a: "),
        ("a.css", "a{"),
        ("a.tf", "a {\n"),
        ("a.proto", "message A {"),
    ] {
        let deep = open.repeat(100_000);
        assert_eq!(reason(path, &deep), Some(Reason::TooDeep), "{open}");
    }
}

/// Files with random faults, in all formats of this group. Nothing may panic, and a file is read
/// or named.
#[test]
fn damaged_files_end_without_a_panic() {
    const FILES: [(&str, &str); 6] = [
        (
            "a.yaml",
            "a: &x {b: [1, 'c']}\nd: *x\ne: |-\n  f\n  g\nh:\n- \"i\\n\"\n- j: k\n",
        ),
        (
            "openapi.yaml",
            "openapi: 3.0.0\npaths:\n  /a:\n    get:\n      parameters:\n      - $ref: '#/components/parameters/p'\n      responses:\n        200: {content: {x: {schema: {allOf: [{$ref: '#/components/schemas/A'}]}}}}\ncomponents:\n  parameters:\n    p: {in: query, name: q}\n  schemas:\n    A: {type: object, properties: {b: {enum: [1, 2]}}}\n",
        ),
        (
            "a.sql",
            "WITH a AS (SELECT b FROM c) UPDATE d SET e = $$f$$ FROM a WHERE g::int IN (?, 'h');\nCREATE TABLE i (j int CHECK (j > 0), PRIMARY KEY (j));",
        ),
        (
            "a.proto",
            "package a;\nmessage B { oneof c { map<string, D> e = 1 [f = {g: 1}]; } }\nservice H { rpc I (B) returns (stream B); }",
        ),
        (
            "a.tf",
            "a \"b\" {\n  c = \"${d[\"e\"]}\" # f\n  g { h = [1, <<EOF\n  i\n  EOF\n  ] }\n}\n",
        ),
        (
            "a.css",
            "@media (a) { b:c { d: url(e.png) \"f\"; &:g { --h: {i}; } } } /* j */\n",
        ),
    ];
    const PIECES: [&str; 12] = [
        "{", "}", "(", ")", "\"", "'", "\n", ":", "\u{e9}", "$", "/*", ";",
    ];
    let mut random = Random::new(25);
    for (path, text) in FILES {
        assert_eq!(formats(path, text).gaps, [], "{path}");
        for _ in 0..3_000 {
            let mut signs: Vec<char> = text.chars().collect();
            for _ in 0..=random.below(3) {
                let count = u32::try_from(signs.len()).unwrap();
                let start = random.below(count) as usize;
                let end = (start + random.below(20) as usize).min(signs.len());
                let piece = random.pick(&PIECES).unwrap();
                signs.splice(start..end, piece.chars());
            }
            let damaged: String = signs.into_iter().collect();
            formats(path, &damaged);
        }
    }
}
