//! The `Keyword` type.

use super::SourceLanguage;

/// The reserved words of all languages with a reader, in one table, so that a measure does not
/// need one per language. Words that are reserved only in some places, such as `match` in Python
/// or `type` in TypeScript, are names; see [`FileNames`](super::FileNames).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Keyword {
    /// `and`.
    And,
    /// `as`.
    As,
    /// `assert`.
    Assert,
    /// `async`.
    Async,
    /// `await`.
    Await,
    /// `break`.
    Break,
    /// `case`.
    Case,
    /// `catch`.
    Catch,
    /// `chan`.
    Chan,
    /// `class`.
    Class,
    /// `const`.
    Const,
    /// `continue`.
    Continue,
    /// `crate`.
    Crate,
    /// `debugger`.
    Debugger,
    /// `def`.
    Def,
    /// `default`.
    Default,
    /// `defer`.
    Defer,
    /// `del`.
    Del,
    /// `delete`.
    Delete,
    /// `do`.
    Do,
    /// `dyn`.
    Dyn,
    /// `elif`.
    Elif,
    /// `else`.
    Else,
    /// `enum`.
    Enum,
    /// `except`.
    Except,
    /// `export`.
    Export,
    /// `extends`.
    Extends,
    /// `extern`.
    Extern,
    /// `fallthrough`.
    Fallthrough,
    /// `False`.
    PyFalse,
    /// `false`.
    False,
    /// `finally`.
    Finally,
    /// `fn`.
    Fn,
    /// `for`.
    For,
    /// `from`.
    From,
    /// `func`.
    Func,
    /// `function`.
    Function,
    /// `global`.
    Global,
    /// `go`.
    Go,
    /// `goto`.
    Goto,
    /// `if`.
    If,
    /// `impl`.
    Impl,
    /// `import`.
    Import,
    /// `in`.
    In,
    /// `instanceof`.
    Instanceof,
    /// `interface`.
    Interface,
    /// `is`.
    Is,
    /// `lambda`.
    Lambda,
    /// `let`.
    Let,
    /// `loop`.
    Loop,
    /// `map`.
    Map,
    /// `match`.
    Match,
    /// `mod`.
    Mod,
    /// `move`.
    Move,
    /// `mut`.
    Mut,
    /// `new`.
    New,
    /// `None`.
    PyNone,
    /// `nonlocal`.
    Nonlocal,
    /// `not`.
    Not,
    /// `null`.
    Null,
    /// `or`.
    Or,
    /// `package`.
    Package,
    /// `pass`.
    Pass,
    /// `pub`.
    Pub,
    /// `raise`.
    Raise,
    /// `range`.
    Range,
    /// `ref`.
    Ref,
    /// `return`.
    Return,
    /// `select`.
    Select,
    /// `Self`.
    SelfType,
    /// `self`.
    SelfValue,
    /// `static`.
    Static,
    /// `struct`.
    Struct,
    /// `super`.
    Super,
    /// `switch`.
    Switch,
    /// `this`.
    This,
    /// `throw`.
    Throw,
    /// `trait`.
    Trait,
    /// `True`.
    PyTrue,
    /// `true`.
    True,
    /// `try`.
    Try,
    /// `type`.
    Type,
    /// `typeof`.
    Typeof,
    /// `unsafe`.
    Unsafe,
    /// `use`.
    Use,
    /// `var`.
    Var,
    /// `void`.
    Void,
    /// `where`.
    Where,
    /// `while`.
    While,
    /// `with`.
    With,
    /// `yield`.
    Yield,
}

/// The text of each one, in the order of the codes.
const TEXTS: [&str; 91] = [
    "and",
    "as",
    "assert",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "chan",
    "class",
    "const",
    "continue",
    "crate",
    "debugger",
    "def",
    "default",
    "defer",
    "del",
    "delete",
    "do",
    "dyn",
    "elif",
    "else",
    "enum",
    "except",
    "export",
    "extends",
    "extern",
    "fallthrough",
    "False",
    "false",
    "finally",
    "fn",
    "for",
    "from",
    "func",
    "function",
    "global",
    "go",
    "goto",
    "if",
    "impl",
    "import",
    "in",
    "instanceof",
    "interface",
    "is",
    "lambda",
    "let",
    "loop",
    "map",
    "match",
    "mod",
    "move",
    "mut",
    "new",
    "None",
    "nonlocal",
    "not",
    "null",
    "or",
    "package",
    "pass",
    "pub",
    "raise",
    "range",
    "ref",
    "return",
    "select",
    "Self",
    "self",
    "static",
    "struct",
    "super",
    "switch",
    "this",
    "throw",
    "trait",
    "True",
    "true",
    "try",
    "type",
    "typeof",
    "unsafe",
    "use",
    "var",
    "void",
    "where",
    "while",
    "with",
    "yield",
];

