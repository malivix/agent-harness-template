//! A function whose body does nothing but return a simple value.

use super::calls::only_tells;
use super::view::{Body, View, is_output};
use crate::engine::facts::{Keyword, Operator, SourceLanguage, TokenKind};
use crate::mutants::place::{Edit, Shape};
use crate::mutants::{MutantKind, Place};

/// Functions that build something, show something for people, or run at the edges of a program.
const NEVER: [&str; 20] = [
    "main",
    "init",
    "new",
    "default",
    "fmt",
    "drop",
    "String",
    "GoString",
    "Error",
    "__init__",
    "__new__",
    "__repr__",
    "__str__",
    "__format__",
    "__del__",
    "__enter__",
    "__exit__",
    "__post_init__",
    "setUp",
    "tearDown",
];

/// The mutants of the function `body`: none, one, or two for a truth value. One without an edit says
/// why there is none.
pub(super) fn places(view: &View<'_>, body: &Body) -> Vec<Place> {
    let name = view.words(body.name);
    let builds = view.language == SourceLanguage::Go && name.starts_with("New");
    if NEVER.contains(&name) || builds || is_output(&name.to_ascii_lowercase()) {
        return Vec::new();
    }
    let first = after_docstring(view, body);
    let is_empty = first > body.last || (!view.is_python() && first == body.last);
    if is_empty || only_tells(view, first, body) {
        return Vec::new();
    }
    let values = match view.language {
        SourceLanguage::Rust => rust(view, body),
        SourceLanguage::Python => python(view, body, first),
        SourceLanguage::Go => go(view, body),
        // Stryker empties the body, whatever the function returns.
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            Some(vec![String::new()])
        }
    };
    let place = |now: String, edit| Place {
        kind: MutantKind::Emptied,
        line: view.line(body.name),
        function: name.to_owned(),
        was: head(view, body),
        advice: advice(name, &now),
        now,
        edit,
    };
    let Some(values) = values else {
        return vec![place(String::new(), Err("its type has no simple value"))];
    };
    let at = view.bytes(first, first).start;
    let is_same = |value: &String| returns_only(view, first, body, value);
    if values.iter().any(is_same) {
        return Vec::new();
    }
    let values = values.into_iter();
    let all = values.map(|value| {
        let edit = Edit {
            whole: at..at,
            shape: Shape::Return(value.clone()),
        };
        place(shown(&value), Ok(edit))
    });
    all.collect()
}

fn advice(name: &str, now: &str) -> String {
    if now.is_empty() || now == "Ok(())" {
        format!("write a test that checks what `{name}` does")
    } else {
        format!("write a test that checks what `{name}` returns")
    }
}

/// The value as the user reads it.
fn shown(value: &str) -> String {
    value
        .strip_prefix(ZEROS)
        .map_or_else(|| value.to_owned(), |_| "zero values".to_owned())
}

/// The start of the text of a Go function that returns zero values.
const ZEROS: &str = "var zz";

/// The head of the function in one line.
fn head(view: &View<'_>, body: &Body) -> String {
    let last = if view.is_python() {
        let colon = (body.name..body.first).rfind(|at| view.is(*at, Operator::Colon));
        colon.unwrap_or(body.name)
    } else {
        body.first.saturating_sub(1)
    };
    let text = view.flat(body.start, last);
    text.unwrap_or_else(|| view.words(body.name).to_owned())
}

/// The first statement that is no text for the reader.
fn after_docstring(view: &View<'_>, body: &Body) -> usize {
    let mut at = body.first;
    if view.is_python() && view.kind(at) == TokenKind::Text && view.is_break(at + 1) {
        at += 1;
        while at <= body.last && view.is_break(at) {
            at += 1;
        }
    }
    at
}

/// True when the body from `first` on is already the value and nothing else.
fn returns_only(view: &View<'_>, first: usize, body: &Body, value: &str) -> bool {
    let mut last = body.last;
    while last > first
        && (view.is_break(last)
            || view.is(last, Operator::BraceClose)
            || view.is(last, Operator::Semicolon))
    {
        last -= 1;
    }
    let text = view.flat(first, last).unwrap_or_default();
    let text = text.strip_prefix("return").unwrap_or(&text).trim();
    let is_nothing = ["pass", "...", "nil", "None"].contains(&text) && !view.is_rust();
    text == value || (is_nothing && value != "True" && value != "False")
}

fn texts<const N: usize>(values: [&str; N]) -> Vec<String> {
    values.map(str::to_owned).to_vec()
}

fn rust(view: &View<'_>, body: &Body) -> Option<Vec<String>> {
    let Some((first, last)) = body.result else {
        return Some(texts([""]));
    };
    let text = view.flat(first, last)?;
    let text = text.trim_start_matches("->").trim();
    if text == "bool" {
        return Some(texts(["true", "false"]));
    }
    rust_value(text).map(|value| vec![value])
}

