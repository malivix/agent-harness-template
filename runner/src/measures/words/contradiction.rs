//! The row `name-contradicts-code`: a name that asks a question or promises a value, and a
//! written type that says something else.

use std::collections::HashMap;

use super::super::word_list::{NUMBERS, words_of};
use super::fresh::Seen;
use crate::engine::Project;
use crate::engine::facts::{
    FileRecord, Function, FunctionFlags, Parameter, ParameterKind, PathClass, SourceLanguage,
};

/// The words of types that hold one text, or a number that counts nothing. A type with another word,
/// such as an own one, is a doubt and stays silent.
const TEXTS: &[&str] = &[
    "bigint", "byte", "bytes", "complex", "String", "str", "string", "char", "rune",
];

/// The words of types whose values are no yes or no either: many values, or nothing.
#[rustfmt::skip]
const OTHERS: &[&str] = &[
    "Vec", "HashMap", "HashSet", "BTreeMap", "BTreeSet", "list", "dict", "set", "tuple", "List",
    "Dict", "Set", "Tuple", "Array", "Map", "Record", "map",
    "None", "null", "undefined", "void", "Option", "Optional", "Promise",
];

/// The results that hold no value.
const NOTHING: &[&str] = &["()", "None", "void", "Promise<void>"];

/// What stands behind `can` when it is the bus of a car and no question.
#[rustfmt::skip]
const BUS: &[&str] = &["bus", "id", "ids", "frame", "message", "msg", "interface", "data"];

/// The functions of a file whose name and written result do not fit. In a test file `can_run_files`
/// says what is tested, and every framework has its own mark for that.
pub(super) fn find(project: &Project, record: &FileRecord) -> Vec<Seen> {
    let file = project.sources().file(record.file);
    if file.is_none_or(|file| file.class == PathClass::Test) {
        return Vec::new();
    }
    let functions = record.functions.iter();
    let mut parts: HashMap<_, u32> = HashMap::new();
    // Python and the scripts have several with one name: the parts of a property, or the
    // forms of one function. What one of them does not give another one does.
    if !matches!(record.language, SourceLanguage::Rust | SourceLanguage::Go) {
        for own in functions.clone() {
            *parts.entry((own.owner, own.name)).or_default() += 1;
        }
    }
    let wrong = functions.filter(|function| !function.flags.has(FunctionFlags::TEST));
    let wrong = wrong.filter_map(|function| {
        let name = project.name(function.name);
        let mut words = words_of(name);
        let (first, second) = (words.next()?, words.next()?);
        let is_alone = parts
            .get(&(function.owner, function.name))
            .is_none_or(|&count| count == 1);
        let is_empty = || is_alone && gives_nothing(project, record, function);
        let written = function.result.map(|result| project.name(result));
        let text = match first.as_str() {
            "can" if BUS.contains(&second.as_str()) => None,
            "is" | "has" | "can" => match written.filter(|own| !NOTHING.contains(own)) {
                Some(own) => is_no_answer(own)
                    .then(|| format!("the name asks a question and it returns `{own}`")),
                None => {
                    is_empty().then(|| "the name asks a question and it returns nothing".to_owned())
                }
            },
            "get" => is_empty().then(|| "the name promises a value and it returns none".to_owned()),
            _ => None,
        };
        Some(Seen {
            lines: function.lines,
            name: name.to_owned(),
            text: text?,
        })
    });
    wrong.collect()
}

/// True when all words of a type are known and none is a yes or no.
fn is_no_answer(written: &str) -> bool {
    let is_known = |word| is_small(word) || OTHERS.contains(&word);
    // A type without a word was not understood, and `Option<()>` is a yes or no.
    type_words(written).next().is_some()
        && !written.contains("()")
        && type_words(written).all(is_known)
}

/// One number or one text.
fn is_small(word: &str) -> bool {
    NUMBERS.contains(&word) || TEXTS.contains(&word)
}

/// The words of a type, without the lifetimes of Rust.
pub(super) fn type_words(written: &str) -> impl Iterator<Item = &str> {
    let parts = written.split(|sign: char| !(sign.is_alphanumeric() || "_'\"".contains(sign)));
    parts.filter(|word| !word.is_empty() && (!word.starts_with('\'') || word.ends_with('\'')))
}

/// True for a function that surely has no result: nothing in it can carry a value out.
fn gives_nothing(project: &Project, record: &FileRecord, function: &Function) -> bool {
    let is_nothing = match function.result {
        Some(result) => NOTHING.contains(&project.name(result)),
        // Only in these languages it means that nothing is returned. A function such as
        // `fn is_send<T: Send>() {}` only makes the compiler look.
        None => {
            has_body(function)
                && matches!(record.language, SourceLanguage::Rust | SourceLanguage::Go)
        }
    };
    let all = function.parameters.of(&record.parameters);
    let mut others = all.iter().filter(|own| own.kind != ParameterKind::Receiver);
    is_nothing && !others.any(|own| can_carry(project, own))
}

/// True for a parameter that can take the value, such as a buffer, a channel or a function. Only
/// a plain number or text surely cannot.
fn can_carry(project: &Project, parameter: &Parameter) -> bool {
    parameter.written.is_none_or(|written| {
        let written = project.name(written);
        // A pointer, or many of them.
        written.contains(['*', '[']) || !type_words(written).all(is_small)
    })
}

fn has_body(function: &Function) -> bool {
    let counts = function.counts;
    !function.flags.has(FunctionFlags::NO_BODY) && (counts.calls > 0 || counts.assignments > 0)
}
