//! The lexer for Rust.

use super::super::Fuel;
use super::super::answer::Reason;
use super::super::facts::{Operator, SourceLanguage, TokenKind, Tokens};
use super::{LineBreaks, Scanner};

/// The words that mean something only in some places. A name among them has its position here as its
/// number, and `tree/rust/words.rs` gives those numbers names.
pub(in crate::engine) const WORDS: &[&str] = &[
    "_",
    "union",
    "macro_rules",
    "macro",
    "auto",
    "default",
    "safe",
    "raw",
    "try",
    "gen",
    "yield",
    "box",
    "cfg",
    "all",
    "test",
    "bench",
    "rstest",
    "test_case",
    "wasm_bindgen_test",
    "vec",
    "assert",
    "debug_assert",
    "assert_eq",
    "assert_ne",
    "debug_assert_eq",
    "debug_assert_ne",
    "path",
];

/// What a byte starts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Space,
    Name,
    Digit,
    Quote,
    DoubleQuote,
    Slash,
    /// A byte of a character outside of ASCII.
    Wide,
    Other,
}

const CLASSES: [Class; 256] = {
    let mut classes = [Class::Other; 256];
    let mut byte = 0_u8;
    loop {
        classes[byte as usize] = match byte {
            b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c => Class::Space,
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => Class::Name,
            b'0'..=b'9' => Class::Digit,
            b'\'' => Class::Quote,
            b'"' => Class::DoubleQuote,
            b'/' => Class::Slash,
            0x80.. => Class::Wide,
            _ => Class::Other,
        };
        if byte == u8::MAX {
            break;
        }
        byte += 1;
    }
    classes
};

fn class(byte: u8) -> Class {
    CLASSES[usize::from(byte)]
}

/// See [`tokens`](super::tokens).
pub(super) fn tokens(text: &[u8], fuel: &mut Fuel, into: &mut Tokens) -> Result<(), Reason> {
    let mut scanner = Scanner::new(SourceLanguage::Rust, text, WORDS, fuel, into)?;
    scanner.fuel().draw(text.len() as u64)?;
    if std::str::from_utf8(text).is_err() {
        return Err(Reason::NotText);
    }
    first_line(&mut scanner)?;
    while let Some(byte) = scanner.peek() {
        match class(byte) {
            Class::Space => {
                scanner.take_while(|next| class(next) == Class::Space)?;
            }
            Class::Name => word(&mut scanner, byte)?,
            Class::Digit => number(&mut scanner)?,
            Class::Quote => quote(&mut scanner)?,
            Class::DoubleQuote => {
                let start = scanner.place();
                text_literal(&mut scanner, start)?;
            }
            Class::Slash if scanner.ahead(1) == Some(b'/') => {
                let start = scanner.place();
                scanner.skip_line()?;
                scanner.comment(start);
            }
            Class::Slash if scanner.ahead(1) == Some(b'*') => block_comment(&mut scanner)?,
            Class::Wide => wide(&mut scanner)?,
            Class::Slash | Class::Other => {
                if scanner.operator()?.is_none() {
                    scanner.unknown_byte()?;
                }
            }
        }
    }
    scanner.finish()
}

/// The line that tells a system which program runs the file: `#!` without a `[` behind it.
fn first_line(scanner: &mut Scanner<'_>) -> Result<(), Reason> {
    let Some(rest) = scanner.rest().strip_prefix(b"#!") else {
        return Ok(());
    };
    let spaces = rest.iter().take_while(|&&byte| class(byte) == Class::Space);
    let spaces = spaces.count();
    scanner.fuel().draw(spaces as u64)?;
    if rest.get(spaces) == Some(&b'[') {
        return Ok(());
    }
    let start = scanner.place();
    scanner.skip_line()?;
    scanner.comment(start);
    Ok(())
}

