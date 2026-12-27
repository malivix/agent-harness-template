//! The scanner under a toy language: names, numbers, `"text"`, `# comment` and operators.

use super::super::answer::Reason;
use super::super::facts::{Keyword, Operator, SourceLanguage, TokenKind, Tokens};
use super::super::{Fuel, LineBreaks, Scanner};
use crate::fixture::Random;

fn scan(text: &[u8], fuel: &mut Fuel, tokens: &mut Tokens) -> Result<(), Reason> {
    let mut scanner = Scanner::new(SourceLanguage::Rust, text, &["union"], fuel, tokens)?;
    while let Some(byte) = scanner.peek() {
        let start = scanner.place();
        match byte {
            b' ' | b'\n' | b'\r' => scanner.bump(1)?,
            b'#' => {
                scanner.skip_line()?;
                scanner.comment(start);
            }
            b'"' => {
                scanner.bump(1)?;
                if scanner.quoted(b'"', LineBreaks::Pass)? {
                    scanner.emit(TokenKind::Text, 0, start)?;
                } else {
                    scanner.gap(start, Reason::UnknownForm);
                }
            }
            b'0'..=b'9' => {
                scanner.take_while(|next| next.is_ascii_digit())?;
                scanner.emit(TokenKind::Number, 0, start)?;
            }
            _ if byte.is_ascii_alphabetic() => {
                scanner.take_while(|next| next.is_ascii_alphanumeric())?;
                scanner.word(start)?;
            }
            _ => {
                if scanner.operator()?.is_none() {
                    scanner.unknown_byte()?;
                }
            }
        }
    }
    scanner.finish()
}

fn tokens(text: &str) -> Tokens {
    let mut tokens = Tokens::default();
    let mut fuel = Fuel::for_text(text.len());
    scan(text.as_bytes(), &mut fuel, &mut tokens).unwrap();
    tokens
}

#[test]
fn it_tells_words_names_and_operators_apart() {
    use TokenKind::{End, Name, Number, Operator as Sign};

    let text = "fn union x1 >>= 12";
    let tokens = tokens(text);
    let kinds = [TokenKind::Keyword, Name, Name, Sign, Number, End];
    assert_eq!(tokens.kind, kinds);
    let values = [
        Keyword::Fn.code(),
        0,
        1,
        Operator::ShiftRightEqual.code(),
        0,
        0,
    ];
    assert_eq!(tokens.value, values);
    assert_eq!(tokens.names.text(1, text.as_bytes()), b"x1");
    assert_eq!(tokens.text(3, text.as_bytes()), b">>=");
}

#[test]
fn it_marks_line_breaks_and_finds_lines() {
    let tokens = tokens("a b\r\nc \"x\ny\" d # e\n\nf");
    assert_eq!(tokens.flags, [0, 0, 1, 0, 0, 1, 0]);
    let mut lines = tokens.line_reader();
    let found: Vec<u32> = tokens.start.iter().map(|&start| lines.at(start)).collect();
    assert_eq!(found, [1, 1, 2, 2, 3, 5, 5]);
    let searched: Vec<u32> = tokens
        .start
        .iter()
        .map(|&start| tokens.line_of(start))
        .collect();
    assert_eq!(found, searched);
}

#[test]
fn brackets_find_their_partner() {
    let none = Tokens::NONE;
    assert_eq!(tokens("([x])").mate, [4, 3, none, 1, 0, none]);
    // A bracket too many has no partner, and one that was left open gives way.
    assert_eq!(tokens(")(]").mate, [none, none, none, none]);
    assert_eq!(tokens("([)]").mate, [2, none, 0, none, none]);
}

#[test]
fn templates_are_paired_like_brackets() {
    let text = b"`{`";
    let (mut tokens, mut fuel) = (Tokens::default(), Fuel::for_text(3));
    let mut scanner =
        Scanner::new(SourceLanguage::Script, text, &[], &mut fuel, &mut tokens).unwrap();
    scanner.bump(1).unwrap();
    scanner.open_template(0).unwrap();
    scanner.operator().unwrap();
    let start = scanner.place();
    scanner.bump(1).unwrap();
    scanner.close_template(start).unwrap();
    scanner.finish().unwrap();
    assert_eq!(tokens.mate, [2, Tokens::NONE, 0, Tokens::NONE]);
}

#[test]
fn a_mark_at_the_start_is_skipped() {
    let tokens = tokens("\u{feff}a");
    assert_eq!((tokens.start[0], tokens.end[0]), (3, 4));
    assert_eq!(tokens.flags[0], 0);
}

#[test]
fn limits_end_in_a_reason() {
    let run = |text: &[u8], mut fuel: Fuel| scan(text, &mut fuel, &mut Tokens::default());
    let large = vec![b' '; (8 << 20) + 1];
    assert_eq!(run(&large, Fuel::new(u64::MAX)), Err(Reason::TooLarge));
    let many = b"; ".repeat(2_000_001);
    assert_eq!(run(&many, Fuel::new(u64::MAX)), Err(Reason::TooLarge));
    assert_eq!(run(b"a b c d e f", Fuel::new(5)), Err(Reason::OutOfFuel));
}

/// Any bytes: every one is in a token, a comment, a gap or is a space, and nothing panics.
#[test]
fn every_byte_is_accounted_for() {
    let mut random = Random::new(11);
    let bytes = b"ab1 \n\r#\"\\()[]{}`~$>=<\xff\xc3\xa9";
    let mut tokens = Tokens::default();
    for _ in 0..5_000 {
        let length = random.below(60);
        let text: Vec<u8> = (0..length).map(|_| *random.pick(bytes).unwrap()).collect();
        let mut fuel = Fuel::for_text(text.len());
        assert_eq!(scan(&text, &mut fuel, &mut tokens), Ok(()));
        let spans = tokens
            .start
            .iter()
            .zip(&tokens.end)
            .map(|(&start, &end)| (start, end));
        let mut all: Vec<(u32, u32)> = spans.collect();
        all.extend(
            tokens
                .comments
                .iter()
                .map(|comment| (comment.start, comment.end)),
        );
        all.extend(tokens.gaps.iter().map(|gap| (gap.start, gap.end)));
        all.sort_unstable();
        let mut place = 0;
        for (start, end) in all {
            let between = &text[place as usize..start as usize];
            assert!(between.iter().all(u8::is_ascii_whitespace), "{text:?}");
            place = end;
        }
        assert_eq!(place as usize, text.len());
        assert_eq!(tokens.kind.last(), Some(&TokenKind::End));
        for (token, &mate) in (0..).zip(&tokens.mate) {
            assert!(mate == Tokens::NONE || tokens.mate[mate as usize] == token);
        }
    }
}

#[test]
fn twice_the_text_costs_twice_the_steps() {
    for piece in ["([{", ")]}", "\"a", "# x\n", "ab ", "(]"] {
        let steps = |count: usize| {
            let text = piece.repeat(count);
            let mut fuel = Fuel::for_text(text.len());
            scan(text.as_bytes(), &mut fuel, &mut Tokens::default()).unwrap();
            fuel.spent()
        };
        let (once, twice) = (steps(20_000), steps(40_000));
        assert!(twice * 10 <= once * 22, "{piece}: {once} {twice}");
    }
}
