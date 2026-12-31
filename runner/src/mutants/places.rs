//! Finds the places for mutants in the text of one file.
//!
//! It works on tokens and on the functions that the tree reader found. What it does not understand
//! it leaves alone: a place too few costs an answer, and a wrong one costs a build.

mod calls;
mod choice;
mod conditions;
mod emptied;
mod view;

use super::{MutantKind, Place};
use crate::engine::Fuel;
use crate::engine::answer::Reason;
use crate::engine::facts::{FunctionFlags, FunctionMark, SourceLanguage, Tokens, Tree};
use view::{Body, View};

/// The places in `text` on lines that `is_wanted` names, by line. At most one for each line, and an
/// emptied function beside its lines.
///
/// # Errors
///
/// When the file cannot be read as code of `language`.
pub(super) fn find(
    language: SourceLanguage,
    text: &[u8],
    is_wanted: &dyn Fn(u32) -> bool,
) -> Result<Vec<Place>, Reason> {
    let (mut tokens, mut tree) = (Tokens::default(), Tree::default());
    crate::engine::tokens(language, text, &mut Fuel::for_text(text.len()), &mut tokens)?;
    let mut fuel = Fuel::for_tree(tokens.len());
    crate::engine::tree(language, text, &tokens, &mut fuel, &mut tree)?;
    let view = View {
        language,
        text,
        tokens: &tokens,
    };
    let bodies: Vec<Body> = tree
        .functions
        .iter()
        .filter(|own| !own.flags.has(FunctionFlags::TEST) && !own.flags.has(FunctionFlags::NO_BODY))
        .filter_map(|own| view.body(own))
        .collect();
    let mut all = Vec::new();
    for (at, body) in bodies.iter().enumerate() {
        // The nodes of a function inside belong to that one.
        let inner: Vec<&Body> = bodies
            .iter()
            .skip(at + 1)
            .take_while(|other| other.last <= body.last)
            .collect();
        let mut own = Vec::new();
        for token in body.first..=body.last {
            let line = view.line(token);
            let is_inner = |other: &&Body| (other.start..=other.last).contains(&token);
            if !is_wanted(line) || inner.iter().any(is_inner) || view.is_beside_code(token, body) {
                continue;
            }
            own.extend(calls::left_out(&view, token, body));
            own.extend(conditions::turned(&view, token, body));
            own.extend(conditions::and_or(&view, token, body));
            own.extend(conditions::edge(&view, token, body));
        }
        own.sort_by_key(|place| (place.line, place.kind));
        own.dedup_by_key(|place| place.line);
        all.extend(own);
        if is_new_enough(&view, body, is_wanted) {
            all.extend(emptied::places(&view, body));
        }
    }
    all.sort_by_key(|place| (place.line, place.kind));
    let mut seen = std::collections::BTreeSet::new();
    // Two functions can share a line.
    all.retain(|place| place.kind == MutantKind::Emptied || seen.insert(place.line));
    Ok(all)
}

/// True when the change wrote the head of the function or at least half of its lines. An edit of one
/// line in an old function says nothing about the whole.
fn is_new_enough(view: &View<'_>, body: &Body, is_wanted: &dyn Fn(u32) -> bool) -> bool {
    let lines = view.line(body.start)..=view.line(body.last);
    let all = lines.clone().count();
    is_wanted(view.line(body.name)) || lines.filter(|line| is_wanted(*line)).count() * 2 >= all
}

/// The names of the functions of tests whose head is on a line that `is_wanted` names.
pub(super) fn tests_on(
    language: SourceLanguage,
    text: &[u8],
    is_wanted: &dyn Fn(u32) -> bool,
) -> Result<Vec<String>, Reason> {
    let (mut tokens, mut tree) = (Tokens::default(), Tree::default());
    crate::engine::tokens(language, text, &mut Fuel::for_text(text.len()), &mut tokens)?;
    let mut fuel = Fuel::for_tree(tokens.len());
    crate::engine::tree(language, text, &tokens, &mut fuel, &mut tree)?;
    let line = |own: &FunctionMark| {
        let start = tokens.start.get(own.name as usize).copied();
        tokens.line_of(start.unwrap_or(0))
    };
    let own = tree.functions.iter().filter(|own| is_wanted(line(own)));
    let names = own.map(|own| String::from_utf8_lossy(tokens.text(own.name, text)).into_owned());
    Ok(names.collect())
}

#[cfg(test)]
mod tests;
