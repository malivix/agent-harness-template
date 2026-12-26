//! The `Operator` type.

use super::SourceLanguage;

/// The operators, brackets and separators of all languages with a reader, in one table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Operator {
    /// `(`.
    ParenOpen,
    /// `)`.
    ParenClose,
    /// `[`.
    BracketOpen,
    /// `]`.
    BracketClose,
    /// `{`.
    BraceOpen,
    /// `}`.
    BraceClose,
    /// `;`.
    Semicolon,
    /// `,`.
    Comma,
    /// `.`.
    Dot,
    /// `:`.
    Colon,
    /// `?`.
    Question,
    /// `!`.
    Not,
    /// `#`.
    Hash,
    /// `$`.
    Dollar,
    /// `@`.
    At,
    /// `~`.
    Tilde,
    /// `+`.
    Plus,
    /// `-`.
    Minus,
    /// `*`.
    Star,
    /// `/`.
    Slash,
    /// `%`.
    Percent,
    /// `&`.
    BitAnd,
    /// `|`.
    BitOr,
    /// `^`.
    Caret,
    /// `<`.
    Less,
    /// `>`.
    Greater,
    /// `=`.
    Equal,
    /// `::`.
    PathSeparator,
    /// `->`.
    ThinArrow,
    /// `=>`.
    FatArrow,
    /// `==`.
    Same,
    /// `!=`.
    Different,
    /// `<=`.
    LessOrEqual,
    /// `>=`.
    GreaterOrEqual,
    /// `&&`.
    And,
    /// `||`.
    Or,
    /// `??`.
    Coalesce,
    /// `?.`.
    OptionalDot,
    /// `++`.
    Increment,
    /// `--`.
    Decrement,
    /// `**`.
    Power,
    /// `//`.
    FloorDivide,
    /// `:=`.
    Define,
    /// `<-`.
    Channel,
    /// `&^`.
    AndNot,
    /// `<<`.
    ShiftLeft,
    /// `>>`.
    ShiftRight,
    /// `..`.
    Range,
    /// `+=`.
    PlusEqual,
    /// `-=`.
    MinusEqual,
    /// `*=`.
    StarEqual,
    /// `/=`.
    SlashEqual,
    /// `%=`.
    PercentEqual,
    /// `&=`.
    BitAndEqual,
    /// `|=`.
    BitOrEqual,
    /// `^=`.
    CaretEqual,
    /// `@=`.
    AtEqual,
    /// `<<=`.
    ShiftLeftEqual,
    /// `>>=`.
    ShiftRightEqual,
    /// `...`.
    Ellipsis,
    /// `..=`.
    RangeInclusive,
    /// `===`.
    SameStrict,
    /// `!==`.
    DifferentStrict,
    /// `>>>`.
    ShiftRightZero,
    /// `**=`.
    PowerEqual,
    /// `//=`.
    FloorDivideEqual,
    /// `&&=`.
    AndEqual,
    /// `||=`.
    OrEqual,
    /// `??=`.
    CoalesceEqual,
    /// `&^=`.
    AndNotEqual,
    /// `>>>=`.
    ShiftRightZeroEqual,
}

const RUST: u8 = 1;
const PYTHON: u8 = 2;
const SCRIPT: u8 = 4;
const GO: u8 = 8;
const ALL: u8 = RUST | PYTHON | SCRIPT | GO;

/// The text of each one, in the order of the codes.
const TEXTS: [&str; 71] = [
    "(", ")", "[", "]", "{", "}", ";", ",", ".", ":", "?", "!", "#", "$", "@", "~", "+", "-", "*",
    "/", "%", "&", "|", "^", "<", ">", "=", "::", "->", "=>", "==", "!=", "<=", ">=", "&&", "||",
    "??", "?.", "++", "--", "**", "//", ":=", "<-", "&^", "<<", ">>", "..", "+=", "-=", "*=", "/=",
    "%=", "&=", "|=", "^=", "@=", "<<=", ">>=", "...", "..=", "===", "!==", ">>>", "**=", "//=",
    "&&=", "||=", "??=", "&^=", ">>>=",
];

