//! How much there is to read in a written type.

use crate::engine::facts::SourceLanguage;

/// The depth in brackets of each name, summed. A path such as `std::io::Result` is one name, and a
/// text in quotes is one too.
///
/// The parts of `{ name: type; … }` are read one by one, so only the largest one counts. Words that
/// only say how a value is held, the names of the parts, the lifetimes and attributes of Rust, the
/// tags of Go and what `Annotated` of Python adds say nothing more to read, so they count nothing.
pub(in crate::measures) fn weight(text: &str, language: SourceLanguage) -> u64 {
    let is_python = language == SourceLanguage::Python;
    // Quotes around a type of Python only delay it. Those two hold real texts.
    let has_texts = ["Literal", "Annotated"]
        .iter()
        .any(|name| text.contains(name));
    if is_python && !has_texts && text.contains(QUOTES) {
        return weight_of(&text.replace(QUOTES, ""), language);
    }
    weight_of(text, language)
}

const QUOTES: [char; 2] = ['"', '\''];

fn weight_of(text: &str, language: SourceLanguage) -> u64 {
    let mut open: Vec<Level> = Vec::new();
    let mut level = Level::default();
    let mut rest = text;
    while let Some(sign) = rest.chars().next() {
        let depth = open.len() as u64 + 1;
        let length = match sign {
            '(' | '[' | '{' | '<' => {
                let before = &text[..text.len() - rest.len()];
                let inside = Level {
                    kind: match sign {
                        '{' => Kind::Parts,
                        _ if before.ends_with("Annotated") => Kind::Annotated,
                        _ => Kind::Names,
                    },
                    ..Level::default()
                };
                open.push(std::mem::replace(&mut level, inside));
                1
            }
            '#' if language == SourceLanguage::Rust => attribute(rest),
            // `->` and `=>` close nothing.
            '-' | '=' if rest[1..].starts_with('>') => 2,
            ')' | ']' | '}' | '>' => {
                if let Some(around) = open.pop() {
                    level = around.with(level.whole());
                }
                1
            }
            '\'' if language == SourceLanguage::Rust => 1 + word(&rest[1..]),
            // Behind the type stands what tools read.
            ',' if level.kind == Kind::Annotated => until_closed(rest),
            '\'' | '"' | '`' => {
                // In Go it is the tag of a field.
                if language != SourceLanguage::Go {
                    level = level.with(depth);
                }
                quoted(rest, sign)
            }
            _ if is_part(sign) => {
                let length = path(rest);
                let (name, behind) = rest.split_at(length);
                let is_label = if language == SourceLanguage::Go {
                    is_go_label(name, behind, &level)
                } else {
                    is_label(behind, language)
                };
                if is_label {
                    level = level.next_part();
                    // Behind `a` of `a, b type` the next name is another one.
                    level.is_named = !behind.starts_with(',');
                } else if !is_silent(name, language) {
                    level = level.with(depth);
                    level.is_named &= is_go_word(name);
                }
                length
            }
            _ => sign.len_utf8(),
        };
        rest = rest.get(length..).unwrap_or_default();
    }
    while let Some(around) = open.pop() {
        level = around.with(level.whole());
    }
    level.whole()
}

/// What stands between two brackets.
#[derive(Clone, Copy, Default)]
struct Level {
    sum: u64,
    /// The largest part that has ended.
    largest: u64,
    kind: Kind,
    /// The name of a part came, and its type did not yet.
    is_named: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Names,
    /// `{…}`, whose parts are read one by one.
    Parts,
    /// `Annotated[…]` of Python: a type, and then what tools read.
    Annotated,
}

impl Level {
    fn with(self, more: u64) -> Self {
        Self {
            sum: self.sum.saturating_add(more),
            ..self
        }
    }

    fn next_part(self) -> Self {
        if self.kind != Kind::Parts {
            return self;
        }
        Self {
            sum: 0,
            largest: self.whole(),
            ..self
        }
    }

    fn whole(self) -> u64 {
        self.largest.max(self.sum)
    }
}

/// The length of `#[…]`, or of the `#` alone. The parts of a variant can have them.
fn attribute(text: &str) -> usize {
    if !text[1..].trim_start().starts_with('[') {
        return 1;
    }
    let start = text.find('[').map_or(text.len(), |at| at + 1);
    // With the bracket that closes it.
    text.len().min(start + until_closed(&text[start..]) + 1)
}

/// The length up to the bracket that closes what is open around `text`.
fn until_closed(text: &str) -> usize {
    let mut depth = 0_usize;
    let mut at = 0;
    while let Some(sign) = text[at..].chars().next() {
        at += match sign {
            '"' => quoted(&text[at..], sign),
            ']' if depth == 0 => return at,
            ']' => {
                depth -= 1;
                1
            }
            '[' => {
                depth += 1;
                1
            }
            _ => sign.len_utf8(),
        };
    }
    text.len()
}

/// The length of the text in quotes that starts here.
fn quoted(text: &str, quote: char) -> usize {
    let mut is_escaped = false;
    for (at, sign) in text.char_indices().skip(1) {
        if sign == quote && !is_escaped {
            return at + 1;
        }
        is_escaped = sign == '\\' && !is_escaped;
    }
    text.len()
}

fn is_part(sign: char) -> bool {
    sign.is_alphanumeric() || matches!(sign, '_' | '$')
}

fn word(text: &str) -> usize {
    text.find(|sign| !is_part(sign)).unwrap_or(text.len())
}

/// The length of the names that `.` and `::` join, with the spaces that stand around those.
fn path(text: &str) -> usize {
    let mut length = word(text);
    loop {
        let rest = &text[length..];
        let bare = rest.trim_start();
        let Some(next) = bare.strip_prefix("::").or_else(|| bare.strip_prefix('.')) else {
            return length;
        };
        let next = next.trim_start();
        let own = word(next);
        if own == 0 {
            return length;
        }
        length = text.len() - next.len() + own;
    }
}

fn is_silent(name: &str, language: SourceLanguage) -> bool {
    match language {
        SourceLanguage::Rust => matches!(name, "mut" | "dyn" | "impl" | "const" | "for" | "as"),
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            matches!(
                name,
                "readonly" | "keyof" | "typeof" | "is" | "asserts" | "infer"
            )
        }
        SourceLanguage::Python | SourceLanguage::Go => false,
    }
}

fn is_go_word(name: &str) -> bool {
    matches!(name, "chan" | "func" | "interface" | "map" | "struct")
}

/// A name of a parameter, field or method: `name type`, `a, b type` between `{}`, and `Get(…)`.
fn is_go_label(name: &str, behind: &str, level: &Level) -> bool {
    if is_go_word(name) {
        return false;
    }
    let starts = |sign: char| is_part(sign) || matches!(sign, '*' | '[' | '(' | '<' | '.');
    behind.starts_with('(')
        || (behind.starts_with(',') && level.kind == Kind::Parts)
        || (!level.is_named
            && behind
                .strip_prefix(' ')
                .is_some_and(|own| own.starts_with(starts)))
}

/// `name: type` and `name?: type`. Only Rust and TypeScript name parts inside of a type that way.
fn is_label(behind: &str, language: SourceLanguage) -> bool {
    if language == SourceLanguage::Python {
        return false;
    }
    let behind = behind.trim_start();
    let behind = behind.strip_prefix('?').unwrap_or(behind).trim_start();
    behind.starts_with(':') && !behind.starts_with("::")
}