impl Keyword {
    /// Every keyword, in the order of its code.
    pub const ALL: &[Self] = &[
        Self::And,
        Self::As,
        Self::Assert,
        Self::Async,
        Self::Await,
        Self::Break,
        Self::Case,
        Self::Catch,
        Self::Chan,
        Self::Class,
        Self::Const,
        Self::Continue,
        Self::Crate,
        Self::Debugger,
        Self::Def,
        Self::Default,
        Self::Defer,
        Self::Del,
        Self::Delete,
        Self::Do,
        Self::Dyn,
        Self::Elif,
        Self::Else,
        Self::Enum,
        Self::Except,
        Self::Export,
        Self::Extends,
        Self::Extern,
        Self::Fallthrough,
        Self::PyFalse,
        Self::False,
        Self::Finally,
        Self::Fn,
        Self::For,
        Self::From,
        Self::Func,
        Self::Function,
        Self::Global,
        Self::Go,
        Self::Goto,
        Self::If,
        Self::Impl,
        Self::Import,
        Self::In,
        Self::Instanceof,
        Self::Interface,
        Self::Is,
        Self::Lambda,
        Self::Let,
        Self::Loop,
        Self::Map,
        Self::Match,
        Self::Mod,
        Self::Move,
        Self::Mut,
        Self::New,
        Self::PyNone,
        Self::Nonlocal,
        Self::Not,
        Self::Null,
        Self::Or,
        Self::Package,
        Self::Pass,
        Self::Pub,
        Self::Raise,
        Self::Range,
        Self::Ref,
        Self::Return,
        Self::Select,
        Self::SelfType,
        Self::SelfValue,
        Self::Static,
        Self::Struct,
        Self::Super,
        Self::Switch,
        Self::This,
        Self::Throw,
        Self::Trait,
        Self::PyTrue,
        Self::True,
        Self::Try,
        Self::Type,
        Self::Typeof,
        Self::Unsafe,
        Self::Use,
        Self::Var,
        Self::Void,
        Self::Where,
        Self::While,
        Self::With,
        Self::Yield,
    ];

    /// The number that stands in `Tokens::value`.
    #[must_use]
    pub const fn code(self) -> u32 {
        self as u32
    }

    /// The keyword with this code.
    #[must_use]
    pub fn from_code(code: u32) -> Option<Self> {
        Self::ALL.get(code as usize).copied()
    }

    /// The keyword as written.
    #[must_use]
    pub fn text(self) -> &'static str {
        TEXTS[self as usize]
    }

    /// The keyword that `word` is in `language`.
    #[must_use]
    pub fn read(language: SourceLanguage, word: &[u8]) -> Option<Self> {
        // The longest one is `fallthrough`. This keeps long names out of the comparisons.
        if !(2..=11).contains(&word.len()) {
            return None;
        }
        match language {
            SourceLanguage::Rust => rust(word),
            SourceLanguage::Python => python(word),
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                script(word)
            }
            SourceLanguage::Go => go(word),
        }
    }
}

fn rust(word: &[u8]) -> Option<Keyword> {
    Some(match word {
        b"as" => Keyword::As,
        b"async" => Keyword::Async,
        b"await" => Keyword::Await,
        b"break" => Keyword::Break,
        b"const" => Keyword::Const,
        b"continue" => Keyword::Continue,
        b"crate" => Keyword::Crate,
        b"dyn" => Keyword::Dyn,
        b"else" => Keyword::Else,
        b"enum" => Keyword::Enum,
        b"extern" => Keyword::Extern,
        b"false" => Keyword::False,
        b"fn" => Keyword::Fn,
        b"for" => Keyword::For,
        b"if" => Keyword::If,
        b"impl" => Keyword::Impl,
        b"in" => Keyword::In,
        b"let" => Keyword::Let,
        b"loop" => Keyword::Loop,
        b"match" => Keyword::Match,
        b"mod" => Keyword::Mod,
        b"move" => Keyword::Move,
        b"mut" => Keyword::Mut,
        b"pub" => Keyword::Pub,
        b"ref" => Keyword::Ref,
        b"return" => Keyword::Return,
        b"self" => Keyword::SelfValue,
        b"Self" => Keyword::SelfType,
        b"static" => Keyword::Static,
        b"struct" => Keyword::Struct,
        b"super" => Keyword::Super,
        b"trait" => Keyword::Trait,
        b"true" => Keyword::True,
        b"type" => Keyword::Type,
        b"unsafe" => Keyword::Unsafe,
        b"use" => Keyword::Use,
        b"where" => Keyword::Where,
        b"while" => Keyword::While,
        _ => return None,
    })
}