/// A name, a keyword or a literal that starts with a letter, such as `r"..."` and `b'x'`.
fn word(scanner: &mut Scanner<'_>, first: u8) -> Result<(), Reason> {
    let start = scanner.place();
    if matches!(first, b'r' | b'b' | b'c') {
        match (first, scanner.ahead(1), scanner.ahead(2)) {
            (b'r', Some(b'#'), Some(next)) if starts_name(next) => {
                scanner.bump(2)?;
                name_end(scanner)?;
                return scanner.name(TokenKind::Name, start, start + 2);
            }
            (b'r', Some(b'"' | b'#'), _) => {
                scanner.bump(1)?;
                return raw_text(scanner, start);
            }
            (b'b' | b'c', Some(b'r'), Some(b'"' | b'#')) => {
                scanner.bump(2)?;
                return raw_text(scanner, start);
            }
            (b'b' | b'c', Some(b'"'), _) => {
                scanner.bump(1)?;
                return text_literal(scanner, start);
            }
            (b'b', Some(b'\''), _) => {
                scanner.bump(1)?;
                if !character(scanner, start)? {
                    scanner.bump(1)?;
                    scanner.gap(start, Reason::UnknownForm);
                }
                return Ok(());
            }
            _ => {}
        }
    }
    name_end(scanner)?;
    scanner.word(start)
}

/// A letter, `_` or any character outside of ASCII. The compiler refuses the few of those that
/// are no letters, so they need no table here.
fn starts_name(byte: u8) -> bool {
    matches!(class(byte), Class::Name | Class::Wide)
}

fn name_end(scanner: &mut Scanner<'_>) -> Result<(), Reason> {
    let in_name = |byte| matches!(class(byte), Class::Name | Class::Digit);
    loop {
        scanner.take_while(in_name)?;
        match scanner.peek() {
            Some(byte) if class(byte) == Class::Wide => {
                let next = character_here(scanner, 0);
                if next.is_none_or(is_space) {
                    return Ok(());
                }
                scanner.bump(next.map_or(1, char::len_utf8))?;
            }
            _ => return Ok(()),
        }
    }
}

/// The character `offset` bytes after the next one.
fn character_here(scanner: &Scanner<'_>, offset: usize) -> Option<char> {
    let rest = scanner.rest().get(offset..)?;
    let bytes = rest.get(..rest.len().min(4))?;
    // The end of these four bytes can cut the character after the first one.
    bytes.utf8_chunks().next()?.valid().chars().next()
}

/// The spaces of Rust outside of ASCII.
fn is_space(character: char) -> bool {
    matches!(
        character,
        '\u{85}' | '\u{200e}' | '\u{200f}' | '\u{2028}' | '\u{2029}'
    )
}

/// A name, a space or an unknown character that is not in ASCII.
fn wide(scanner: &mut Scanner<'_>) -> Result<(), Reason> {
    let start = scanner.place();
    match character_here(scanner, 0) {
        Some(next) if is_space(next) => scanner.bump(next.len_utf8()),
        Some(next) if next.is_alphabetic() => {
            name_end(scanner)?;
            scanner.word(start)
        }
        next => {
            scanner.bump(next.map_or(1, char::len_utf8))?;
            scanner.gap(start, Reason::UnknownForm);
            Ok(())
        }
    }
}

fn number(scanner: &mut Scanner<'_>) -> Result<(), Reason> {
    let start = scanner.place();
    let has_base =
        scanner.peek() == Some(b'0') && matches!(scanner.ahead(1), Some(b'x' | b'o' | b'b'));
    // `x.0.1` are two fields and not the number 0.1.
    let is_field = {
        let tokens = scanner.tokens();
        tokens.kind.last() == Some(&TokenKind::Operator)
            && tokens.value.last() == Some(&Operator::Dot.code())
    };
    let is_digit = |byte| class(byte) == Class::Digit || byte == b'_';
    scanner.take_while(is_digit)?;
    if !has_base && !is_field {
        let after_dot = scanner.ahead(1);
        let is_fraction = scanner.peek() == Some(b'.')
            && !after_dot.is_some_and(|next| next == b'.' || starts_name(next));
        if is_fraction {
            scanner.bump(1)?;
            scanner.take_while(is_digit)?;
        }
        if matches!(scanner.peek(), Some(b'e' | b'E')) {
            let has_sign = matches!(scanner.ahead(1), Some(b'+' | b'-'));
            let first = scanner.ahead(1 + usize::from(has_sign));
            if first.is_some_and(is_digit) {
                scanner.bump(2)?;
            }
        }
    }
    // The other digits and the type, as in `0xffu8`.
    name_end(scanner)?;
    scanner.emit(TokenKind::Number, 0, start)
}

