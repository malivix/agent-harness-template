//! The rows `unsafe-code`, the word `unsafe` of Rust, and `unsafe-package`, uses of the package
//! `unsafe` of Go. The older check read only Rust, so each has its own level.

use std::collections::HashSet;

use super::code::Code;
use super::{Mark, PACKAGE, UNSAFE};
use crate::engine::facts::{Keyword, Operator, SourceLanguage};

/// Attributes that are unsafe, which an edition before 2024 writes without the word.
const ATTRIBUTES: &[&str] = &["no_mangle", "export_name", "link_section"];

pub(super) fn find(code: &Code<'_>, marks: &mut Vec<Mark>) {
    let (row, found) = match code.file.language {
        SourceLanguage::Rust => (UNSAFE, rust(code)),
        SourceLanguage::Go => (PACKAGE, go(code)),
        SourceLanguage::Python
        | SourceLanguage::TypeScript
        | SourceLanguage::Script
        | SourceLanguage::JavaScript => return,
    };
    let mut last = 0;
    for token in found {
        // `#[unsafe(no_mangle)]` holds two of the words.
        if code.line(token) != last {
            last = code.line(token);
            marks.push(Mark::new(row, last, &code.quote(token, token + 3)));
        }
    }
}

fn rust(code: &Code<'_>) -> Vec<u32> {
    // The end of the last `cfg_attr`, which holds other attributes behind commas.
    let mut list = 0;
    let is_unsafe = |&token: &u32| {
        if code.text(token) == "cfg_attr" {
            list = code.mate(token + 1).unwrap_or_default();
        }
        let (before, hash) = (token.wrapping_sub(1), token.wrapping_sub(2));
        let is_attribute = || {
            code.is(before, Operator::BracketOpen) && code.is(hash, Operator::Hash)
                || token < list && code.is(before, Operator::Comma)
        };
        code.is_word(token, Keyword::Unsafe)
            || ATTRIBUTES.contains(&code.text(token)) && is_attribute()
    };
    (0..code.len()).filter(is_unsafe).collect()
}

fn go(code: &Code<'_>) -> Vec<u32> {
    let tree = code.file.tree;
    let mut names = HashSet::new();
    let mut found = Vec::new();
    for import in &tree.imports {
        let mut path = import.path.of(&tree.segments).iter();
        if !path.any(|&token| code.text(token).trim_matches(['"', '`']) == "unsafe") {
            continue;
        }
        let Some(name) = import.names.of(&tree.import_names).first() else {
            names.insert("unsafe");
            continue;
        };
        let here = name.here.unwrap_or(name.name);
        // Uses cannot be told from other names then, and `_` is there for `go:linkname`.
        if matches!(code.text(here), "." | "_") {
            found.push(here);
        } else {
            names.insert(code.text(here));
        }
    }
    let is_use = |&token: &u32| {
        names.contains(code.text(token))
            && code.is(token + 1, Operator::Dot)
            && !code.is(token.wrapping_sub(1), Operator::Dot)
    };
    if !names.is_empty() {
        found.extend((0..code.len()).filter(is_use));
    }
    found
}