fn python(word: &[u8]) -> Option<Keyword> {
    Some(match word {
        b"False" => Keyword::PyFalse,
        b"None" => Keyword::PyNone,
        b"True" => Keyword::PyTrue,
        b"and" => Keyword::And,
        b"as" => Keyword::As,
        b"assert" => Keyword::Assert,
        b"async" => Keyword::Async,
        b"await" => Keyword::Await,
        b"break" => Keyword::Break,
        b"class" => Keyword::Class,
        b"continue" => Keyword::Continue,
        b"def" => Keyword::Def,
        b"del" => Keyword::Del,
        b"elif" => Keyword::Elif,
        b"else" => Keyword::Else,
        b"except" => Keyword::Except,
        b"finally" => Keyword::Finally,
        b"for" => Keyword::For,
        b"from" => Keyword::From,
        b"global" => Keyword::Global,
        b"if" => Keyword::If,
        b"import" => Keyword::Import,
        b"in" => Keyword::In,
        b"is" => Keyword::Is,
        b"lambda" => Keyword::Lambda,
        b"nonlocal" => Keyword::Nonlocal,
        b"not" => Keyword::Not,
        b"or" => Keyword::Or,
        b"pass" => Keyword::Pass,
        b"raise" => Keyword::Raise,
        b"return" => Keyword::Return,
        b"try" => Keyword::Try,
        b"while" => Keyword::While,
        b"with" => Keyword::With,
        b"yield" => Keyword::Yield,
        _ => return None,
    })
}

fn script(word: &[u8]) -> Option<Keyword> {
    Some(match word {
        b"await" => Keyword::Await,
        b"break" => Keyword::Break,
        b"case" => Keyword::Case,
        b"catch" => Keyword::Catch,
        b"class" => Keyword::Class,
        b"const" => Keyword::Const,
        b"continue" => Keyword::Continue,
        b"debugger" => Keyword::Debugger,
        b"default" => Keyword::Default,
        b"delete" => Keyword::Delete,
        b"do" => Keyword::Do,
        b"else" => Keyword::Else,
        b"enum" => Keyword::Enum,
        b"export" => Keyword::Export,
        b"extends" => Keyword::Extends,
        b"false" => Keyword::False,
        b"finally" => Keyword::Finally,
        b"for" => Keyword::For,
        b"function" => Keyword::Function,
        b"if" => Keyword::If,
        b"import" => Keyword::Import,
        b"in" => Keyword::In,
        b"instanceof" => Keyword::Instanceof,
        b"let" => Keyword::Let,
        b"new" => Keyword::New,
        b"null" => Keyword::Null,
        b"return" => Keyword::Return,
        b"super" => Keyword::Super,
        b"switch" => Keyword::Switch,
        b"this" => Keyword::This,
        b"throw" => Keyword::Throw,
        b"true" => Keyword::True,
        b"try" => Keyword::Try,
        b"typeof" => Keyword::Typeof,
        b"var" => Keyword::Var,
        b"void" => Keyword::Void,
        b"while" => Keyword::While,
        b"with" => Keyword::With,
        b"yield" => Keyword::Yield,
        _ => return None,
    })
}

fn go(word: &[u8]) -> Option<Keyword> {
    Some(match word {
        b"break" => Keyword::Break,
        b"case" => Keyword::Case,
        b"chan" => Keyword::Chan,
        b"const" => Keyword::Const,
        b"continue" => Keyword::Continue,
        b"default" => Keyword::Default,
        b"defer" => Keyword::Defer,
        b"else" => Keyword::Else,
        b"fallthrough" => Keyword::Fallthrough,
        b"for" => Keyword::For,
        b"func" => Keyword::Func,
        b"go" => Keyword::Go,
        b"goto" => Keyword::Goto,
        b"if" => Keyword::If,
        b"import" => Keyword::Import,
        b"interface" => Keyword::Interface,
        b"map" => Keyword::Map,
        b"package" => Keyword::Package,
        b"range" => Keyword::Range,
        b"return" => Keyword::Return,
        b"select" => Keyword::Select,
        b"struct" => Keyword::Struct,
        b"switch" => Keyword::Switch,
        b"type" => Keyword::Type,
        b"var" => Keyword::Var,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANGUAGES: [SourceLanguage; 4] = [
        SourceLanguage::Rust,
        SourceLanguage::Python,
        SourceLanguage::Script,
        SourceLanguage::Go,
    ];

    #[test]
    fn codes_and_words_go_both_ways() {
        for (code, &keyword) in (0..).zip(Keyword::ALL) {
            assert_eq!(keyword.code(), code);
            assert_eq!(Keyword::from_code(code), Some(keyword));
            let known =
                LANGUAGES.map(|language| Keyword::read(language, keyword.text().as_bytes()));
            assert!(known.contains(&Some(keyword)), "{keyword:?}");
            assert!(known.iter().flatten().all(|&found| found == keyword));
        }
        assert_eq!(Keyword::from_code(u32::MAX), None);
    }

    #[test]
    fn a_word_is_reserved_only_in_its_language() {
        let read = |language, word: &str| Keyword::read(language, word.as_bytes());
        assert_eq!(read(SourceLanguage::Rust, "match"), Some(Keyword::Match));
        assert_eq!(read(SourceLanguage::Python, "match"), None);
        assert_eq!(read(SourceLanguage::Python, "none"), None);
        assert_eq!(
            read(SourceLanguage::Go, "fallthrough"),
            Some(Keyword::Fallthrough)
        );
    }
}