/// A text from its first `"`. The token begins at `start`.
fn text_literal(scanner: &mut Scanner<'_>, start: u32) -> Result<(), Reason> {
    scanner.bump(1)?;
    if scanner.quoted(b'"', LineBreaks::Pass)? {
        return end_text(scanner, start);
    }
    no_text(scanner, start);
    Ok(())
}

/// Writes a text that has its end. It can carry a type like a number, which only macros take.
fn end_text(scanner: &mut Scanner<'_>, start: u32) -> Result<(), Reason> {
    text_names(scanner, start)?;
    name_end(scanner)?;
    scanner.emit(TokenKind::Text, 0, start)
}

/// Writes the names that a text uses when a macro formats it: `"{count:>width$}"`.
fn text_names(scanner: &mut Scanner<'_>, start: u32) -> Result<(), Reason> {
    let text = scanner.read_since(start);
    // The bytes of `b"{a}"` and `c"{a}"` are no format.
    if matches!(text.first(), Some(b'b' | b'c')) || !text.contains(&b'{') {
        return Ok(());
    }
    // Each byte is looked at a few times at most: a part ends where the next one starts.
    scanner.fuel().draw(text.len() as u64)?;
    let next = |from: usize, fits: fn(u8) -> bool| {
        let rest = text.get(from..).unwrap_or_default();
        let found = rest.iter().position(|&byte| fits(byte));
        found.map_or(text.len(), |found| from + found)
    };
    let mut place = 0;
    loop {
        let open = next(place, |byte| byte == b'{');
        if open == text.len() {
            return Ok(());
        }
        place = open + 1;
        if text.get(place) == Some(&b'{') {
            // Two of them stand for one that is written.
            place += 1;
            continue;
        }
        if text[..open].ends_with(b"\\u") {
            continue;
        }
        let end = next(place, |byte| matches!(byte, b'{' | b'}'));
        let mut is_first = true;
        while place < end {
            let is_raw = text[place..end].starts_with(b"r#");
            let first = place + if is_raw { 2 } else { 0 };
            let last = next(first, |byte| {
                !starts_name(byte) && class(byte) != Class::Digit
            })
            .min(end);
            let behind = next(last, |byte| byte != b' ').min(end);
            // The value itself, or a width or precision such as `width$`.
            let is_used = if is_first {
                behind == end || text[behind] == b':'
            } else {
                text.get(last) == Some(&b'$')
            };
            let is_name = first < last && class(text[first]) != Class::Digit;
            if is_used && is_name && &text[first..last] != b"_" {
                // A file has at most 8 MiB.
                let byte = |inside: usize| start + u32::try_from(inside).unwrap_or(u32::MAX);
                scanner.text_name(byte(first), byte(last));
            }
            is_first = false;
            place = last.max(place) + 1;
        }
        place = end;
    }
}

/// The text from `start` to here has no end, or it is none.
fn no_text(scanner: &mut Scanner<'_>, start: u32) {
    scanner.gap(start, Reason::UnknownForm);
}

/// A text without escapes, from its first `#` or `"`: it ends at a `"` with as many `#`.
fn raw_text(scanner: &mut Scanner<'_>, start: u32) -> Result<(), Reason> {
    let marks = scanner.take_while(|byte| byte == b'#')?;
    if scanner.peek() != Some(b'"') {
        no_text(scanner, start);
        return Ok(());
    }
    scanner.bump(1)?;
    loop {
        scanner.take_while(|byte| byte != b'"')?;
        if scanner.peek().is_none() {
            no_text(scanner, start);
            return Ok(());
        }
        scanner.bump(1)?;
        let mut found = 0;
        while found < marks && scanner.peek() == Some(b'#') {
            scanner.bump(1)?;
            found += 1;
        }
        if found == marks {
            return end_text(scanner, start);
        }
    }
}