/// A simple value of a type of Rust.
fn rust_value(text: &str) -> Option<String> {
    let inside = |name: &str| {
        let rest = text.strip_prefix(name)?.strip_prefix('<')?;
        rest.strip_suffix('>')
    };
    Some(match text {
        "()" => "()".to_owned(),
        "bool" => "false".to_owned(),
        "u8" | "u16" | "u32" | "u64" | "u128" | "usize" | "i8" | "i16" | "i32" | "i64" | "i128"
        | "isize" => "0".to_owned(),
        "f32" | "f64" => "0.0".to_owned(),
        "String" => "String::new()".to_owned(),
        "&str" | "&'static str" => "\"\"".to_owned(),
        _ if inside("Option").is_some() => "None".to_owned(),
        _ if inside("Vec").is_some() => "Vec::new()".to_owned(),
        _ => {
            // `io::Result<T>` has one type, and `Result<T, E>` has two.
            let at = text.find("Result<")?;
            let is_whole = at == 0 || text[..at].ends_with("::");
            let rest = text.get(at + "Result<".len()..)?.strip_suffix('>')?;
            let ok = first_part(rest);
            let value = rust_value(ok.trim()).filter(|_| is_whole)?;
            format!("Ok({value})")
        }
    })
}

/// The text up to the first comma that stands in no bracket.
fn first_part(text: &str) -> &str {
    let mut depth = 0_i32;
    let at = text.find(|own: char| {
        depth += match own {
            '<' | '(' | '[' => 1,
            '>' | ')' | ']' => -1,
            _ => 0,
        };
        own == ',' && depth == 0
    });
    at.map_or(text, |at| &text[..at])
}

fn python(view: &View<'_>, body: &Body, first: usize) -> Option<Vec<String>> {
    let has = |word: Keyword| (first..=body.last).any(|at| view.is_word(at, word));
    // Such a function hands out nothing then.
    if has(Keyword::Yield) {
        return Some(texts([""]));
    }
    let gives_value =
        (first..body.last).any(|at| view.is_word(at, Keyword::Return) && !view.is_break(at + 1));
    let Some((from, to)) = body.result else {
        return if gives_value {
            Some(texts(["None"]))
        } else {
            Some(texts([""]))
        };
    };
    let text = view.flat(from, to)?;
    let text = text
        .trim_start_matches("->")
        .trim()
        .trim_matches(['"', '\'']);
    let name = text.split('[').next().unwrap_or(text);
    let name = name.rsplit('.').next().unwrap_or(name);
    if text.ends_with("| None") || name == "Optional" {
        return Some(texts(["None"]));
    }
    match name {
        "None" => Some(texts([""])),
        "bool" => Some(texts(["True", "False"])),
        "int" => Some(texts(["0"])),
        "float" => Some(texts(["0.0"])),
        "str" => Some(texts(["\"\""])),
        "bytes" => Some(texts(["b\"\""])),
        "list" | "List" | "Sequence" | "Iterable" => Some(texts(["[]"])),
        "dict" | "Dict" | "Mapping" => Some(texts(["{}"])),
        "set" | "Set" => Some(texts(["set()"])),
        _ => None,
    }
}

fn go(view: &View<'_>, body: &Body) -> Option<Vec<String>> {
    let Some((first, last)) = body.result else {
        return Some(texts([""]));
    };
    if !view.is(first, Operator::ParenOpen) {
        let text = view.flat(first, last)?;
        if text == "bool" {
            return Some(texts(["true", "false"]));
        }
        return Some(vec![format!("{ZEROS}0 {text}; return zz0")]);
    }
    // `(n int, err error)`: a bare `return` gives the zero values.
    let is_named = view.kind(first + 1) == TokenKind::Name
        && !matches!(
            view.operator(first + 2),
            Some(Operator::Dot | Operator::Comma | Operator::ParenClose)
        )
        && !(view.is(first + 2, Operator::BracketOpen) && view.kind(first + 3) == TokenKind::Name);
    if is_named {
        return Some(texts([""]));
    }
    let mut parts = Vec::new();
    let (mut start, mut at) = (first + 1, first + 1);
    while at <= last {
        if view.is(at, Operator::Comma) || view.is(at, Operator::ParenClose) {
            if at > start {
                parts.push(view.flat(start, at - 1)?);
            }
            start = at + 1;
        }
        at = view.mate(at).filter(|mate| *mate > at).unwrap_or(at) + 1;
    }
    let names: Vec<String> = (0..parts.len()).map(|part| format!("zz{part}")).collect();
    let types = parts.iter().zip(&names);
    let types: Vec<String> = types
        .map(|(own, name)| format!("var {name} {own}; "))
        .collect();
    let types = types.concat();
    Some(vec![format!("{types}return {}", names.join(", "))])
}