impl Operator {
    /// Every operator, in the order of its code.
    pub const ALL: &[Self] = &[
        Self::ParenOpen,
        Self::ParenClose,
        Self::BracketOpen,
        Self::BracketClose,
        Self::BraceOpen,
        Self::BraceClose,
        Self::Semicolon,
        Self::Comma,
        Self::Dot,
        Self::Colon,
        Self::Question,
        Self::Not,
        Self::Hash,
        Self::Dollar,
        Self::At,
        Self::Tilde,
        Self::Plus,
        Self::Minus,
        Self::Star,
        Self::Slash,
        Self::Percent,
        Self::BitAnd,
        Self::BitOr,
        Self::Caret,
        Self::Less,
        Self::Greater,
        Self::Equal,
        Self::PathSeparator,
        Self::ThinArrow,
        Self::FatArrow,
        Self::Same,
        Self::Different,
        Self::LessOrEqual,
        Self::GreaterOrEqual,
        Self::And,
        Self::Or,
        Self::Coalesce,
        Self::OptionalDot,
        Self::Increment,
        Self::Decrement,
        Self::Power,
        Self::FloorDivide,
        Self::Define,
        Self::Channel,
        Self::AndNot,
        Self::ShiftLeft,
        Self::ShiftRight,
        Self::Range,
        Self::PlusEqual,
        Self::MinusEqual,
        Self::StarEqual,
        Self::SlashEqual,
        Self::PercentEqual,
        Self::BitAndEqual,
        Self::BitOrEqual,
        Self::CaretEqual,
        Self::AtEqual,
        Self::ShiftLeftEqual,
        Self::ShiftRightEqual,
        Self::Ellipsis,
        Self::RangeInclusive,
        Self::SameStrict,
        Self::DifferentStrict,
        Self::ShiftRightZero,
        Self::PowerEqual,
        Self::FloorDivideEqual,
        Self::AndEqual,
        Self::OrEqual,
        Self::CoalesceEqual,
        Self::AndNotEqual,
        Self::ShiftRightZeroEqual,
    ];

    /// The number that stands in `Tokens::value`.
    #[must_use]
    pub const fn code(self) -> u32 {
        self as u32
    }

    /// The operator with this code.
    #[must_use]
    pub fn from_code(code: u32) -> Option<Self> {
        Self::ALL.get(code as usize).copied()
    }

    /// The operator as written.
    #[must_use]
    pub fn text(self) -> &'static str {
        TEXTS[self as usize]
    }

    /// The longest operator of `language` at the start of `rest`.
    ///
    /// The union of the languages would be wrong: `x<-1` is a channel only in Go, and `??` are
    /// two operators in Rust.
    #[must_use]
    pub fn read(language: SourceLanguage, rest: &[u8]) -> Option<Self> {
        let own = match language {
            SourceLanguage::Rust => RUST,
            SourceLanguage::Python => PYTHON,
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                SCRIPT
            }
            SourceLanguage::Go => GO,
        };
        let is_long = rest.get(1).is_some_and(u8::is_ascii_punctuation);
        let longest = if is_long { rest.len().min(4) } else { 1 };
        (1..=longest).rev().find_map(|length| {
            let (operator, languages) = known(rest.get(..length)?)?;
            (languages & own != 0).then_some(operator)
        })
    }

    /// The bracket that closes this one.
    #[must_use]
    pub fn closed_by(self) -> Option<Self> {
        let pairs = [
            (Self::ParenOpen, Self::ParenClose),
            (Self::BracketOpen, Self::BracketClose),
            (Self::BraceOpen, Self::BraceClose),
        ];
        let pair = pairs.iter().find(|(open, _)| *open == self);
        pair.map(|(_, close)| *close)
    }

    /// True for `)`, `]` and `}`.
    #[must_use]
    pub fn is_closing(self) -> bool {
        matches!(
            self,
            Self::ParenClose | Self::BracketClose | Self::BraceClose
        )
    }
}

/// The operator with this text and the languages that have it.
fn known(text: &[u8]) -> Option<(Operator, u8)> {
    match text.len() {
        1 => short(text),
        2 => two(text),
        _ => long(text),
    }
}

fn short(text: &[u8]) -> Option<(Operator, u8)> {
    Some(match text {
        b"(" => (Operator::ParenOpen, ALL),
        b")" => (Operator::ParenClose, ALL),
        b"[" => (Operator::BracketOpen, ALL),
        b"]" => (Operator::BracketClose, ALL),
        b"{" => (Operator::BraceOpen, ALL),
        b"}" => (Operator::BraceClose, ALL),
        b";" => (Operator::Semicolon, ALL),
        b"," => (Operator::Comma, ALL),
        b"." => (Operator::Dot, ALL),
        b":" => (Operator::Colon, ALL),
        b"?" => (Operator::Question, RUST | SCRIPT),
        b"!" => (Operator::Not, ALL),
        b"#" => (Operator::Hash, RUST | SCRIPT),
        b"$" => (Operator::Dollar, RUST),
        b"@" => (Operator::At, RUST | PYTHON | SCRIPT),
        b"~" => (Operator::Tilde, ALL),
        b"+" => (Operator::Plus, ALL),
        b"-" => (Operator::Minus, ALL),
        b"*" => (Operator::Star, ALL),
        b"/" => (Operator::Slash, ALL),
        b"%" => (Operator::Percent, ALL),
        b"&" => (Operator::BitAnd, ALL),
        b"|" => (Operator::BitOr, ALL),
        b"^" => (Operator::Caret, ALL),
        b"<" => (Operator::Less, ALL),
        b">" => (Operator::Greater, ALL),
        b"=" => (Operator::Equal, ALL),
        _ => return None,
    })
}