/// A character, a lifetime or a label.
fn quote(scanner: &mut Scanner<'_>) -> Result<(), Reason> {
    let start = scanner.place();
    if character(scanner, start)? {
        return Ok(());
    }
    if !scanner.ahead(1).is_some_and(starts_name) {
        return scanner.unknown_byte();
    }
    let is_raw = scanner.ahead(1) == Some(b'r')
        && scanner.ahead(2) == Some(b'#')
        && scanner.ahead(3).is_some_and(starts_name);
    let mark = if is_raw { 3 } else { 1 };
    scanner.bump(mark)?;
    name_end(scanner)?;
    if scanner.peek() == Some(b'\'') {
        // `'ab'` is neither of them.
        scanner.bump(1)?;
        scanner.gap(start, Reason::UnknownForm);
        return Ok(());
    }
    let name_start = start + if is_raw { 3 } else { 1 };
    scanner.name(TokenKind::Lifetime, start, name_start)
}

/// Moves over `'x'` or `'\n'` when it stands here.
fn character(scanner: &mut Scanner<'_>, start: u32) -> Result<bool, Reason> {
    let Some(first) = character_here(scanner, 1) else {
        return Ok(false);
    };
    if first == '\\' {
        scanner.bump(1)?;
        if scanner.quoted(b'\'', LineBreaks::Stop)? {
            end_text(scanner, start)?;
        } else {
            no_text(scanner, start);
        }
        return Ok(true);
    }
    let length = first.len_utf8();
    if matches!(first, '\'' | '\n') || scanner.ahead(1 + length) != Some(b'\'') {
        return Ok(false);
    }
    scanner.bump(length + 2)?;
    end_text(scanner, start)?;
    Ok(true)
}

