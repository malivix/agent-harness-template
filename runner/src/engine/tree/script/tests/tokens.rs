//! The lexer.

use super::super::super::super::answer::Reason;
use super::super::super::super::facts::{SourceLanguage, TokenKind, Tokens};
use super::super::super::super::lexer::script::WORDS;
use super::super::word::{ALL, Word};
use super::{read, read_markup, try_read};

#[test]
fn each_word_has_the_number_of_its_text() {
    for (word, text) in ALL.into_iter().zip(WORDS) {
        assert_eq!(format!("{word:?}").to_lowercase(), *text);
        let read = read(text);
        let token = (read.tokens.kind[0], read.tokens.value[0]);
        assert_eq!(Word::of(token), Some(word), "{text}");
    }
    let other = read("other");
    assert_eq!(
        Word::of((other.tokens.kind[0], other.tokens.value[0])),
        None
    );
}

#[test]
fn a_slash_divides_behind_a_value_and_starts_a_pattern_elsewhere() {
    for (text, is_pattern) in [
        ("a = /b/g", true),
        ("a / b / c", false),
        ("(a) / b / c", false),
        ("if (a) /b/.test(c)", true),
        ("a[0] / b / c", false),
        ("return_ / b / c", false),
        ("x = y => /b/", true),
        ("a! / b / c", false),
        ("!/b/.test(c)", true),
        ("a++ / b / c", false),
        ("this / b / c", false),
        ("typeof /b/", true),
        ("a.return / b / c", false),
        ("{}\n/b/.test(c)", true),
        ("a = [/[/\\]]/, /b/]", true),
        ("a = `${b}` / c / d", false),
        ("switch (x) { case 1: { a() }\n/re\"/.test(x) }", true),
        ("switch (x) { case a ? b : c: { a() }\n/re/.test(x) }", true),
        ("switch (x) { default: { a() }\n/re'/.test(x) }", true),
        ("a: { b() }\n/re'/.test(x)", true),
        ("a = b ? c : {} / d / e", false),
        ("a = { b: {} / d / e }", false),
        (
            "for (const m of /a'b/g[Symbol.matchAll](s)) { if (m) g() }",
            true,
        ),
        ("for (const { a, b: [c] } of /a'b/) {}", true),
        ("for await (a.b of /c'/) {}", true),
        ("for (of / b / c; ;) {}", false),
        ("for (a = of / b / c; ;) {}", false),
        ("f(a, of / b / c)", false),
    ] {
        let read = read(text);
        assert_eq!(read.gaps(), 0, "{text}");
        let slash = |token: &String| token.starts_with("Text:/");
        assert_eq!(read.list().iter().any(slash), is_pattern, "{text}");
    }
}

#[test]
fn a_template_has_its_holes() {
    assert_eq!(
        read("`a${b}c${`d${e}`}f` + `g\\`$h`").list(),
        [
            "TemplateStart:`a$",
            "Operator:{",
            "Name:b",
            "Operator:}",
            "Text:c$",
            "Operator:{",
            "TemplateStart:`d$",
            "Operator:{",
            "Name:e",
            "Operator:}",
            "TemplateEnd:`",
            "Operator:}",
            "TemplateEnd:f`",
            "Operator:+",
            "Text:`g\\`$h`",
        ]
    );
}

#[test]
fn a_tag_has_its_attributes_and_children() {
    let read = read_markup("a = <B.C d='e' f-g={h}>i {/* j */} <br/></B.C>");
    assert_eq!(read.gaps(), 0);
    assert_eq!(
        read.list(),
        [
            "Name:a",
            "Operator:=",
            "TemplateStart:<",
            "Name:B",
            "Operator:.",
            "Name:C",
            "Name:d",
            "Operator:=",
            "Text:'e'",
            "Markup:f-g",
            "Operator:=",
            "Operator:{",
            "Name:h",
            "Operator:}",
            "Markup:>",
            "Markup:i ",
            "Operator:{",
            "Operator:}",
            "TemplateStart:<",
            "Markup:br",
            "TemplateEnd:/>",
            "TemplateEnd:</B.C>",
        ]
    );
}

#[test]
fn a_smaller_sign_opens_a_tag_only_where_a_value_stands() {
    for (text, has_tag) in [
        ("a < b", false),
        ("a = <b/>", true),
        ("a = <></>", true),
        ("return_ = <T,>(a: T) => a", false),
        ("a = <T extends B>(a: T) => a", false),
        ("a = <T extends='b'/>", true),
        ("f(<T>(a)</T>)", true),
        ("a && <b>c > d</b>", true),
        ("a = b ? <c/> : <d.E<F> g />", true),
        ("typeof <a/>", true),
        ("void <a/>", true),
        ("a = { void<T>(b: T): T { } }", false),
    ] {
        let kinds = read_markup(text).tokens.kind;
        assert_eq!(kinds.contains(&TokenKind::TemplateStart), has_tag, "{text}");
    }
    assert!(read_markup("a = <b></c>").gaps() > 0);
    assert!(read_markup("a = <b>").gaps() > 0);
    // Without markup it is a cast.
    assert_eq!(read("a = <b>c").gaps(), 0);
}

#[test]
fn numbers_and_names_have_all_their_forms() {
    for text in [
        "0xFFn",
        "1_000.5e-3",
        ".5",
        "1.",
        "0b01",
        "08",
        "caf\u{e9}",
        "\\u0061b",
        "a\\u{62}",
        "$_",
    ] {
        let read = read(text);
        assert_eq!(
            (read.gaps(), read.tokens.end[0] as usize),
            (0, text.len()),
            "{text}"
        );
    }
    assert_eq!(read("a?.5:b").list()[1], "Operator:?");
    assert_eq!(read("#!/usr/bin/env node\na").list(), ["Name:a"]);
    assert_eq!(read("\u{feff}a\u{a0}b").list(), ["Name:a", "Name:b"]);
}

#[test]
fn bytes_that_are_no_text_are_an_error_in_code_only() {
    let reads = |text: &[u8]| try_read(SourceLanguage::TypeScript, text).map(|read| read.gaps());
    assert_eq!(reads(b"a\xff"), Err(Reason::NotText));
    assert_eq!(reads(b"a \xc3("), Err(Reason::NotText));
    assert_eq!(reads(b"\xf0\x9f"), Err(Reason::NotText));
    assert_eq!(reads(b"a // \xff\n"), Ok(0));
    assert_eq!(reads(b"a = '\xff'"), Ok(0));
    assert_eq!(reads(b"a = `\xff${b}\xff` /* \xff */"), Ok(0));
}

#[test]
fn a_file_with_too_many_tokens_is_too_large() {
    let text = ";".repeat(2_000_001);
    let read = try_read(SourceLanguage::TypeScript, text.as_bytes());
    assert_eq!(read.map(|read| read.gaps()), Err(Reason::TooLarge));
}

#[test]
fn an_empty_file_has_only_its_end() {
    let read = read("");
    assert_eq!(
        (read.tokens.kind, read.tree.nodes.len()),
        (vec![TokenKind::End], 0)
    );
    assert_eq!(Tokens::default().len(), 0);
}