fn two(text: &[u8]) -> Option<(Operator, u8)> {
    Some(match text {
        b"::" => (Operator::PathSeparator, RUST),
        b"->" => (Operator::ThinArrow, RUST | PYTHON),
        b"=>" => (Operator::FatArrow, RUST | SCRIPT),
        b"==" => (Operator::Same, ALL),
        b"!=" => (Operator::Different, ALL),
        b"<=" => (Operator::LessOrEqual, ALL),
        b">=" => (Operator::GreaterOrEqual, ALL),
        b"&&" => (Operator::And, RUST | SCRIPT | GO),
        b"||" => (Operator::Or, RUST | SCRIPT | GO),
        b"??" => (Operator::Coalesce, SCRIPT),
        b"?." => (Operator::OptionalDot, SCRIPT),
        b"++" => (Operator::Increment, SCRIPT | GO),
        b"--" => (Operator::Decrement, SCRIPT | GO),
        b"**" => (Operator::Power, PYTHON | SCRIPT),
        b"//" => (Operator::FloorDivide, PYTHON),
        b":=" => (Operator::Define, PYTHON | GO),
        b"<-" => (Operator::Channel, GO),
        b"&^" => (Operator::AndNot, GO),
        b"<<" => (Operator::ShiftLeft, ALL),
        b">>" => (Operator::ShiftRight, ALL),
        b".." => (Operator::Range, RUST),
        b"+=" => (Operator::PlusEqual, ALL),
        b"-=" => (Operator::MinusEqual, ALL),
        b"*=" => (Operator::StarEqual, ALL),
        b"/=" => (Operator::SlashEqual, ALL),
        b"%=" => (Operator::PercentEqual, ALL),
        b"&=" => (Operator::BitAndEqual, ALL),
        b"|=" => (Operator::BitOrEqual, ALL),
        b"^=" => (Operator::CaretEqual, ALL),
        b"@=" => (Operator::AtEqual, PYTHON),
        _ => return None,
    })
}

fn long(text: &[u8]) -> Option<(Operator, u8)> {
    Some(match text {
        b"<<=" => (Operator::ShiftLeftEqual, ALL),
        b">>=" => (Operator::ShiftRightEqual, ALL),
        b"..." => (Operator::Ellipsis, ALL),
        b"..=" => (Operator::RangeInclusive, RUST),
        b"===" => (Operator::SameStrict, SCRIPT),
        b"!==" => (Operator::DifferentStrict, SCRIPT),
        b">>>" => (Operator::ShiftRightZero, SCRIPT),
        b"**=" => (Operator::PowerEqual, PYTHON | SCRIPT),
        b"//=" => (Operator::FloorDivideEqual, PYTHON),
        b"&&=" => (Operator::AndEqual, SCRIPT),
        b"||=" => (Operator::OrEqual, SCRIPT),
        b"??=" => (Operator::CoalesceEqual, SCRIPT),
        b"&^=" => (Operator::AndNotEqual, GO),
        b">>>=" => (Operator::ShiftRightZeroEqual, SCRIPT),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_texts_go_both_ways() {
        for (code, &operator) in (0..).zip(Operator::ALL) {
            assert_eq!(operator.code(), code);
            assert_eq!(Operator::from_code(code), Some(operator));
            let found = known(operator.text().as_bytes()).map(|(found, _)| found);
            assert_eq!(found, Some(operator));
        }
        assert_eq!(Operator::from_code(u32::MAX), None);
    }

    #[test]
    fn the_longest_one_of_the_language_wins() {
        use SourceLanguage::{Go, Python, Rust, Script};
        let read = |language, text: &str| Operator::read(language, text.as_bytes());
        assert_eq!(read(Go, "<-1"), Some(Operator::Channel));
        assert_eq!(read(Rust, "<-1"), Some(Operator::Less));
        assert_eq!(read(Rust, "??"), Some(Operator::Question));
        assert_eq!(read(Script, "??="), Some(Operator::CoalesceEqual));
        assert_eq!(read(Script, ">>>=1"), Some(Operator::ShiftRightZeroEqual));
        assert_eq!(read(Python, "//=1"), Some(Operator::FloorDivideEqual));
        assert_eq!(read(Rust, "..=5"), Some(Operator::RangeInclusive));
        assert_eq!(read(Rust, "&&&x"), Some(Operator::And));
        assert_eq!(read(Python, "$"), None);
        assert_eq!(read(Python, ""), None);
    }
}