/// A comment between `/*` and `*/`. Another one can stand inside.
fn block_comment(scanner: &mut Scanner<'_>) -> Result<(), Reason> {
    let start = scanner.place();
    scanner.bump(2)?;
    let mut depth = 1_u32;
    while depth > 0 {
        scanner.take_while(|byte| byte != b'*' && byte != b'/')?;
        match (scanner.peek(), scanner.ahead(1)) {
            (None, _) => {
                scanner.gap(start, Reason::UnknownForm);
                return Ok(());
            }
            (Some(b'*'), Some(b'/')) => {
                scanner.bump(2)?;
                depth -= 1;
            }
            (Some(b'/'), Some(b'*')) => {
                scanner.bump(2)?;
                depth += 1;
            }
            _ => scanner.bump(1)?,
        }
    }
    scanner.comment(start);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &[u8]) -> Result<Tokens, Reason> {
        let mut into = Tokens::default();
        tokens(text, &mut Fuel::for_text(text.len()), &mut into)?;
        Ok(into)
    }

    /// Each token as a letter for its kind and its text.
    fn shown(text: &str) -> Vec<String> {
        let tokens = read(text.as_bytes()).unwrap();
        let last = tokens.len() - 1;
        (0..last)
            .zip(0..)
            .map(|(index, token)| {
                let letters = [
                    (TokenKind::Name, "n"),
                    (TokenKind::Keyword, "k"),
                    (TokenKind::Number, "1"),
                    (TokenKind::Text, "t"),
                    (TokenKind::Lifetime, "l"),
                    (TokenKind::Operator, "o"),
                ];
                let is_same = |(kind, _): &&(TokenKind, &str)| *kind == tokens.kind[index];
                let kind = letters.iter().find(is_same).unwrap().1;
                let word = tokens.text(token, text.as_bytes());
                format!("{kind}:{}", String::from_utf8_lossy(word))
            })
            .collect()
    }

    #[test]
    fn texts_and_characters_keep_their_ends() {
        assert_eq!(
            shown(r###"r"a\" r#"b"c"# br##"d"#e"## b"f\"" c"g" b'h' '\'' '"' '\u{1f}' "i"j"###),
            [
                r#"t:r"a\""#,
                r##"t:r#"b"c"#"##,
                r###"t:br##"d"#e"##"###,
                r#"t:b"f\"""#,
                r#"t:c"g""#,
                "t:b'h'",
                r"t:'\''",
                "t:'\"'",
                r"t:'\u{1f}'",
                r#"t:"i"j"#
            ]
        );
        assert_eq!(
            shown("'\u{e9}' '\u{1f600}'"),
            ["t:'\u{e9}'", "t:'\u{1f600}'"]
        );
    }

    #[test]
    fn lifetimes_and_raw_names_leave_out_their_mark() {
        assert_eq!(
            shown("'a 'static: 'r#b r#type type"),
            ["l:'a", "l:'static", "o::", "l:'r#b", "n:r#type", "k:type"]
        );
        let text = b"a 'a r#a 'r#a";
        let tokens = read(text).unwrap();
        assert!(
            tokens.value[..4]
                .iter()
                .all(|&value| value == tokens.value[0])
        );
    }

    #[test]
    fn numbers_end_where_a_field_or_range_starts() {
        assert_eq!(
            shown("1.5e-3f32 0xE+1 1..2 1.max 2. 3e4 x.0.1 0b1_0u8 1.0.a"),
            [
                "1:1.5e-3f32",
                "1:0xE",
                "o:+",
                "1:1",
                "1:1",
                "o:..",
                "1:2",
                "1:1",
                "o:.",
                "n:max",
                "1:2.",
                "1:3e4",
                "n:x",
                "o:.",
                "1:0",
                "o:.",
                "1:1",
                "1:0b1_0u8",
                "1:1.0",
                "o:.",
                "n:a"
            ]
        );
    }

    #[test]
    fn comments_nest_and_the_first_line_can_be_for_the_system() {
        let comments = |text: &str| -> Vec<String> {
            let tokens = read(text.as_bytes()).unwrap();
            assert_eq!(tokens.gaps, []);
            let comments = tokens.comments.iter();
            comments
                .map(|comment| text[comment.start as usize..comment.end as usize].to_owned())
                .collect()
        };
        assert_eq!(
            comments("/* a /* b */ c */ d // e\r\n/**/ /*/ f */"),
            ["/* a /* b */ c */", "// e", "/**/", "/*/ f */"]
        );
        assert_eq!(comments("#!/usr/bin/env run\nfn"), ["#!/usr/bin/env run"]);
        assert_eq!(comments("#! [a]").len(), 0);
    }

    #[test]
    fn what_has_no_end_is_a_gap() {
        for text in [
            "a \"b",
            "a r#\"b\"",
            "a /* b",
            "a 'bc'",
            "a b'",
            "a r##",
            "a '",
            "a \u{2192}",
        ] {
            let tokens = read(text.as_bytes()).unwrap();
            assert_eq!(tokens.gaps.len(), 1, "{text}");
            let gap = tokens.gaps[0];
            assert_eq!((gap.start, gap.end as usize), (2, text.len()), "{text}");
            assert_eq!(gap.reason, Reason::UnknownForm);
        }
    }

    #[test]
    fn other_encodings_and_large_files_are_refused() {
        assert_eq!(read(b"// \xff").err(), Some(Reason::NotText));
        assert_eq!(read(b"\"\xc3\"").err(), Some(Reason::NotText));
        assert_eq!(
            read(&vec![b' '; (8 << 20) + 1]).err(),
            Some(Reason::TooLarge)
        );
        assert_eq!(read(&b";".repeat(2_000_001)).err(), Some(Reason::TooLarge));
        let short = tokens(b"fn a", &mut Fuel::new(5), &mut Tokens::default());
        assert_eq!(short, Err(Reason::OutOfFuel));
        let marked = read(b"\xef\xbb\xbffn").unwrap();
        assert_eq!((marked.start[0], marked.gaps.len()), (3, 0));
        // The compiler takes these as spaces.
        assert_eq!(shown("a\u{85}b\u{2028}c\u{b}d").len(), 4);
    }
}
